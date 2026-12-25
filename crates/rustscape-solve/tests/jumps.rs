//! Functions whose value jumps: signs, whole numbers and remainders. The
//! moment of each jump is located, so that steps do not have to shrink there.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::PI;
use std::sync::Arc;

use common::{close, simulator, single, tight};
use rustscape_compile::{Options, compile};
use rustscape_ir::{BinaryOp, Expr, Model, Priority, UnaryOp};
use rustscape_solve::Simulator;

/// `u = 3 sin(2 pi t)`, `y = function(u)` and `z' = y`.
fn stepped(function: impl Fn(Expr) -> Expr) -> Model {
    single(|c| {
        let u = c.variable("u", "1")?;
        let y = c.variable("y", "1")?;
        let z = c.variable("z", "s")?;
        let phase = Expr::time() * (2.0 * PI) / Expr::quantity(1.0, "s");
        c.equation(&u, phase.apply(UnaryOp::Sin) * 3.0)?;
        c.equation(&y, function(Expr::from(&u)))?;
        c.initial(&z, Expr::quantity(0.0, "s"), Priority::High)?;
        c.equation(z.der(), &y)
    })
}

/// The integral of a function that is constant between jumps, from many points.
fn area(function: impl Fn(f64) -> f64, until: f64) -> f64 {
    const COUNT: u32 = 2_000_000;
    let width = until / f64::from(COUNT);
    let wave = |t: f64| 3.0 * (2.0 * PI * t).sin();
    (0..COUNT).map(|k| function(wave((f64::from(k) + 0.5) * width)) * width).sum()
}

#[test]
fn jumps_of_functions_are_located() {
    type Pair = (fn(Expr) -> Expr, fn(f64) -> f64);
    let cases: [Pair; 5] = [
        (|u| u.apply(UnaryOp::Floor), f64::floor),
        (|u| u.apply(UnaryOp::Ceil), f64::ceil),
        (|u| u.apply(UnaryOp::Sign), f64::signum),
        (|u| u.combine(BinaryOp::Modulo, Expr::from(0.7)), |u| u.rem_euclid(0.7)),
        (|u| (u * 2.0).apply(UnaryOp::Floor) / 2.0, |u| (2.0 * u).floor() / 2.0),
    ];
    for (k, (model, expected)) in cases.into_iter().enumerate() {
        let mut run = simulator(&stepped(model), tight(1e-8));
        for time in [0.13, 0.4, 0.61, 0.9] {
            run.advance(time).unwrap();
            let wave = 3.0 * (2.0 * PI * time).sin();
            close(run.value("y").unwrap(), expected(wave), 1e-9);
            let area = area(expected, time);
            assert!((run.value("z").unwrap() - area).abs() < 3e-6, "case {k} at {time}");
        }
        assert!(run.statistics().steps < 2000, "case {k}: {}", run.statistics().steps);
    }
}

/// `x' = sign(t - a)` gives `x(1) = 1 - 2 a`.
#[test]
fn sensitivities_follow_the_moment_of_a_change_of_sign() {
    let model = single(|c| {
        let a = c.parameter("a", 0.3, "s")?;
        let x = c.variable("x", "s")?;
        c.initial(&x, Expr::quantity(0.0, "s"), Priority::High)?;
        c.equation(x.der(), (Expr::time() - &a).apply(UnaryOp::Sign))
    });
    let options = Options { adjustable: vec!["a".to_owned()], ..Options::default() };
    let mut run =
        Simulator::new(Arc::new(compile(&model, &options).unwrap()), tight(1e-8)).unwrap();
    run.follow_sensitivities(&["a"]).unwrap();
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 0.4, 1e-8);
    close(run.sensitivity("x", "a").unwrap(), -2.0, 1e-6);
}

#[test]
fn a_remainder_by_zero_is_the_number() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, Expr::from(0.0), Priority::High)?;
        c.equation(x.der(), Expr::quantity(0.0, "1/s"))?;
        let time = Expr::time() / Expr::quantity(1.0, "s");
        c.equation(&y, (time + 5.0).combine(BinaryOp::Modulo, Expr::from(&x)))
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(2.0).unwrap();
    close(run.value("y").unwrap(), 7.0, 1e-12);
}

#[test]
fn a_quiet_condition_may_cause_a_jump() {
    // `u` is 1 while sin(2 pi t) is positive, and `x` follows it.
    let lag = 0.05_f64;
    let model = single(|c| {
        let v = c.variable("v", "1")?;
        let turn = Expr::time() * std::f64::consts::TAU / Expr::quantity(1.0, "s");
        c.equation(&v, turn.apply(UnaryOp::Sin))?;
        let u = c.variable("u", "1")?;
        let positive = v.combine(BinaryOp::Greater, 0.0);
        c.equation(&u, positive.select(1.0, 0.0).quiet())?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(x.der(), (u - &x) / Expr::quantity(lag, "s"))
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(0.75).unwrap();
    // Up for half a second, then down for a quarter.
    let expected = (1.0 - (-0.5 / lag).exp()) * (-0.25 / lag).exp();
    close(run.value("x").unwrap(), expected, 1e-7);
    close(run.value("u").unwrap(), 0.0, 1e-12);
}

/// A step may be needed only in a quiet part of another equation. Late in a run, no
/// step is short enough to pass it unnoticed.
#[test]
fn a_quiet_part_may_use_what_jumps() {
    let model = single(|c| {
        let u = c.variable("u", "1")?;
        let late = Expr::time().combine(BinaryOp::GreaterEqual, Expr::quantity(100.0, "s"));
        c.equation(&u, late.select(1.0, 0.0))?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let bounded = u.combine(BinaryOp::Minimum, 1.0).quiet();
        c.equation(x.der(), (bounded - &x) / Expr::quantity(1e-6, "s"))
    });
    for relative in [1e-5, 1e-7, 1e-9] {
        let mut run = simulator(&model, tight(relative));
        run.advance(100.000_002).unwrap();
        close(run.value("x").unwrap(), 1.0 - (-2.0_f64).exp(), 1e-4);
    }
}

/// Something that settles faster than time has digits follows a jump at once.
#[test]
fn a_value_can_settle_faster_than_time_can_tell() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        let z = c.variable("z", "s")?;
        c.initial(&x, 1.0, Priority::High)?;
        c.initial(&z, Expr::quantity(0.0, "s"), Priority::High)?;
        let sign = (Expr::time() - Expr::quantity(1.0, "s")).apply(UnaryOp::Sign);
        c.equation(Expr::quantity(1e-24, "s") * x.der(), 1.5 + 0.5 * sign - &x)?;
        c.equation(z.der(), &x)
    });
    let mut run = simulator(&model, tight(1e-8));
    run.advance(2.0).unwrap();
    close(run.value("x").unwrap(), 2.0, 1e-8);
    close(run.value("z").unwrap(), 3.0, 1e-7);
}

/// After an event, whoever steers a run can ask for a stop that is closer than
/// a thousandth of any step that time has digits for.
#[test]
fn a_stop_right_after_an_event_is_reached() {
    let model = single(|c| {
        let push = c.parameter("push", 1.0, "1")?;
        let x = c.variable("x", "1")?;
        c.equation(x.der() * Expr::quantity(1e-3, "s"), push - x)
    });
    let options = Options { adjustable: vec!["push".to_owned()], ..Options::default() };
    let compiled = Arc::new(compile(&model, &options).unwrap());
    for gap in [2e-19, 1e-18, 1e-17, 1e-16, 1e-15, 1e-12] {
        let mut run = Simulator::new(Arc::clone(&compiled), tight(1e-7)).unwrap();
        run.advance(1e-3).unwrap();
        run.set_parameter("push", 2.0).unwrap();
        let close_by = 1e-3 + gap;
        run.advance(close_by).unwrap_or_else(|errors| panic!("{gap}: {errors:?}"));
        assert_eq!(run.time().to_bits(), close_by.to_bits(), "{gap}");
        run.advance(2e-3).unwrap();
        // From 1 - 1/e towards 2.
        let end = 2.0 - (1.0 + (-1.0_f64).exp()) * (-1.0_f64).exp();
        close(run.value("x").unwrap(), end, 1e-5);
    }
}
