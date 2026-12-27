//! Measures of runs and their derivatives, against closed forms and pairs of
//! runs.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::{E, PI};

use common::{close, experiment, near, q, single, text, tight};
use rustscape_analysis::{Experiment, Measure, Measured, Way, measure};
use rustscape_ir::{
    BinaryOp, ChartBuilder, Crossing, Expr, Model, Operator, Priority, Stop, Trigger,
};
use rustscape_solve::Sampling;

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Greater, b)
}

/// Measures with small tolerances, so that closed forms can be compared.
fn measured(base: &Experiment, measures: &[Measure], parameters: &[&str]) -> Measured {
    let base = base.clone().with_settings(tight(1e-8));
    measure(&base, measures, parameters).unwrap_or_else(|errors| panic!("{}", text(&errors)))
}

/// Compares all derivatives with those from pairs of runs.
#[track_caller]
fn agree(base: &Experiment, measures: &[Measure], parameters: &[&str], relative: f64) {
    let found = measured(base, measures, parameters);
    let fine = base.clone().with_settings(tight(1e-11));
    for (column, name) in parameters.iter().enumerate() {
        let default = base.model.adjustable().iter().find(|own| own.0 == *name).unwrap().1;
        let given = base.values.iter().rev().find(|own| own.0 == *name);
        let value = given.map_or(default, |own| own.1);
        let step = 1e-4 * value.abs();
        let run = |value: f64| measure(&fine.clone().with(name, value), measures, &[]).unwrap();
        let (upper, lower) = (run(value + step), run(value - step));
        for (row, own) in measures.iter().enumerate() {
            let ends = [&upper, &lower].map(|run| run.readings[row].value.unwrap());
            let wanted = (ends[0] - ends[1]) / (2.0 * step);
            let slope = found.slopes[(row, column)];
            let size = found.readings[row].value.unwrap().abs() / value.abs();
            let error = (slope - wanted).abs();
            assert!(error <= relative * size.max(wanted.abs()), "{own}, {name}: {slope}, {wanted}");
        }
    }
}

/// `x = a t e^(-t / T)`, whose largest value is `a T / e` at `T`.
fn hill() -> Model {
    single(|c| {
        let a = c.parameter("a", 2.0, "1/s")?;
        let time = c.parameter("T", 0.37, "s")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1/s")?);
        let negative = c.variable("negative", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&y, &a, Priority::High)?;
        c.equation(&time * y.der(), -&y)?;
        c.equation(x.der(), &y - &x / time)?;
        c.equation(negative, -x)
    })
}

#[test]
fn an_extreme_between_the_steps_is_found_at_its_own_moment() {
    let base = experiment(&hill(), &["a", "T"]).until(3.0);
    let measures = [Measure::largest("x"), Measure::smallest("negative"), Measure::smallest("x")];
    let found = measured(&base, &measures, &["a", "T"]);
    let (a, t) = (2.0, 0.37);
    for (row, sign) in [(0, 1.0), (1, -1.0)] {
        near(found.readings[row].value.unwrap(), sign * a * t / E, 1e-6);
        close(found.readings[row].time.unwrap(), t, 1e-4);
        near(found.slopes[(row, 0)], sign * t / E, 1e-5);
        near(found.slopes[(row, 1)], sign * a / E, 1e-5);
    }
    // The smallest value is the first one.
    assert_eq!(found.readings[2].time, Some(0.0));
    close(found.readings[2].value.unwrap(), 0.0, 1e-12);

    // Long steps do not matter: those of the default settings are longer.
    let coarse = measure(&base, &measures[..1], &["T"]).unwrap();
    near(coarse.readings[0].value.unwrap(), a * t / E, 1e-5);
    near(coarse.slopes[(0, 0)], a / E, 1e-4);
}

#[test]
fn means_and_integrals_match_their_closed_forms() {
    let base = experiment(&hill(), &["a", "T"]).until(1.0);
    let found = measured(&base, &[Measure::integral("x"), Measure::mean("x")], &["a", "T"]);
    let sum = |a: f64, t: f64| a * t * (t - (t + 1.0) * (-1.0 / t).exp());
    let d = 1e-5;
    let of_time = (sum(2.0, 0.37 + d) - sum(2.0, 0.37 - d)) / (2.0 * d);
    for row in 0..2 {
        near(found.readings[row].value.unwrap(), sum(2.0, 0.37), 1e-6);
        near(found.slopes[(row, 0)], sum(1.0, 0.37), 1e-5);
        near(found.slopes[(row, 1)], of_time, 1e-5);
        assert_eq!(found.readings[row].time, None);
    }
    // A mean is the integral for each second.
    let long = measured(&base.until(4.0), &[Measure::integral("x"), Measure::mean("x")], &["a"]);
    near(long.readings[0].value.unwrap(), 4.0 * long.readings[1].value.unwrap(), 1e-12);
    near(long.slopes[(0, 0)], 4.0 * long.slopes[(1, 0)], 1e-12);
}

/// Charges until `level` is reached and discharges from then on.
fn switched() -> Model {
    single(|c| {
        let supply = c.parameter("V", 5.0, "V")?;
        let level = c.parameter("level", 3.0, "V")?;
        let time = c.parameter("T", 0.2, "s")?;
        let x = c.variable("x", "V")?;
        let current = c.variable("current", "V/s")?;
        c.initial(&x, q(0.0, "V"), Priority::High)?;
        let mut chart = ChartBuilder::new();
        let (charge, discharge) = (chart.mode("charge"), chart.mode("discharge"));
        chart.equation(charge, &time * &current, supply - &x);
        chart.equation(discharge, time * &current, -&x);
        chart.transition(charge, discharge, above(&x, level));
        c.equation(x.der(), current)?;
        c.chart("switch", &chart).map(|_| ())
    })
}

#[test]
fn an_extreme_at_a_kink_moves_with_the_event() {
    let base = experiment(&switched(), &["V", "level", "T"]).until(0.5);
    let measures = [Measure::largest("x"), Measure::smallest("current")];
    let found = measured(&base, &measures, &["V", "level", "T"]);
    near(found.readings[0].value.unwrap(), 3.0, 1e-7);
    close(found.readings[0].time.unwrap(), 0.2 * 2.5_f64.ln(), 1e-6);
    // The tip is at the level, whatever the supply is.
    close(found.slopes[(0, 0)], 0.0, 1e-6);
    near(found.slopes[(0, 1)], 1.0, 1e-6);
    close(found.slopes[(0, 2)], 0.0, 1e-5);
    // The current jumps to `-level / T` there.
    near(found.readings[1].value.unwrap(), -15.0, 1e-7);
    close(found.slopes[(1, 0)], 0.0, 1e-5);
    near(found.slopes[(1, 1)], -5.0, 1e-6);
    near(found.slopes[(1, 2)], 75.0, 1e-5);
}

#[test]
fn an_extreme_can_be_at_an_end_of_the_run() {
    let base = experiment(&switched(), &["V", "level", "T"]).until(0.1);
    let found = measured(&base, &[Measure::largest("x"), Measure::end("x")], &["V", "T"]);
    let decay = (-0.5_f64).exp();
    for row in 0..2 {
        near(found.readings[row].value.unwrap(), 5.0 * (1.0 - decay), 1e-7);
        near(found.slopes[(row, 0)], 1.0 - decay, 1e-6);
        near(found.slopes[(row, 1)], -5.0 * decay * 0.1 / 0.04, 1e-6);
    }
    assert_eq!((found.readings[0].time, found.readings[1].time), (Some(0.1), None));

    // Without any time, all measures are those of the start.
    let start = measured(&base.until(0.0), &[Measure::largest("current")], &["V", "T"]);
    near(start.readings[0].value.unwrap(), 25.0, 1e-9);
    near(start.slopes[(0, 0)], 5.0, 1e-6);
    near(start.slopes[(0, 1)], -125.0, 1e-6);
}

#[test]
fn an_integral_follows_events_that_move() {
    // The current jumps at the event, so its integral depends on the moment.
    let base = experiment(&switched(), &["V", "level", "T"]).until(0.5);
    let measures = [
        Measure::integral("current"),
        Measure::integral("x"),
        Measure::mean("current"),
        Measure::end("x"),
    ];
    let found = measured(&base, &measures, &["V", "level", "T"]);
    // It is what the voltage has gained.
    near(found.readings[0].value.unwrap(), found.readings[3].value.unwrap(), 1e-6);
    for column in 0..3 {
        near(found.slopes[(0, column)], found.slopes[(3, column)], 1e-5);
    }
    agree(&base, &measures, &["V", "level", "T"], 1e-4);
}

#[test]
fn the_time_of_a_crossing_matches_its_closed_form() {
    let base = experiment(&switched(), &["V", "level", "T"]).until(0.5);
    let (v, level, t) = (5.0_f64, 3.0_f64, 0.2);
    let then = t * (v / (v - level)).ln();
    let measures = [
        Measure::reaches("x", 2.0),
        Measure::reaches_from("x", 2.0, Way::Rising),
        Measure::reaches_from("x", 2.0, Way::Falling),
        // The current jumps over this value.
        Measure::reaches("current", 0.0),
    ];
    let found = measured(&base, &measures, &["V", "level", "T"]);
    let rises = t * (v / (v - 2.0)).ln();
    let of_supply = t * (1.0 / v - 1.0 / (v - 2.0));
    for row in 0..2 {
        near(found.readings[row].value.unwrap(), rises, 1e-6);
        assert_eq!(found.readings[row].time, found.readings[row].value);
        near(found.slopes[(row, 0)], of_supply, 1e-5);
        close(found.slopes[(row, 1)], 0.0, 1e-9);
        near(found.slopes[(row, 2)], rises / t, 1e-5);
    }
    near(found.readings[2].value.unwrap(), then + t * 1.5_f64.ln(), 1e-6);
    near(found.slopes[(2, 1)], t / (v - level) + t / level, 1e-5);
    near(found.readings[3].value.unwrap(), then, 1e-6);
    near(found.slopes[(3, 0)], t * (1.0 / v - 1.0 / (v - level)), 1e-5);
    near(found.slopes[(3, 1)], t / (v - level), 1e-5);
    agree(&base, &measures, &["V", "level", "T"], 1e-4);
}

#[test]
fn a_crossing_that_never_happens_has_no_number() {
    let base = experiment(&hill(), &["a"]).until(3.0);
    let largest = 2.0 * 0.37 / E;
    let measures = [
        Measure::reaches("x", 1.0),
        Measure::reaches_from("x", 0.5 * largest, Way::Falling),
        // Only the summit between the steps is above this.
        Measure::reaches("x", largest * (1.0 - 1e-7)),
        // It begins there and never comes back.
        Measure::reaches("negative", 0.0),
    ];
    let found = measured(&base, &measures, &["a"]);
    assert_eq!((found.readings[0].value, found.readings[0].time), (None, None));
    assert!(found.slopes[(0, 0)].is_nan());
    assert!(found.readings[1].value.unwrap() > 0.37);
    close(found.readings[2].value.unwrap(), 0.37, 1e-3);
    assert_eq!(found.readings[3].value, None);
}

/// A model that ends its own run at a time that a parameter decides.
#[test]
fn a_run_that_the_model_ends_is_measured_to_there() {
    let model = single(|c| {
        let last = c.parameter("last", 2.0, "s")?;
        let rate = c.parameter("rate", 3.0, "1/s")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(x.der(), rate)?;
        let over = (Expr::time() - last) / q(1.0, "s");
        c.stop_on(&Crossing::of(&over).trigger(), Stop::Finish)
    });
    let base = experiment(&model, &["last", "rate"]).until(5.0);
    let measures = [
        Measure::mean("x"),
        Measure::integral("x"),
        Measure::integral("last"),
        Measure::end("x"),
        Measure::largest("x"),
    ];
    // With x = r t up to T: r T / 2, r T^2 / 2, T^2, r T and r T.
    let found = measured(&base, &measures, &["last", "rate"]);
    let wanted =
        [(3.0, 1.5, 1.0), (6.0, 6.0, 2.0), (4.0, 4.0, 0.0), (6.0, 3.0, 2.0), (6.0, 3.0, 2.0)];
    for (row, (value, of_time, of_rate)) in wanted.into_iter().enumerate() {
        near(found.readings[row].value.unwrap(), value, 1e-6);
        close(found.slopes[(row, 0)], of_time, 1e-5);
        close(found.slopes[(row, 1)], of_rate, 1e-5);
    }
    agree(&base, &measures, &["last", "rate"], 1e-4);
}

/// The time of a timer is a parameter here, and no condition shows it.
#[test]
fn a_timer_that_moves_has_derivatives_from_pairs() {
    let base = |moves: bool| {
        let model = single(|c| {
            let last = c.parameter("last", 2.0, "s")?;
            let rate = c.parameter("rate", 3.0, "1/s")?;
            let x = c.variable("x", "1")?;
            c.initial(&x, 0.0, Priority::High)?;
            c.equation(x.der(), rate)?;
            let then = if moves { last } else { q(2.0, "s") };
            c.stop_on(&Trigger::Timer(then, None), Stop::Finish)
        });
        experiment(&model, &["last", "rate"]).until(5.0)
    };
    let measures = [Measure::end("x"), Measure::integral("x")];
    let found = measured(&base(true), &measures, &["last", "rate"]);
    near(found.slopes[(0, 0)], 3.0, 1e-5);
    near(found.slopes[(1, 0)], 6.0, 1e-5);
    near(found.slopes[(1, 1)], 2.0, 1e-5);
    assert!(text(&found.warnings).contains("pairs of slightly different runs"));
    let fixed = measured(&base(false), &measures, &["rate"]);
    near(fixed.slopes[(1, 0)], 2.0, 1e-5);
    assert_eq!(text(&fixed.warnings), "");
}

/// A signal that stops at a value has met it, but only from its own side.
#[test]
fn a_value_that_is_only_touched_is_met_from_one_side() {
    let base = |back: bool| {
        let model = single(|c| {
            let rate = c.parameter("rate", 2.0, "1/s")?;
            let y = c.variable("y", "1")?;
            let t = rate * Expr::time();
            let falls = (1.0 - &t).combine(BinaryOp::Maximum, 0.0);
            c.equation(y, if back { falls.combine(BinaryOp::Maximum, t - 2.0) } else { falls })
        });
        experiment(&model, &["rate"]).until(4.0)
    };
    let zero = |way: Way| Measure::reaches_from("y", 0.0, way);
    for back in [false, true] {
        let measures = [zero(Way::Either), zero(Way::Falling), zero(Way::Rising)];
        let found = measured(&base(back), &measures, &["rate"]);
        for row in 0..2 {
            // At 1 / rate, and not at the next moment that is looked at.
            near(found.readings[row].value.unwrap(), 0.5, 1e-9);
            near(found.slopes[(row, 0)], -0.25, 1e-6);
        }
        assert_eq!(found.readings[2].value, None);
    }
}

/// A swinging mass that hits a wall and loses speed there.
#[test]
fn many_events_agree_with_pairs_of_runs() {
    let model = single(|c| {
        let gravity = c.parameter("g", 9.81, "m/s^2")?;
        let height = c.parameter("h", 1.0, "m")?;
        let part = c.parameter("e", 0.8, "1")?;
        let x = c.variable("x", "m")?;
        let kick = c.discrete("kick", "m/s", q(0.0, "m/s"))?;
        c.initial(&x, height, Priority::High)?;
        let hit = x.clone().combine(BinaryOp::Less, q(0.0, "m"));
        let speed =
            Operator::Integral { input: -gravity, initial: kick.clone(), reset: Some(hit.clone()) };
        let v = c.operator("v", &speed)?;
        c.equation(x.der(), &v)?;
        c.when(hit, &[(&kick, -part * v)])
    });
    let base = experiment(&model, &["g", "h", "e"]).until(1.3);
    let measures = [
        Measure::integral("x"),
        Measure::largest("v"),
        Measure::smallest("v"),
        Measure::reaches_from("v", 1.0, Way::Falling),
        Measure::end("x"),
    ];
    agree(&base, &measures, &["g", "h", "e"], 1e-4);
    let found = measured(&base, &measures, &["h", "e"]);
    // The first impact has the greatest speed: `sqrt(2 g h)`, and `e` of it
    // is left.
    let speed = (2.0 * 9.81_f64).sqrt();
    near(found.readings[2].value.unwrap(), -speed, 1e-6);
    near(found.slopes[(2, 0)], -speed / 2.0, 1e-5);
    near(found.readings[1].value.unwrap(), 0.8 * speed, 1e-6);
    near(found.slopes[(1, 1)], speed, 1e-5);
}

#[test]
fn a_model_with_a_delay_is_measured_with_pairs() {
    // x' = -k x(t - 1) with x = 1 before.
    let model = single(|c| {
        let k = c.parameter("k", 0.5, "1/s")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        let delay = Operator::Delay {
            input: x.clone(),
            delay: q(1.0, "s"),
            maximum: None,
            history: Some(Expr::from(1.0)),
        };
        let late = c.operator("late", &delay)?;
        c.equation(x.der(), -k * late)
    });
    let base = experiment(&model, &["k"]).until(1.0);
    let measures = [Measure::end("x"), Measure::integral("x"), Measure::reaches("x", 0.75)];
    let found = measured(&base, &measures, &["k"]);
    near(found.slopes[(0, 0)], -1.0, 1e-5);
    near(found.slopes[(1, 0)], -0.5, 1e-5);
    near(found.slopes[(2, 0)], -0.25 / 0.25, 1e-5);
    assert!(text(&found.warnings).contains("pairs of slightly different runs"));
}

/// Watching must not change the run, and an oscillation has the summits that it
/// should have.
#[test]
fn watching_changes_nothing() {
    let model = single(|c| {
        let w = c.parameter("w", 2.0 * PI, "1/s")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&y, 1.0, Priority::High)?;
        c.equation(x.der(), &w * &y)?;
        c.equation(y.der(), -w * x)
    });
    let base = experiment(&model, &["w"]).until(0.9);
    let ends = |watched: bool| {
        let mut run = base.simulator().unwrap();
        run.record(&["x"], Sampling::Steps).unwrap();
        if watched {
            run.set_watcher(Some(Box::new(|run, _| {
                assert!(run.values_during(run.time()).iter().all(|value| value.is_finite()));
            })));
        }
        run.advance(0.9).unwrap();
        run.trace().clone()
    };
    assert_eq!(ends(true), ends(false));
    let found = measured(&base, &[Measure::largest("x"), Measure::smallest("x")], &["w"]);
    close(found.readings[0].time.unwrap(), 0.25, 1e-3);
    near(found.readings[0].value.unwrap(), 1.0, 1e-5);
    close(found.slopes[(0, 0)], 0.0, 1e-5);
    close(found.readings[1].time.unwrap(), 0.75, 1e-3);
}

#[test]
fn a_wrong_request_says_why() {
    let base = experiment(&hill(), &["a"]).until(1.0);
    let wrong =
        [Measure::end("nothing"), Measure::reaches("x", f64::NAN), Measure::function("mine")];
    let message = text(&measure(&base, &wrong, &["b"]).unwrap_err());
    for part in ["`nothing`", "`b`", "cannot reach NaN", "function of the program"] {
        assert!(message.contains(part), "{message}");
    }
    let message = text(&measure(&base.until(-1.0), &wrong[..0], &[]).unwrap_err());
    assert!(message.contains("cannot end"), "{message}");
}

#[test]
fn a_parameter_can_be_measured_too() {
    let base = experiment(&hill(), &["a", "T"]).until(3.0);
    let measures = [Measure::end("T"), Measure::integral("a"), Measure::end("x")];
    let found = measured(&base, &measures, &["a", "T"]);
    assert_eq!(found.readings[0].value, Some(0.37));
    assert_eq!(found.readings[1].value, Some(6.0));
    let slopes = |row: usize| [found.slopes[(row, 0)], found.slopes[(row, 1)]];
    assert_eq!((slopes(0), slopes(1)), ([0.0, 1.0], [3.0, 0.0]));
    assert!(slopes(2)[0] > 0.0);
    let errors = measure(&base, &[Measure::reaches("T", 1.0)], &[]).unwrap_err();
    assert!(text(&errors).contains("does not change"), "{}", text(&errors));
}
