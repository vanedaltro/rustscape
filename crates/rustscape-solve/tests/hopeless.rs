//! Runs that nobody can wait for end soon and say why.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::PI;

use common::{close, simulator, single, text, tight};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, Crossing, Diagnostic, Expr, Model, Priority, Stop, UnaryOp,
};
use rustscape_solve::{Progress, Settings};

fn seconds(value: f64) -> Expr {
    Expr::quantity(value, "s")
}

/// The text of the error that these tests expect.
fn failure(errors: &[Diagnostic]) -> String {
    assert_eq!(errors[0].code.as_deref(), Some("too-many-steps"), "{}", text(errors));
    text(errors)
}

/// `x' = f - x` in seconds.
fn follows(c: &mut ComponentBuilder, f: impl Into<Expr>) -> Result<Expr, Diagnostic> {
    let x = c.variable("x", "1")?;
    c.initial(&x, 0.0, Priority::High)?;
    c.equation(x.der(), (f.into() - &x) / seconds(1.0))?;
    Ok(x)
}

/// A bound of `during` up to 0.1 s and of 1 s later.
fn bounded(during: f64) -> Model {
    single(|c| {
        follows(c, 1.0)?;
        let early = Expr::time().combine(BinaryOp::Less, seconds(0.1));
        c.bound_step(early.select(seconds(during), seconds(1.0)))
    })
}

fn sine(period: f64) -> Expr {
    (Expr::time() * (2.0 * PI) / seconds(period)).apply(UnaryOp::Sin)
}

#[test]
fn a_bound_of_zero_for_the_step_is_named() {
    let mut run = simulator(&bounded(0.0), Settings::default());
    let error = failure(&run.advance(1.0).unwrap_err());
    assert!(error.contains("the model allows no step above 0.0 s here"), "{error}");
    assert!(run.statistics().steps <= 10_000);
    // The same if somebody else asks for the steps.
    let mut run = simulator(&bounded(0.0), Settings::default());
    let error = (0..20_000).find_map(|_| run.step(1.0).err()).unwrap();
    assert!(failure(&error).contains("allows no step above"));
}

#[test]
fn short_bounds_that_end_are_no_mistake() {
    let mut run = simulator(&bounded(2e-6), tight(1e-8));
    assert_eq!(run.advance(1.0).unwrap(), Progress::Reached);
    assert!(run.statistics().steps > 50_000);
    close(run.value("x").unwrap(), 1.0 - (-1.0_f64).exp(), 1e-6);
}

#[test]
fn an_oscillation_far_below_what_the_run_resolves_is_named() {
    let model = single(|c| follows(c, sine(1e-28)).map(drop));
    let mut run = simulator(&model, Settings::default());
    let error = failure(&run.advance(1e4).unwrap_err());
    assert!(error.contains("`x` changes the most"), "{error}");
}

#[test]
fn a_model_that_can_end_the_run_may_go_on() {
    // 1e13 steps would be needed to the time that is asked for.
    let model = single(|c| {
        let x = follows(c, 1.0)?;
        let bound = seconds(1e-8);
        c.bound_step(bound)?;
        c.stop_on(&Crossing::of(&(x - 1e-3)).trigger(), Stop::Finish)
    });
    let mut run = simulator(&model, Settings::default());
    assert_eq!(run.advance(1e5).unwrap(), Progress::Finished);
    assert!(run.statistics().steps > 90_000);
    close(run.time(), -(-1e-3_f64).ln_1p(), 1e-8);
}
