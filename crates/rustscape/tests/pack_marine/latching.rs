//! A float that a brake holds, against a separate integration.

use rustscape::session::Options;

use crate::by_hand::{force, impedance, latched, power, radiation};
use crate::{W, audit, near, run, value};

/// A float in a wave of 8 s with a damper and a latch.
fn held(height: f64, damping: f64, latch: &str) -> String {
    format!(
        "components
           float = M.bodies.round_float(heights = {{{height}, 'm'}}, size = {{1000, 'm'}});
           x = MT.damper(D = {{{damping}, 'N*s/m'}}); brake = M.brakes.latch({latch});
         end
         connections
           connect(float.R, x.R, brake.R); connect(x.C, brake.C, *);
         end
         variables
           taken = {{0, 'W'}};
         end
         equations
           taken == integ(x.f*x.v, {{8, 's'}})/{{8, 's'}};
         end"
    )
}

/// The damper has no losses of its own, so the energy is checked by hand.
fn accurate(stop: f64) -> Options {
    Options { rtol: 1e-9, atol: 1e-11, energy: true, ..Options::until(stop) }
}

#[test]
fn the_held_float_agrees_with_a_separate_integration() {
    for (damping, hold) in [(2.5e5, 1.6), (1e5, 1.0), (5e5, 2.0)] {
        let text = held(0.5, damping, &format!("hold_time = {{{hold}, 's'}}"));
        let own = run(&text, &accurate(96.0));
        let (power, height) = latched(W, 0.5, damping, hold, 12);
        println!("{damping} {hold}: {} {power}", value(&own, "taken"));
        near(value(&own, "taken"), power, 1e-4);
        assert!((value(&own, "float.z") - height).abs() < 1e-4, "{height}");
        // Two crossings in each period, each with its few events.
        let events = own.summary().work.events;
        assert!(events < 12 * 2 * 8, "{events}");
        audit(&own, &["float"]);
    }
}

/// In a wave longer than its resonance, the held float takes much more than with the
/// best damping, and less than the limit of all controls.
#[test]
fn latching_gains_in_long_waves() {
    let (r, x) = impedance(W);
    let passive = power(W, 0.5, r.hypot(x), 0.0);
    let limit = (0.5 * force(W)).powi(2) / (8.0 * r);
    let resonance = 2.0 * std::f64::consts::PI * ((400e3 + radiation(W).1) / 800e3).sqrt();
    let hold = (8.0 - resonance) / 2.0;
    let own = run(&held(0.5, 2.5e5, &format!("hold_time = {{{hold}, 's'}}")), &accurate(120.0));
    let taken = value(&own, "taken");
    println!("held {taken}, passive {passive}, limit {limit}");
    assert!(taken > 2.0 * passive && taken < limit, "{taken} {passive} {limit}");
    // The first value for the time is close to the best one.
    let (best, _) = [0.8, 0.9, 1.0, 1.1, 1.2]
        .map(|own| (latched(W, 0.5, 2.5e5, own * hold, 15).0, own))
        .into_iter()
        .fold((0.0, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    assert!(taken > 0.9 * best, "{taken} {best}");
}

/// The other rules let go at the force, and when somebody says so.
#[test]
fn the_brake_follows_its_rule() {
    let rule = "rule = M.control.release_rule.at_force, release_force = {250, 'kN'}";
    let options = Options { events: true, interval: Some(0.05), ..accurate(48.0) };
    let own = run(&held(0.5, 2.5e5, rule), &options);
    let results = own.results();
    let [f, held_now] = ["brake.f", "brake.held"].map(|name| results.column(name).unwrap());
    let mut ends = 0;
    for k in 2..f.len() {
        // Held for longer than a moment, and let go.
        if held_now[k - 2] > 0.5 && held_now[k - 1] > 0.5 && held_now[k] < 0.5 {
            near(f[k - 1].abs(), 250e3, 1e-6);
            ends += 1;
        }
    }
    assert!(ends >= 8, "{ends}");
    audit(&own, &["float"]);

    // Held from the first crossing until the signal comes.
    let text = held(0.5, 2.5e5, "rule = M.control.release_rule.by_signal")
        .replace("components", "components\n go = SS.step(after = 1, t_step = {20, 's'});")
        .replace("connections", "connections\n connect(go.y, brake.release);");
    let place = |time| {
        let own = run(&text, &accurate(time));
        (value(&own, "float.z"), value(&own, "brake.held"))
    };
    let (before, later, after) = (place(12.0), place(19.9), place(21.0));
    assert!((before.0 - later.0).abs() < 1e-9 && before.0.abs() > 0.05, "{before:?} {later:?}");
    assert!(before.1 > 0.5 && later.1 > 0.5 && after.1 < 0.5);
    assert!((after.0 - later.0).abs() > 0.01, "{after:?}");
}

/// A sea in which the force never becomes large enough holds the body for ever, and a
/// brake that is too weak says so.
#[test]
fn a_brake_can_be_too_strong_or_too_weak() {
    let rule = "rule = M.control.release_rule.at_force, release_force = {900, 'kN'}";
    let own = run(&held(0.3, 2.5e5, rule), &accurate(60.0));
    near(value(&own, "brake.held"), 1.0, 1e-12);
    assert!(value(&own, "taken").abs() < 1.0);
    let own = run(&held(0.5, 2.5e5, "F_max = {50, 'kN'}"), &accurate(20.0));
    assert!(own.warnings().iter().any(|own| own.message.contains("a real one would slip")));
}

/// In an irregular sea, one fixed time still gives much more than the best resistor alone. Both
/// were chosen for this sea, which no real control knows before.
#[test]
fn latching_gains_in_an_irregular_sea() {
    let taken = |load: f64, latch: &str, wires: &str| {
        let text = format!(
            "parameters
               [heights, frequencies, phases] = M.waves.sea({{1.2, 'm'}}, {{8, 's'}}, 40);
             end
             components
               float = M.bodies.round_float(heights = heights, frequencies = frequencies,
                 phases = phases, soft_start = {{16, 's'}});
               x = M.generators.linear_generator; load = EE.resistor(R = {{{load}, 'Ohm'}}); {latch}
             end
             connections
               connect(float.R, x.R); connect(x.C, *);
               connect(x.p, load.p); connect(x.n, load.n, *); {wires}
             end
             variables
               taken = {{0, 'W'}};
             end
             equations
               taken == integ(load.v*load.i, {{160, 's'}})/{{160, 's'}};
             end"
        );
        let own = run(&text, &Options { rtol: 1e-6, atol: 1e-8, ..accurate(200.0) });
        audit(&own, &["float"]);
        value(&own, "taken")
    };
    let alone = [6.0, 8.0, 10.0].map(|load| taken(load, "", "")).into_iter().fold(0.0, f64::max);
    let brake = "brake = M.brakes.latch(hold_time = {1.2, 's'});";
    let held = taken(15.0, brake, "connect(brake.R, float.R); connect(brake.C, *);");
    println!("{held} W held, {alone} W alone");
    assert!(held > 1.5 * alone && held < 1.7 * alone, "{held} {alone}");
}
