//! Recorders of a run that goes back to a saved state.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, simulator, single, tight};
use rustscape_ir::{BinaryOp, Expr, Model, Priority};
use rustscape_solve::{ExplainedChange, MomentRecorder, SpanRecorder, Start};

/// `x' = 1 - x + y` with an event at 1.2 s that takes one off `y`.
fn model() -> Model {
    single(|c| {
        let x = c.variable("x", "1")?;
        let y = c.variable("y", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let late = Expr::time().combine(BinaryOp::Greater, Expr::quantity(1.2, "s"));
        c.equation(&y, late.select(-1.0, 0.0))?;
        c.equation(x.der() * Expr::quantity(1.0, "s"), Expr::from(1.0) - &x + &y)
    })
}

/// Explains the change of `x` from 0.5 s to 2 s, with a detour that is taken back.
fn change(detour: Option<(f64, f64)>) -> ExplainedChange {
    let mut run = simulator(&model(), tight(1e-8));
    let recorder = SpanRecorder::new(&mut run, "x", 0.5, 2.0).unwrap();
    run.set_watcher(Some(recorder.watcher()));
    run.start(&Start::Targets).unwrap();
    recorder.begin(&run);
    if let Some((at, until)) = detour {
        run.advance(at).unwrap();
        let saved = run.snapshot();
        run.advance(until).unwrap();
        run.restore(&saved).unwrap();
    }
    run.advance(2.0).unwrap();
    run.explain_change(&recorder).unwrap()
}

#[test]
fn a_detour_that_was_taken_back_does_not_count() {
    let straight = change(None);
    // x = 1 - exp(-t) until 1.2 s, then it falls towards 0.
    let low = 1.0 - (-0.5_f64).exp();
    let high = 1.0 - (-1.2_f64).exp();
    close(straight.before, low, 1e-6);
    close(straight.after, high * (-0.8_f64).exp(), 1e-6);
    for detour in [(0.2, 0.4), (0.2, 1.9), (0.8, 1.1), (0.8, 1.9), (1.5, 1.8)] {
        let own = change(Some(detour));
        close(own.before, straight.before, 1e-6);
        close(own.after, straight.after, 1e-6);
        assert_eq!(own.causes.len(), straight.causes.len(), "{detour:?}: {own}");
        for (a, b) in own.causes.iter().zip(&straight.causes) {
            assert_eq!((a.kind, &a.name), (b.kind, &b.name), "{detour:?}: {own}");
            assert!((a.contribution - b.contribution).abs() < 1e-3, "{detour:?}: {own}");
        }
        assert!(own.remainder.abs() < 1e-3, "{detour:?}: {own}");
    }
}

#[test]
fn a_moment_is_that_of_the_last_course() {
    let mut run = simulator(&model(), tight(1e-8));
    let recorder = MomentRecorder::new(&mut run, "y", 1.5);
    run.set_watcher(Some(recorder.watcher()));
    run.start(&Start::Targets).unwrap();
    run.advance(1.0).unwrap();
    let saved = run.snapshot();
    run.advance(1.8).unwrap();
    run.restore(&saved).unwrap();
    run.advance(1.5).unwrap();
    let value = run.explain_value("y", &recorder).unwrap();
    close(value.value, -1.0, 1e-12);
    close(value.time, 1.5, 0.0);
}
