//! Steps of a fixed length that meet an event.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, simulator, single, tight};
use rustscape_ir::{Action, BinaryOp, Expr, Model, Operator, Priority};
use rustscape_solve::{Method, Settings};

/// The methods that can use steps of a fixed length.
const METHODS: [Method; 4] = [
    Method::BackwardEuler,
    Method::Trapezoidal,
    Method::Bdf { max_order: 2 },
    Method::Bdf { max_order: 5 },
];

fn seconds(value: f64) -> Expr {
    Expr::quantity(value, "s")
}

/// `a <= b` or `a < b`.
fn below(a: &Expr, b: f64, or_equal: bool) -> Expr {
    let op = if or_equal { BinaryOp::LessEqual } else { BinaryOp::Less };
    a.clone().combine(op, seconds(b))
}

/// An edge from 0 to 1 within a millisecond after 0.1 s, at `since` zero.
fn edge(since: &Expr) -> Expr {
    let rising = since.clone() / seconds(1e-3);
    below(since, 0.0, true).select(0.0, below(since, 1e-3, false).select(rising, 1.0))
}

fn since(start: f64) -> Expr {
    Expr::time() - seconds(start)
}

/// `x` is the integral of a signal.
fn integral(signal: Expr) -> Model {
    single(|c| {
        let (u, x) = (c.variable("u", "1")?, c.variable("x", "s")?);
        c.equation(&u, signal)?;
        c.initial(&x, seconds(0.0), Priority::High)?;
        c.equation(x.der(), &u)
    })
}

fn at_the_end(model: &Model, method: Method, step: f64) -> f64 {
    let settings = Settings { method, fixed_step: Some(step), ..tight(1e-8) };
    let mut run = simulator(model, settings);
    run.advance(1.0).unwrap();
    run.value("x").unwrap()
}

/// At the end of a step of 0.2 s that begins with the edge, its straight line has
/// reached 200. Nothing of that belongs to the edge.
#[test]
fn a_step_ends_where_an_edge_does() {
    let model = integral(edge(&since(0.1)));
    for method in METHODS {
        // The edge itself counts with its last value, for which 0.5 ms are too much.
        close(at_the_end(&model, method, 0.2), 0.8995, 5.1e-4);
    }
}

/// An edge can be shorter than the time to which events are known. It is then over
/// as soon as the step begins.
#[test]
fn a_very_short_edge_does_not_go_on_either() {
    for (width, event_tolerance) in [(5e-11, 1e-10), (5e-7, 1e-5), (2e-9, 1e-10), (1e-12, 1e-10)] {
        let after = since(0.1);
        let rising = after.clone() / seconds(width);
        let high = below(&after, width, false).select(rising, 1.0);
        let model = integral(below(&after, 0.0, true).select(0.0, high));
        for method in METHODS {
            for step in [0.2, 0.1, 0.03, 0.007] {
                let fixed_step = Some(step);
                let settings = Settings { method, fixed_step, event_tolerance, ..tight(1e-8) };
                let mut run = simulator(&model, settings);
                run.advance(1.0).unwrap();
                close(run.value("x").unwrap(), 0.9, 3.0 * event_tolerance.max(width));
            }
        }
    }
}

/// The same for a signal that reaches its input at a limited rate.
#[test]
fn a_step_ends_where_a_rate_limit_does() {
    let model = single(|c| {
        let x = c.variable("x", "s")?;
        let input = below(&since(0.1), 0.0, true).select(0.0, 1.0);
        let rate = || Expr::quantity(1e3, "1/s");
        let y = c.operator("y", &Operator::Slew { input, rise: rate(), fall: rate() })?;
        c.initial(&x, seconds(0.0), Priority::High)?;
        c.equation(x.der(), y)
    });
    for method in METHODS {
        close(at_the_end(&model, method, 0.2), 0.8995, 5.1e-4);
    }
}

/// What the line would do after the edge must not violate a condition either.
#[test]
fn a_check_does_not_see_beyond_an_edge() {
    let model = single(|c| {
        let x = c.variable("x", "s")?;
        c.initial(&x, seconds(0.0), Priority::High)?;
        c.equation(x.der(), edge(&since(0.1)) - edge(&since(0.102)))?;
        c.assert(x.combine(BinaryOp::Less, seconds(0.01)), "x is too large", Action::Error)
    });
    for method in METHODS {
        close(at_the_end(&model, method, 0.2), 2e-3, 1.1e-3);
    }
}

/// `x' = -x` from 1, and `y' = 1 - 4 y` from the moment at which `x` is 0.3. That
/// moment is not known beforehand.
#[test]
fn a_step_ends_where_a_state_causes_an_event() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 1.0, Priority::High)?;
        c.initial(&y, 0.0, Priority::High)?;
        c.equation(x.der() * seconds(1.0), -&x)?;
        let on = x.combine(BinaryOp::Less, 0.3);
        c.equation(y.der() * seconds(1.0), on.select(1.0 - 4.0 * &y, 0.0))
    });
    let exact = (1.0 - (-4.0 * (2.0 + 0.3_f64.ln())).exp()) / 4.0;
    let error = |method: Method, step: f64| {
        let settings = Settings { method, fixed_step: Some(step), ..tight(1e-10) };
        let mut run = simulator(&model, settings);
        run.advance(2.0).unwrap();
        let counts = run.statistics();
        // Finding the end takes few attempts.
        assert!(counts.rejected_steps <= 4, "{method:?} {step}: {}", counts.rejected_steps);
        (run.value("y").unwrap() - exact).abs()
    };
    for (method, order) in [(Method::BackwardEuler, 1.0), (Method::Trapezoidal, 2.0)] {
        let observed = (error(method, 0.02) / error(method, 0.0025)).log2() / 3.0;
        assert!(observed > order - 0.25, "{method:?}: {observed}");
    }
}

/// Events that come one after another without end are still noticed, although
/// every step now ends at its event.
#[test]
fn a_signal_with_too_many_events_is_an_error() {
    let phase = Expr::time().combine(BinaryOp::Modulo, seconds(5e-10));
    let model = integral(below(&phase, 2.5e-10, false).select(1.0, 0.0));
    for method in METHODS {
        for step in [0.03, 1e-4] {
            let settings = Settings { method, fixed_step: Some(step), ..tight(1e-8) };
            let mut run = simulator(&model, settings);
            // Far too short a time to wait for an end of the events.
            let errors = run.advance(1e-6).err().unwrap_or_default();
            let message = common::text(&errors);
            assert!(message.contains("change too fast"), "{method:?} {step}: {message}");
        }
    }
}
