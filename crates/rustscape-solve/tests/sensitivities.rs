//! Sensitivities along a run against closed forms and differenced runs.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use std::sync::Arc;

use common::{close, single, text, tight};
use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{
    BinaryOp, ChartBuilder, ComponentBuilder, Expr, Extrapolation, Interpolation, Library, Model,
    Operator, Priority, UnaryOp,
};
use rustscape_solve::{Method, Settings, Simulator, Start};

fn seconds() -> Expr {
    Expr::quantity(1.0, "s")
}

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Greater, b)
}

fn below(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Less, b)
}

fn adjustable(model: &Model, names: &[&str]) -> Arc<CompiledModel> {
    let adjustable = names.iter().map(|name| (*name).to_owned()).collect();
    Arc::new(compile(model, &Options { adjustable, ..Options::default() }).unwrap())
}

fn followed(model: &Arc<CompiledModel>, settings: Settings, names: &[&str]) -> Simulator {
    let mut run = Simulator::new(Arc::clone(model), settings).unwrap();
    run.follow_sensitivities(names).unwrap();
    run
}

/// The slope of a variable from two runs with a parameter a little above and
/// below its default.
fn differenced(
    model: &Arc<CompiledModel>,
    settings: &Settings,
    parameter: &str,
    until: f64,
    variable: &str,
) -> f64 {
    let default = model.adjustable().iter().find(|(name, _)| name == parameter).unwrap().1;
    let step = 1e-4 * if default == 0.0 { 1.0 } else { default.abs() };
    let end = |value: f64| {
        let mut run = Simulator::new(Arc::clone(model), settings.clone()).unwrap();
        run.set_parameter(parameter, value).unwrap();
        run.advance(until).unwrap();
        run.value(variable).unwrap()
    };
    (end(default + step) - end(default - step)) / (2.0 * step)
}

#[track_caller]
fn near(actual: f64, expected: f64, relative: f64) {
    close(actual, expected, relative * expected.abs());
}

/// `T x' = V - x` from `x = x0`.
fn charging() -> Model {
    single(|c| {
        let time = c.parameter("T", 0.5, "s")?;
        let level = c.parameter("V", 5.0, "V")?;
        let first = c.parameter("x0", 1.0, "V")?;
        let x = c.variable("x", "V")?;
        c.initial(&x, 2.0 * first, Priority::High)?;
        c.equation(time * x.der(), level - &x)
    })
}

#[test]
fn a_charging_capacitor_matches_its_closed_form() {
    let model = adjustable(&charging(), &["T", "V", "x0"]);
    // The one-step methods are less accurate at the same tolerance, for values
    // as well as for sensitivities.
    let methods = [
        (Method::Bdf { max_order: 5 }, 1e-6),
        (Method::Trapezoidal, 1e-7),
        (Method::BackwardEuler, 1e-9),
    ];
    for (method, tolerance) in methods {
        let mut run = followed(&model, Settings { method, ..tight(tolerance) }, &["T", "V", "x0"]);
        for time in [0.1, 0.5, 1.0, 2.0] {
            run.advance(time).unwrap();
            // x = V + (2 x0 - V) e^(-t/T)
            let decay = (-time / 0.5_f64).exp();
            let of_time = (2.0 - 5.0) * decay * time / 0.25;
            let values = [
                ("value", run.value("x").unwrap(), 5.0 - 3.0 * decay),
                ("T", run.sensitivity("x", "T").unwrap(), of_time),
                ("V", run.sensitivity("x", "V").unwrap(), 1.0 - decay),
                ("x0", run.sensitivity("x", "x0").unwrap(), 2.0 * decay),
            ];
            for (name, actual, expected) in values {
                let error = ((actual - expected) / expected).abs();
                assert!(error < 1e-4, "{method:?}, {name} at {time} s: {error:e}");
            }
        }
        assert_eq!(run.sensitivity("x", "nothing"), None);
        assert_eq!(run.sensitivity("nothing", "T"), None);
    }
}

#[test]
fn values_without_sensitivities_are_unchanged() {
    let model = adjustable(&charging(), &["T"]);
    let mut plain = Simulator::new(Arc::clone(&model), Settings::default()).unwrap();
    let mut empty = followed(&model, Settings::default(), &[]);
    plain.advance(1.0).unwrap();
    empty.advance(1.0).unwrap();
    assert_eq!(plain.trace(), empty.trace());
    assert_eq!(plain.sensitivity("x", "T"), None);
}

/// A ball dropped from `h` that keeps the part `e` of its speed.
fn ball() -> Model {
    single(|c| {
        let gravity = c.parameter("g", 9.81, "m/s^2")?;
        let height = c.parameter("h", 1.0, "m")?;
        let part = c.parameter("e", 0.8, "1")?;
        let x = c.variable("x", "m")?;
        let kick = c.discrete("kick", "m/s", Expr::quantity(0.0, "m/s"))?;
        c.initial(&x, height, Priority::High)?;
        let hit = below(&x, Expr::quantity(0.0, "m"));
        let speed =
            Operator::Integral { input: -gravity, initial: kick.clone(), reset: Some(hit.clone()) };
        let v = c.operator("v", &speed)?;
        c.equation(x.der(), &v)?;
        c.when(hit, &[(&kick, -part * v)])
    })
}

#[test]
fn a_bouncing_ball_matches_its_closed_form() {
    let model = adjustable(&ball(), &["g", "h", "e"]);
    // Between the second and the third impact.
    let exact = |g: f64, h: f64, e: f64, t: f64| {
        let first = (2.0 * h / g).sqrt();
        let speed = g * first;
        let second = first + 2.0 * e * speed / g;
        let since = t - second;
        let v = e * e * speed;
        (v * since - 0.5 * g * since * since, v - g * since)
    };
    let (g, h, e) = (9.81, 1.0, 0.8);
    let mut run = followed(&model, tight(1e-8), &["g", "h", "e"]);
    let time = 1.3;
    run.advance(time).unwrap();
    let (x, v) = exact(g, h, e, time);
    close(run.value("x").unwrap(), x, 1e-6);
    close(run.value("v").unwrap(), v, 1e-6);
    let d = 1e-6;
    let slope = |a: (f64, f64), b: (f64, f64)| ((a.0 - b.0) / (2.0 * d), (a.1 - b.1) / (2.0 * d));
    let wanted = [
        ("g", slope(exact(g + d, h, e, time), exact(g - d, h, e, time))),
        ("h", slope(exact(g, h + d, e, time), exact(g, h - d, e, time))),
        ("e", slope(exact(g, h, e + d, time), exact(g, h, e - d, time))),
    ];
    for (name, (of_x, of_v)) in wanted {
        near(run.sensitivity("x", name).unwrap(), of_x, 1e-5);
        near(run.sensitivity("v", name).unwrap(), of_v, 1e-5);
    }
}

#[test]
fn a_switched_circuit_matches_its_closed_form() {
    // Charges until `level` is reached and discharges from then on.
    let model = single(|c| {
        let supply = c.parameter("V", 5.0, "V")?;
        let level = c.parameter("level", 3.0, "V")?;
        let time = c.parameter("T", 0.2, "s")?;
        let x = c.variable("x", "V")?;
        c.initial(&x, Expr::quantity(0.0, "V"), Priority::High)?;
        let mut chart = ChartBuilder::new();
        let (charge, discharge) = (chart.mode("charge"), chart.mode("discharge"));
        chart.equation(charge, &time * x.der(), supply - &x);
        chart.equation(discharge, time * x.der(), -&x);
        chart.transition(charge, discharge, above(&x, level));
        c.chart("switch", &chart).map(|_| ())
    });
    let model = adjustable(&model, &["V", "level", "T"]);
    let mut run = followed(&model, tight(1e-8), &["V", "level", "T"]);
    let time = 0.5;
    run.advance(time).unwrap();
    // It switches at T ln(V / (V - level)); x = level e^(-(t - then) / T).
    let (v, level, t) = (5.0_f64, 3.0, 0.2);
    let x = level * v / (v - level) * (-time / t).exp();
    close(run.value("x").unwrap(), x, 1e-7);
    near(run.sensitivity("x", "V").unwrap(), x * (1.0 / v - 1.0 / (v - level)), 1e-5);
    near(run.sensitivity("x", "level").unwrap(), x * (1.0 / level + 1.0 / (v - level)), 1e-5);
    near(run.sensitivity("x", "T").unwrap(), x * time / (t * t), 1e-5);
}

#[test]
fn stiff_equations_match_differenced_runs() {
    // Robertson's kinetics, with its three rates as parameters.
    let model = single(|c| {
        let a = c.parameter("a", 0.04, "1/s")?;
        let b = c.parameter("b", 1e4, "1/s")?;
        let d = c.parameter("d", 3e7, "1/s")?;
        let mut list = Vec::new();
        for (name, start) in [("x", 1.0), ("y", 0.0), ("z", 0.0)] {
            let variable = c.variable(name, "1")?;
            c.initial(&variable, start, Priority::High)?;
            list.push(variable);
        }
        let [x, y, z] = &list[..] else { unreachable!() };
        let slow = a * x - b * y * z;
        let fast = d * y * y;
        c.equation(x.der(), -&slow)?;
        c.equation(y.der(), slow - &fast)?;
        c.equation(x + y + z, 1.0)
    });
    let model = adjustable(&model, &["a", "b", "d"]);
    let mut run = followed(&model, tight(1e-7), &["a", "b", "d"]);
    let fine = tight(1e-10);
    for time in [0.4, 40.0, 4000.0] {
        run.advance(time).unwrap();
        for parameter in ["a", "b", "d"] {
            for variable in ["x", "y", "z"] {
                let wanted = differenced(&model, &fine, parameter, time, variable);
                near(run.sensitivity(variable, parameter).unwrap(), wanted, 1e-3);
            }
        }
    }
}

#[test]
fn a_pendulum_in_plane_coordinates_matches_differenced_runs() {
    let model = single(|c| {
        let length = c.parameter("L", 1.0, "m")?;
        let g = c.parameter("g", 9.81, "m/s^2")?;
        let (x, y) = (c.variable("x", "m")?, c.variable("y", "m")?);
        let (u, w) = (c.variable("u", "m/s")?, c.variable("w", "m/s")?);
        let force = c.variable("f", "1/s^2")?;
        c.initial(&x, 0.8 * &length, Priority::High)?;
        c.initial(&y, -0.6 * &length, Priority::Low)?;
        c.initial(&u, Expr::quantity(0.0, "m/s"), Priority::High)?;
        c.equation(x.der(), &u)?;
        c.equation(y.der(), &w)?;
        c.equation(u.der(), -(&force * &x))?;
        c.equation(w.der(), -(&force * &y) - g)?;
        c.equation(x.pow(2.0) + y.pow(2.0), length.pow(2.0))
    });
    let model = adjustable(&model, &["L", "g"]);
    let mut run = followed(&model, tight(1e-8), &["L", "g"]);
    for time in [0.3, 1.0, 2.1] {
        run.advance(time).unwrap();
        for parameter in ["L", "g"] {
            for variable in ["x", "y", "u", "f"] {
                let wanted = differenced(&model, &tight(1e-10), parameter, time, variable);
                near(run.sensitivity(variable, parameter).unwrap(), wanted, 2e-4);
            }
        }
    }
}

#[test]
fn events_at_a_time_and_samples_are_followed() {
    let model = single(|c| {
        let when = c.parameter("when", 0.3, "s")?;
        let rate = c.parameter("rate", 2.0, "1/s")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der(), -(&rate * &x))?;
        let held = c.discrete("held", "1", 0.0)?;
        let at = c.discrete("at", "s", Expr::quantity(0.0, "s"))?;
        let late = above(Expr::time(), when);
        c.when(late, &[(&held, x.previous()), (&at, Expr::time())])?;
        let y = c.variable("y", "1")?;
        c.initial(&y, 0.0, Priority::High)?;
        c.equation(y.der() * seconds(), held)
    });
    let model = adjustable(&model, &["when", "rate"]);
    let mut run = followed(&model, tight(1e-8), &["when", "rate"]);
    run.advance(1.0).unwrap();
    // held = e^(-rate when) and y = held (1 - when).
    let held = (-0.6_f64).exp();
    near(run.sensitivity("at", "when").unwrap(), 1.0, 1e-9);
    near(run.sensitivity("held", "when").unwrap(), -2.0 * held, 1e-6);
    near(run.sensitivity("held", "rate").unwrap(), -0.3 * held, 1e-6);
    near(run.sensitivity("y", "when").unwrap(), -2.0 * held * 0.7 - held, 1e-6);
    near(run.sensitivity("y", "rate").unwrap(), -0.3 * held * 0.7, 1e-6);
}

#[test]
fn an_impulse_is_followed() {
    // Two flywheels lock at the time `when`.
    let model = single(|c| {
        let when = c.parameter("when", 0.5, "s")?;
        let first = c.parameter("J1", 2.0, "kg*m^2")?;
        let second = Expr::quantity(1.0, "kg*m^2");
        let load = Expr::quantity(3.0, "N*m");
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let torque = c.variable("t", "N*m")?;
        c.initial(&a, Expr::quantity(10.0, "rad/s"), Priority::High)?;
        c.initial(&b, Expr::quantity(0.0, "rad/s"), Priority::High)?;
        let rad = Expr::quantity(1.0, "rad");
        c.equation(first * a.der() / &rad, load - &torque)?;
        c.equation(second * b.der() / &rad, &torque)?;
        let mut chart = ChartBuilder::new();
        let (free, locked) = (chart.mode("free"), chart.mode("locked"));
        chart.equation(free, torque, Expr::quantity(0.0, "N*m"));
        chart.equation(locked, a, b);
        chart.transition(free, locked, above(Expr::time(), when));
        c.chart("clutch", &chart).map(|_| ())
    });
    let model = adjustable(&model, &["when", "J1"]);
    let settings = Settings { conserve_impulses: true, ..tight(1e-9) };
    let mut run = followed(&model, settings, &["when", "J1"]);
    run.advance(1.0).unwrap();
    // The momentum 10 J1 + 3 t is all that matters.
    let speed = (10.0 * 2.0 + 3.0) / 3.0;
    near(run.value("b").unwrap(), speed, 1e-8);
    close(run.sensitivity("b", "when").unwrap(), 0.0, 1e-6);
    near(run.sensitivity("b", "J1").unwrap(), (10.0 - speed) / 3.0, 1e-6);
    assert!(run.warnings().is_empty(), "{}", text(run.warnings()));
}

#[test]
fn inputs_can_be_varied() {
    let model = single(|c| {
        let u = c.input("u", "V", Expr::quantity(1.0, "V"))?;
        let x = c.variable("x", "V")?;
        c.initial(&x, Expr::quantity(0.0, "V"), Priority::High)?;
        c.equation(seconds() * x.der(), u - &x)
    });
    let model = adjustable(&model, &[]);
    let mut run = followed(&model, Settings::default(), &["u"]);
    run.advance(1.0).unwrap();
    near(run.sensitivity("x", "u").unwrap(), 1.0 - (-1.0_f64).exp(), 1e-5);
}

#[test]
fn a_compromise_at_the_start_is_followed() {
    // The closest point to (p, 0.9) on a circle, both only weakly wanted.
    let model = single(|c| {
        let p = c.parameter("p", 0.6, "1")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, p, Priority::Low)?;
        c.initial(&y, 0.9, Priority::Low)?;
        c.equation(x.pow(2.0) + y.pow(2.0), 1.0)?;
        c.equation(x.der() * seconds(), y)
    });
    let model = adjustable(&model, &["p"]);
    let mut run = followed(&model, Settings::default(), &["p"]);
    run.start(&Start::Targets).unwrap();
    // x = p / sqrt(p^2 + 0.9^2)
    let square: f64 = 0.36 + 0.81;
    near(run.value("x").unwrap(), 0.6 / square.sqrt(), 1e-7);
    near(run.sensitivity("x", "p").unwrap(), 0.81 / square.powf(1.5), 1e-4);
}

#[test]
fn a_rectified_wave_is_followed_through_its_kinks() {
    let model = single(|c| {
        let drop = c.parameter("drop", 0.6, "1")?;
        let wave = (Expr::time() * 7.0 / seconds()).apply(UnaryOp::Sin) * 2.0;
        let current = below(&wave, &drop).select(0.0, wave - drop);
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(seconds() * x.der(), current - &x)
    });
    let model = adjustable(&model, &["drop"]);
    let mut run = followed(&model, tight(1e-8), &["drop"]);
    run.advance(3.0).unwrap();
    let wanted = differenced(&model, &tight(1e-10), "drop", 3.0, "x");
    near(run.sensitivity("x", "drop").unwrap(), wanted, 1e-5);
}

#[test]
fn slopes_that_jump_with_a_kink_do_not_end_the_run() {
    // x' = u with u = min(k (1 - x), 1/2): first a straight line up to the kink at
    // 1 - x = 1/(2 k), and then x = 1 - e^(-k (t - t1)) / (2 k).
    let model = single(|c| {
        let gain = c.parameter("k", 4.0, "1")?;
        let (x, u) = (c.variable("x", "1")?, c.variable("u", "1")?);
        let heat = c.variable("heat", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let wanted = gain * (1.0 - &x);
        c.equation(&u, wanted.combine(BinaryOp::Minimum, 0.5))?;
        // It is no state, and its slope jumps from zero.
        c.equation(&heat, &u * &u)?;
        c.equation(seconds() * x.der(), &u)
    });
    let model = adjustable(&model, &["k"]);
    let mut run = followed(&model, tight(1e-8), &["k"]);
    let (k, time) = (4.0_f64, 2.5);
    let since = time - (2.0 - 1.0 / k);
    run.advance(time).unwrap();
    let rest = (-k * since).exp() / (2.0 * k);
    near(run.value("x").unwrap(), 1.0 - rest, 1e-7);
    // A larger k is quicker after the kink, but this comes later by 1/k^2.
    let slope = rest * since;
    near(run.sensitivity("x", "k").unwrap(), slope, 1e-4);
    let current = k * rest;
    let falls = rest - k * slope;
    near(run.sensitivity("heat", "k").unwrap(), 2.0 * current * falls, 1e-4);
}

/// The current of a generator whose force is limited: a parameter of some millions
/// moves it so little that no step is short enough for the kink of its slope. The limit is no
/// event, as those within `nozc`.
#[test]
fn a_kink_in_the_slope_of_a_state_does_not_end_the_run() {
    // x' = w (min(k c (100 - t), 1000) - x). The slope s of x by k is zero until the
    // limit lets go at 50 s, and then s' = w (c (100 - t) - s).
    let (start, top, meets, w) = (4e6, 1000.0, 50.0, 100.0);
    let c = top / (start * meets);
    let model = single(|own| {
        let gain = own.parameter("k", start, "1")?;
        let x = own.variable("x", "1")?;
        own.initial(&x, top, Priority::High)?;
        let wanted = gain * (c * (2.0 * meets - Expr::time() / seconds()));
        let limited = wanted.combine(BinaryOp::Minimum, top).quiet();
        own.equation(seconds() * x.der(), w * (limited - &x))
    });
    let model = adjustable(&model, &["k"]);
    let mut run = followed(&model, tight(1e-10), &["k"]);
    let after = 0.02;
    run.advance(meets + after).unwrap();
    let late = meets + 1.0 / w;
    let slope = c * (late - after - late * (-w * after).exp());
    near(run.sensitivity("x", "k").unwrap(), slope, 1e-4);
}

#[test]
fn mistakes_are_explained() {
    let model = adjustable(&charging(), &["T"]);
    let mut run = Simulator::new(Arc::clone(&model), Settings::default()).unwrap();
    let message = text(&run.follow_sensitivities(&["V"]).unwrap_err());
    assert!(message.contains("`V` is neither an adjustable parameter nor an input"), "{message}");
    run.start(&Start::Targets).unwrap();
    let message = text(&run.follow_sensitivities(&["T"]).unwrap_err());
    assert!(message.contains("before the run starts"), "{message}");
    let late = single(|c| {
        let y = c.variable("y", "1")?;
        c.equation(&y, Expr::time() / seconds())?;
        let delay = Operator::Delay { input: y, delay: seconds(), maximum: None, history: None };
        c.operator("late", &delay)?;
        Ok(())
    });
    let mut run = Simulator::new(adjustable(&late, &[]), Settings::default()).unwrap();
    run.follow_sensitivities(&[]).unwrap();
    let mut run = Simulator::new(adjustable(&charging(), &["T"]), Settings::default()).unwrap();
    run.follow_sensitivities(&["T"]).unwrap();
    let other = Simulator::new(adjustable(&charging(), &["T"]), Settings::default()).unwrap();
    assert!(run.restore(&other.snapshot()).is_err());
}

#[test]
fn tables_and_host_functions_pass_sensitivities_on() {
    // x' = f(p) - g(x), with a table for f and a function of the host for g.
    let mut library = Library::new();
    let square = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
    let (points, values) = ([0.0, 1.0, 3.0], [0.0, 2.0, 10.0]);
    let table = library
        .gridded_table(
            &[(&points, "1")],
            (&values, "1"),
            Interpolation::Linear,
            Extrapolation::Linear,
        )
        .unwrap();
    let mut c = ComponentBuilder::new(&library, "Test");
    let p = c.parameter("p", 2.0, "1").unwrap();
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 1.0, Priority::High).unwrap();
    let leak = Expr::call(square, vec![x.clone()]);
    c.equation(x.der() * seconds(), Expr::lookup(&table, vec![p]) - leak).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = adjustable(&library.flatten(id).unwrap(), &["p"]);
    let mut run = followed(&model, tight(1e-8), &["p"]);
    run.set_host_functions(Arc::new(|_, values: &[f64], _| Ok(values[0] * values[0])));
    run.advance(20.0).unwrap();
    // At rest x is the root of f, which is 6 with a slope of 4.
    let root = 6.0_f64.sqrt();
    near(run.value("x").unwrap(), root, 1e-6);
    near(run.sensitivity("x", "p").unwrap(), 4.0 / (2.0 * root), 1e-5);
}

#[test]
fn events_that_only_happen_to_coincide_are_reported() {
    // Two equal timers whose levels are parameters of their own.
    let model = |levels: [f64; 2]| {
        single(move |c| {
            for (k, level) in levels.into_iter().enumerate() {
                let level = c.parameter(&format!("level{k}"), level, "1")?;
                let x = c.variable(&format!("x{k}"), "1")?;
                c.initial(&x, 0.0, Priority::High)?;
                let on = c.discrete(&format!("on{k}"), "1", 1.0)?;
                c.equation(seconds() * x.der(), &on - &x)?;
                c.when(above(&x, level), &[(&on, Expr::from(0.0))])?;
            }
            Ok(())
        })
    };
    let warnings = |levels: [f64; 2], names: &[&str]| {
        let mut run = followed(&adjustable(&model(levels), names), tight(1e-7), names);
        run.advance(1.5).unwrap();
        // x1 = level1^2 / (1 - level1) e^-t does not depend on the other level.
        let own = run.sensitivity("x1", "level0").unwrap();
        (own.abs() < 1e-6, text(run.warnings()))
    };
    let (is_right, message) = warnings([0.5, 0.5], &["level0"]);
    assert!(is_right || message.contains("several conditions change together"), "{message}");
    assert_eq!(warnings([0.5, 0.6], &["level0", "level1"]), (true, String::new()));
}

#[test]
fn a_snapshot_with_other_sensitivities_is_refused() {
    let model = adjustable(&charging(), &["T", "V"]);
    let mut first = followed(&model, Settings::default(), &["T"]);
    first.advance(0.1).unwrap();
    let mut second = followed(&model, Settings::default(), &["V"]);
    let message = text(&second.restore(&first.snapshot()).unwrap_err());
    assert!(message.contains("other sensitivities"), "{message}");
    let mut third = followed(&model, Settings::default(), &["T"]);
    third.restore(&first.snapshot()).unwrap();
    assert_eq!(third.sensitivity("x", "T"), first.sensitivity("x", "T"));
}
