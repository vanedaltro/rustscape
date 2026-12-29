//! Passive and reactive control of a float in a regular wave, against closed forms.

use rustscape::session::{CompileOptions, DesignTexts, OptimiseOptions, Options};

use crate::by_hand::{force, impedance, power, velocity};
use crate::{W, audit, fine, near, run, stored, trial, value};

/// The float with a take-off and the mean of its powers over a period.
pub fn float(height: f64, period: f64, take_off: &str) -> String {
    format!(
        "parameters
           damping = {{300, 'kN*s/m'}}; stiffness = {{0, 'kN/m'}};
         end
         components
           float = M.bodies.round_float(heights = {{{height}, 'm'}}, frequencies = {{2*pi/{period}, 'rad/s'}},
             soft_start = {{{}, 's'}}, size = {{1000, 'm'}});
           x = M.systems.driven_generator(damping = damping, stiffness = stiffness, {take_off});
           line = ES.dc_voltage(v0 = {{20, 'kV'}});
         end
         connections
           connect(float.R, x.R); connect(x.C, *); connect(x.P, line.p); connect(x.N, line.n, *);
         end
         variables
           taken = {{0, 'W'}}; given = {{0, 'W'}};
         end
         equations
           taken == integ(x.absorbed, {{{period}, 's'}})/{{{period}, 's'}};
           given == integ(x.delivered, {{{period}, 's'}})/{{{period}, 's'}};
         end",
        2.0 * period,
    )
}

/// No losses, except in the smallest amounts that the parts allow.
const IDEAL: &str = "R_winding = {1e-6, 'Ohm'}, R_iron = {1e9, 'Ohm'}, P_fixed = {0, 'W'}, V_drop = {0, 'V'}, \
    R_on = {0, 'Ohm'}, F_max = {1e5, 'kN'}, travel = {100, 'm'}";

/// The stiffness that the float feels: the controller of the current acts besides like a mass of
/// 4 K^2/(L b^2), as the component says.
fn felt(w: f64, stiffness: f64) -> f64 {
    stiffness - w * w * 4.0 * 2000.0_f64.powi(2) / (0.01 * 1000.0_f64.powi(2))
}

/// Asks `rustscape optimise` and returns what was chosen, in SI units, and the goal.
#[track_caller]
pub fn search(sections: &str, vary: &[&str], goal: &str, stop: f64) -> (Vec<f64>, f64) {
    let names: Vec<&str> = vary.iter().map(|own| own.split(' ').next().unwrap()).collect();
    let described = trial(sections).model(Some("trial"), &[]).unwrap_or_else(|e| panic!("{e}"));
    let model =
        described.compile(&CompileOptions::adjustable(&names)).unwrap_or_else(|e| panic!("{e}"));
    let options = Options { rtol: 1e-6, atol: 1e-8, ..Options::until(stop) };
    let run = model.simulate(&options).unwrap_or_else(|error| panic!("{error}"));
    let mut texts = DesignTexts::default();
    for own in vary {
        texts.vary(*own);
    }
    texts.goal(goal);
    let question =
        texts.question(&described, run.model(), true).unwrap_or_else(|error| panic!("{error}"));
    let found = run.optimise(question.problem(), &OptimiseOptions::default()).unwrap();
    let best = found.best();
    assert!(best.kept, "{found}");
    let chosen = best.parameters.iter().map(|own| own.value).collect();
    (chosen, best.goals[0].value.unwrap())
}

/// The best damping in waves longer and shorter than those of the resonance: with a damper, that
/// of the closed form sqrt(R^2 + X^2), and with a generator and a converter the same with the
/// mass that the converter adds.
#[test]
fn a_search_finds_the_best_damping_of_the_closed_form() {
    for period in [8.0, 5.5, 4.0] {
        let w = 2.0 * std::f64::consts::PI / period;
        let (r, x) = impedance(w);
        let generator = float(0.1, period, IDEAL);
        let start = generator.find("x = M.systems").unwrap();
        let end = generator[start..].find(';').unwrap() + start;
        let damper =
            format!("{}x = MT.damper(D = damping){}", &generator[..start], &generator[end..])
                .replace(
                    "connect(x.P, line.p); connect(x.N, line.n, *);",
                    "connect(line.p, line.n, *);",
                )
                .replace("ES.dc_voltage(v0 = {20, 'kV'})", "EE.resistor")
                .replace("integ(x.absorbed,", "integ(x.f*x.v,")
                .replace("integ(x.delivered,", "integ(x.f*x.v,");
        for (text, more) in [(damper, 0.0), (generator, felt(w, 0.0))] {
            let vary = ["damping = 10 .. 3000 kN*s/m"];
            let (chosen, found) = search(&text, &vary, "largest taken", 12.0 * period);
            let best = r.hypot(x - more / w);
            println!("{period} s: {} instead of {best}", chosen[0]);
            near(chosen[0], best, 1e-2);
            near(found, power(w, 0.1, best, more), 1e-4);
        }
    }
}

/// Without losses, the optimum is the known limit, and neighbours stay below it.
#[test]
fn reactive_control_reaches_the_limit_and_not_more() {
    let (r, x) = impedance(W);
    let limit = (0.1 * force(W)).powi(2) / (8.0 * r);
    let taken = |damping: f64, stiffness: f64| {
        let text = float(0.1, 8.0, IDEAL)
            .replace("damping = {300, 'kN*s/m'}", &format!("damping = {{{damping}, 'N*s/m'}}"))
            .replace("stiffness = {0, 'kN/m'}", &format!("stiffness = {{{stiffness}, 'N/m'}}"));
        let own = run(&text, &fine(200.0));
        // What the line gets is what the float gives.
        near(value(&own, "given"), value(&own, "taken"), 1e-3);
        value(&own, "taken")
    };
    near(taken(r, W * x), limit, 1e-3);
    for (damping, stiffness) in [(1.2 * r, W * x), (0.85 * r, W * x), (r, 0.97 * W * x)] {
        let own = taken(damping, stiffness);
        near(own, power(W, 0.1, damping, felt(W, stiffness)), 2e-4);
        assert!(own < limit, "{own} above {limit}");
    }
    // The best damping alone gets much less.
    assert!(power(W, 0.1, r.hypot(x), 0.0) < 0.2 * limit);
}

/// With losses, the power that flows back costs something twice, so more damping and a little less stiffness
/// are better.
#[test]
fn losses_move_the_optimum_away_from_resonance() {
    // Only the winding loses something, so that a closed form exists.
    let lossy = IDEAL.replace("{1e-6, 'Ohm'}", "{0.1, 'Ohm'}");
    let (r, x) = impedance(W);
    let given = |damping: f64, stiffness: f64| {
        let own = felt(W, stiffness);
        let speed = velocity(W, 0.1, damping, own);
        let push = speed * damping.hypot(stiffness / W);
        power(W, 0.1, damping, own) - 0.5 * 0.1 * (push / 2000.0).powi(2)
    };
    // The best of the closed form, one number after the other.
    let (mut damping, mut stiffness) = (r, W * x);
    for _ in 0..60 {
        damping = crate::by_hand::largest(1e4, 2e6, |own| given(own, stiffness));
        stiffness = crate::by_hand::largest(-790e3, 0.0, |own| given(damping, own));
    }
    let vary = ["damping = 20 .. 1000 kN*s/m", "stiffness = -700 .. 0 kN/m"];
    let (chosen, found) = search(&float(0.1, 8.0, &lossy), &vary, "largest given", 96.0);
    println!("{chosen:?} instead of {damping} and {stiffness}, {found}");
    near(chosen[0], damping, 1e-2);
    near(chosen[1], stiffness, 1e-2);
    near(found, given(damping, stiffness), 2e-3);
    assert!(damping > 1.2 * r && stiffness > W * x, "{damping} {stiffness}");
    // At the optimum without losses, the same machine delivers less.
    assert!(given(r, W * x) < 0.99 * found);
}

/// Power flows back during each wave, and the account knows where all of it goes.
#[test]
fn reactive_power_is_accounted_for() {
    let text = float(0.4, 8.0, "F_max = {1000, 'kN'}")
        .replace("{300, 'kN*s/m'}", "{150, 'kN*s/m'}")
        .replace("stiffness = {0, 'kN/m'}", "stiffness = {-430, 'kN/m'}")
        .replace(
            "taken = {0, 'W'};",
            "taken = {0, 'W'}; in = {0, 'J'}; out = {0, 'J'}; warm = {0, 'J'};
             back = {value = {0, 'J'}, priority = priority.high};",
        )
        .replace(
            "         equations",
            "         equations
           in == integ(x.absorbed); out == integ(x.delivered); warm == integ(x.heat);
           der(back) == max(-x.delivered, {0, 'W'});",
        );
    let own = run(&text, &fine(80.0));
    let [taken, given, warm] = ["in", "out", "warm"].map(|name| value(&own, name));
    assert!(value(&own, "back") > 0.2 * given, "{} of {given}", value(&own, "back"));
    near(taken - given - warm, stored(&own, "x."), 1e-3 * taken / stored(&own, "x.").abs());
    audit(&own, &["float"]);
}

/// A stiffness below minus that of the buoyancy drives a body away from its rest, and one
/// just above does not.
#[test]
fn too_much_negative_stiffness_is_unstable() {
    let place = |stiffness: f64| {
        let text = float(0.0, 8.0, IDEAL)
            .replace("size =", "z_start = {0.01, 'm'}, size =")
            .replace("travel =", "x_start = {0.01, 'm'}, travel =")
            .replace("stiffness = {0, 'kN/m'}", &format!("stiffness = {{{stiffness}, 'kN/m'}}"));
        value(&run(&text, &fine(20.0)), "float.z").abs()
    };
    let (stays, leaves) = (place(-700.0), place(-900.0));
    assert!(stays < 0.01 && leaves > 0.1, "{stays} {leaves}");
}

/// The force has a limit.
#[test]
fn the_law_is_limited() {
    let own = run(
        "components
           x = SS.constant(c = {2, 'm'}); v = SS.constant(c = {-1, 'm/s'});
           a = M.control.damping_and_stiffness(damping = {100, 'kN*s/m'}, stiffness = {300, 'kN/m'});
           b = M.control.damping_and_stiffness(damping = {900, 'kN*s/m'}, stiffness = {-300, 'kN/m'});
         end
         connections
           connect(x.y, a.x, b.x); connect(v.y, a.v, b.v);
         end",
        &Options::until(0.1),
    );
    near(value(&own, "a.F"), 500e3, 1e-12);
    near(value(&own, "b.F"), -1000e3, 1e-12);
}
