//! Counters, tallies and results that are handed over during a run.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{close, simulator, single, tight};
use rustscape_ir::{BinaryOp, Expr, Model, Priority};
use rustscape_solve::{Method, Sampling, Settings};

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

/// `x' = -x / (1 s)` from one, and a switch on `x > 0.5` whose state `y` is.
fn decay() -> Model {
    single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der(), -(&x / q(1.0, "s")))?;
        let high = x.combine(BinaryOp::Greater, 0.5);
        c.equation(y, high.select(1.0, 0.0))
    })
}

#[test]
fn work_is_counted_from_the_start() {
    let model = decay();
    let mut run = simulator(&model, tight(1e-6));
    run.advance(1.0).unwrap();
    let work = run.statistics();
    let steps = run.trace().times.len() as u64;
    // One row for the start and two at the event; the step before it is cut.
    assert_eq!((work.steps, work.events), (steps - 2, 1));
    assert!(work.newton_iterations >= work.steps && work.factorisations > 0);
    let sources = run.event_sources();
    assert_eq!(sources.len(), 1);
    assert_eq!((sources[0].count, sources[0].component.as_str()), (1, "Test"));
    assert_eq!(sources[0].description, "the condition `x > 0.5`");
    assert!(sources[0].origin.to_string().contains("counts.rs"));
    run.start(&rustscape_solve::Start::Targets).unwrap();
    let again = run.statistics();
    assert_eq!((again.steps, again.events, again.rejected_steps), (0, 0, 0));
}

#[test]
fn rejected_steps_are_counted() {
    // A sudden pulse in a smooth wave surprises the error control.
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        let distance = (Expr::time() - q(0.5, "s")) / q(1e-3, "s");
        c.equation(x.der(), q(1.0, "1/s") / (Expr::from(1.0) + &distance * &distance))
    });
    let settings = Settings { max_step: Some(0.2), ..tight(1e-7) };
    let mut run = simulator(&model, settings);
    run.advance(1.0).unwrap();
    assert!(run.statistics().rejected_steps > 0);
}

#[test]
fn a_tally_integrates_without_changing_the_run() {
    let model = decay();
    let mut plain = simulator(&model, tight(1e-8));
    plain.advance(2.0).unwrap();
    let mut run = simulator(&model, tight(1e-8));
    let x = (0..run.model().symbol_count())
        .find(|k| run.model().name(run.model().symbol_at(*k)) == "x")
        .unwrap();
    run.set_tally(
        2,
        Arc::new(move |samples, totals| {
            totals[0] += samples.iter().map(|s| s.weight * s.values[x]).sum::<f64>();
            totals[1] += samples[samples.len() - 1].values[x] - samples[0].values[x];
        }),
    );
    run.advance(2.0).unwrap();
    assert_eq!(run.trace(), plain.trace());
    let lost = 1.0 - (-2.0_f64).exp();
    close(run.totals()[0], lost, 1e-7);
    close(run.totals()[1], -lost, 1e-7);
    // The start sets them back.
    run.start(&rustscape_solve::Start::Targets).unwrap();
    assert_eq!(run.totals(), [0.0, 0.0]);
}

#[test]
fn rows_can_be_taken_during_a_run() {
    let model = decay();
    let mut plain = simulator(&model, tight(1e-6));
    plain.advance(1.0).unwrap();
    let mut run = simulator(&model, tight(1e-6));
    let mut times = Vec::new();
    run.advance_with(1.0, &mut |trace| {
        times.append(&mut trace.times);
        trace.values.iter_mut().for_each(Vec::clear);
        Ok(())
    })
    .unwrap();
    assert_eq!(times, plain.trace().times);
    assert_eq!(run.trace().times.len(), 0);
}

#[test]
fn an_interval_can_include_events() {
    let model = decay();
    for method in [Method::Bdf { max_order: 5 }, Method::Trapezoidal] {
        let mut run = simulator(&model, Settings { method, ..tight(1e-6) });
        run.record(&["x", "y"], Sampling::EveryAndEvents(0.25)).unwrap();
        run.advance(1.0).unwrap();
        let trace = run.trace();
        assert_eq!(trace.times.len(), 7);
        close(trace.times[3], 2.0_f64.ln(), 1e-4);
        assert_eq!(trace.times[3], trace.times[4]);
        let expected = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0];
        trace.get("y").unwrap().iter().zip(expected).for_each(|(y, e)| close(*y, e, 1e-12));
    }
}
