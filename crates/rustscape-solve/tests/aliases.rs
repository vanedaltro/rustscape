//! Steps that are much longer than the period of an oscillation do not miss it,
//! even if they are whole numbers of periods.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::PI;

use common::{close, simulator, single, text, tight};
use rustscape_ir::{Expr, Model, Priority, UnaryOp};
use rustscape_solve::Settings;

fn seconds(value: f64) -> Expr {
    Expr::quantity(value, "s")
}

/// `x' = 1 - cos(2 pi t / period)`, which is `x = t` but for a small part.
/// Whoever looks once in each period sees nothing move.
fn swinging(period: f64) -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let angle = Expr::time() * (2.0 * PI) / seconds(period);
        let rate = Expr::from(1.0) - angle.apply(UnaryOp::Cos);
        c.equation(x.der(), rate / seconds(1.0))
    })
}

#[test]
fn a_quick_oscillation_is_seen_in_long_steps() {
    for period in [0.02, 0.01, 0.005, 1e-3] {
        let mut run = simulator(&swinging(period), tight(1e-8));
        run.advance(1.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        close(run.value("x").unwrap(), 1.0, 1e-3);
    }
}

/// Whoever asks for a value every 10 ms ends each step there.
#[test]
fn a_quick_oscillation_is_seen_by_a_run_in_pieces() {
    let mut run = simulator(&swinging(1e-3), Settings::default());
    for k in 1..=50 {
        run.advance(0.01 * f64::from(k)).unwrap();
    }
    close(run.value("x").unwrap(), 0.5, 1e-3);
}

/// The angle is a state here: a shaft that turns evenly.
#[test]
fn a_quick_turn_is_seen_in_long_steps() {
    let model = single(|c| {
        let angle = c.variable("angle", "1")?;
        let x = c.variable("x", "1")?;
        c.initial(&angle, 0.0, Priority::High)?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(angle.der(), 2.0 * PI / seconds(1e-3))?;
        let rate = Expr::from(1.0) - angle.apply(UnaryOp::Cos);
        c.equation(x.der(), rate / seconds(1.0))
    });
    let mut run = simulator(&model, Settings::default());
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 1.0, 1e-3);
}

/// Its effect is far below the tolerance, and nobody has to wait for it.
#[test]
fn a_quick_oscillation_without_effect_costs_little() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let ripple = (Expr::time() * (2.0 * PI) / seconds(1e-9)).apply(UnaryOp::Sin);
        c.equation(x.der(), (Expr::from(1.0) - &x + ripple * 1e-12) / seconds(1.0))
    });
    let mut run = simulator(&model, tight(1e-6));
    run.advance(1.0).unwrap();
    close(run.value("x").unwrap(), 1.0 - (-1.0_f64).exp(), 1e-5);
    let steps = run.statistics().steps;
    assert!(steps < 200, "{steps} steps");
}
