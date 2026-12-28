//! Functions and inputs that the host program supplies.
#![allow(clippy::unwrap_used)]

mod common;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{close, simulator, single, text, tight};
use rustscape_compile::{InputDerivative, Options, compile};
use rustscape_ir::{ComponentBuilder, Expr, HostError, Library, Model, Priority};
use rustscape_solve::{InputFunction, Sampling, Settings, Simulator, interruptible};

fn second() -> Expr {
    Expr::quantity(1.0, "s")
}

/// `y` is the integral of the input `u`.
fn integrator() -> Model {
    single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let y = c.variable("y", "1")?;
        c.initial(&y, 0.0, Priority::High)?;
        c.equation(y.der() * second(), u)
    })
}

fn sampled(interval: f64, value: impl Fn(f64) -> f64 + Send + Sync + 'static) -> InputFunction {
    InputFunction::sampled(interval, Arc::new(move |time| Ok(value(time))))
}

fn continuous(value: impl Fn(f64) -> f64 + Send + Sync + 'static) -> InputFunction {
    InputFunction::continuous(Arc::new(move |time| Ok(value(time))))
}

#[test]
fn a_sampled_input_keeps_each_value() {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let function = sampled(0.25, move |time| {
        seen.lock().unwrap().push(time);
        time
    });
    let mut run = simulator(&integrator(), Settings::default());
    run.set_input_function("u", function).unwrap();
    run.advance(1.0).unwrap();
    // 0.25 s each of 0, 0.25, 0.5 and 0.75.
    close(run.value("y").unwrap(), 0.375, 1e-12);
    // The sample at the end belongs to what follows.
    assert_eq!(run.value("u"), Some(0.75));
    run.advance(1.25).unwrap();
    close(run.value("y").unwrap(), 0.625, 1e-12);
    assert_eq!(*asked.lock().unwrap(), [0.0, 0.25, 0.5, 0.75, 1.0]);
    let trace = run.trace();
    let at = trace.times.iter().position(|time| *time == 0.5).unwrap();
    assert_eq!(trace.times[at + 1], 0.5);
    assert_eq!(trace.get("u").unwrap()[at..=at + 1], [0.25, 0.5]);
}

#[test]
fn samples_do_not_depend_on_how_a_run_is_divided() {
    let run = |stops: &[f64]| {
        let settings = Settings { max_step: Some(0.02), ..Settings::default() };
        let mut run = simulator(&integrator(), settings);
        run.set_input_function("u", sampled(0.1, |time| 1.0 + time * time)).unwrap();
        run.record(&[], Sampling::Every(0.1)).unwrap();
        for stop in stops {
            run.advance(*stop).unwrap();
        }
        run.trace().clone()
    };
    let whole = run(&[1.0]);
    // Not 0.3: three times 0.1 is a little more, and so is the time of the row.
    let parts = run(&[0.1, 0.2, 0.55, 0.8, 1.0]);
    assert_eq!(whole.get("u"), parts.get("u"));
    let (whole, parts) = (whole.get("y").unwrap(), parts.get("y").unwrap());
    let sum: f64 = (0..10).map(|k| 0.1 * (1.0 + 0.01 * f64::from(k * k))).sum();
    close(*whole.last().unwrap(), sum, 1e-9);
    close(*parts.last().unwrap(), sum, 1e-9);
}

#[test]
fn a_continuous_input_is_followed_within_steps() {
    let mut run = simulator(&integrator(), tight(1e-9));
    run.set_input_function("u", continuous(|time| 3.0 * time * time)).unwrap();
    run.advance(2.0).unwrap();
    close(run.value("y").unwrap(), 8.0, 1e-6);
    assert_eq!(run.value("u"), Some(12.0));
    assert_eq!(run.input("u"), Some(12.0));
    // A value takes the place of the function.
    run.set_input("u", 0.0).unwrap();
    run.advance(3.0).unwrap();
    close(run.value("y").unwrap(), 8.0, 1e-6);
}

/// Between long quiet stretches, a short pulse is not missed, and the integral of
/// straight lines is that of trapezoids.
#[test]
fn an_input_through_points_is_followed_exactly() {
    let points = [
        (0.5, 1.0),
        (100.0, 1.0),
        (200.0, 1.0),
        (200.001, 501.0),
        (200.002, 1.0),
        // A jump.
        (300.0, 1.0),
        (300.0, 3.0),
        (400.0, 5.0),
    ];
    // 1 before the first point, 5 after the last one.
    let area = |to: f64| match to {
        _ if to <= 200.0 => to,
        _ if to <= 300.0 => to + 0.5,
        _ if to <= 400.0 => 300.5 + 3.0 * (to - 300.0) + 0.01 * (to - 300.0).powi(2),
        _ => 700.5 + 5.0 * (to - 400.0),
    };
    let input = InputFunction::through(&points).unwrap();
    for stops in [vec![450.0], vec![0.25, 0.5, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0]] {
        let mut run = simulator(&integrator(), tight(1e-9));
        run.set_input_function("u", input.clone()).unwrap();
        for stop in stops {
            run.advance(stop).unwrap();
            close(run.value("y").unwrap(), area(stop), 1e-6);
        }
        assert_eq!(run.value("u"), Some(5.0));
        // Equal values are no reason for a step.
        let events = run.trace().times.windows(2).filter(|own| own[0] == own[1]).count();
        assert_eq!(events, 5);
    }
    let mut run = simulator(&integrator(), tight(1e-9));
    run.set_input_function("u", input.shifted(2.0)).unwrap();
    run.advance(200.5).unwrap();
    close(run.value("y").unwrap(), 201.0 + 401.0, 1e-6);

    // Times that rounding moves a little do not stop a run.
    let many: Vec<(f64, f64)> = (0..3000).map(|k| (f64::from(k) * 0.1, f64::from(k % 7))).collect();
    let mut run = simulator(&integrator(), tight(1e-9));
    run.set_input_function("u", InputFunction::through(&many).unwrap()).unwrap();
    run.advance(299.9).unwrap();
    let sum: f64 = many.windows(2).map(|own| 0.05 * (own[0].1 + own[1].1)).sum();
    // Each point begins the steps anew, whose errors add up.
    close(run.value("y").unwrap(), sum, 1e-2);

    for (points, part) in [
        (vec![], "at least one"),
        (vec![(0.0, f64::NAN)], "not finite"),
        (vec![(1.0, 0.0), (0.5, 0.0)], "0.5 s follows one at 1 s"),
    ] {
        let message = InputFunction::through(&points).unwrap_err().message;
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn a_failure_stops_the_run_at_the_last_good_step() {
    for is_sampled in [true, false] {
        let (broken, asked) = (Arc::new(AtomicBool::new(true)), Arc::new(AtomicUsize::new(0)));
        let (is_broken, count) = (Arc::clone(&broken), Arc::clone(&asked));
        let value = move |time: f64| {
            count.fetch_add(1, Ordering::Relaxed);
            if time >= 0.5 && is_broken.load(Ordering::Relaxed) {
                return Err(HostError::new("no more data", 42_u8));
            }
            Ok(1.0)
        };
        let value = Arc::new(value);
        let function = if is_sampled {
            InputFunction::sampled(0.1, value)
        } else {
            InputFunction::continuous(value)
        };
        let mut run = simulator(&integrator(), Settings::default());
        run.set_input_function("u", function).unwrap();
        let errors = run.advance(1.0).unwrap_err();
        assert_eq!(errors.len(), 1, "{}", text(&errors));
        assert_eq!(errors[0].code.as_deref(), Some("host-function-failed"));
        for part in ["`u` failed at 0.5", "no more data"] {
            assert!(errors[0].message.contains(part), "{}", errors[0].message);
        }
        let cause = errors[0].cause.as_ref().unwrap();
        assert_eq!(cause.error.value::<u8>(), Some(&42));
        assert!(cause.time >= 0.5 && cause.time < 0.52, "{}", cause.time);
        let time = run.time();
        assert!(time <= 0.5 && time > 0.4, "{time}");
        close(run.value("y").unwrap(), time, 1e-9);
        assert_eq!(run.trace().times.last(), Some(&time));
        // It is asked once again for each attempt, not more often.
        let before = asked.load(Ordering::Relaxed);
        assert!(run.advance(1.0).is_err());
        assert!(asked.load(Ordering::Relaxed) - before <= 8);
        broken.store(false, Ordering::Relaxed);
        run.advance(1.0).unwrap();
        close(run.value("y").unwrap(), 1.0, 1e-9);
    }
}

#[test]
fn a_function_without_a_number_or_a_name_is_refused() {
    let mut run = simulator(&integrator(), Settings::default());
    assert!(text(&[run.set_input_function("v", continuous(|t| t)).unwrap_err()]).contains("`v`"));
    for interval in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(run.set_input_function("u", sampled(interval, |t| t)).is_err(), "{interval}");
    }
    run.set_input_function("u", sampled(0.5, |t| 1.0 / t)).unwrap();
    let message = text(&run.advance(1.0).unwrap_err());
    assert!(message.contains("gave inf at 0 s"), "{message}");
    // It never started.
    run.set_input_function("u", sampled(0.5, |t| t)).unwrap();
    run.advance(1.0).unwrap();
    close(run.value("y").unwrap(), 0.25, 1e-12);
}

#[test]
fn a_snapshot_contains_the_functions() {
    let mut run = simulator(&integrator(), Settings::default());
    run.set_input_function("u", sampled(0.25, |time| time)).unwrap();
    run.advance(0.6).unwrap();
    let snapshot = run.snapshot();
    run.advance(1.0).unwrap();
    let first = run.value("y").unwrap();
    run.set_input("u", 100.0).unwrap();
    run.advance(1.5).unwrap();
    run.restore(&snapshot).unwrap();
    run.advance(1.0).unwrap();
    assert_eq!(run.value("y"), Some(first));
}

/// The flow through a capacitor at an input is the rate of change of the input.
#[test]
fn a_rate_is_needed_only_if_the_model_uses_it() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let (v, i) = (c.variable("v", "1")?, c.variable("i", "1/s")?);
        c.equation(&v, u)?;
        c.equation(i, v.der())
    });
    let input_derivatives = [("u".to_owned(), InputDerivative::Supplied)].into();
    let options = Options { input_derivatives, ..Options::default() };
    let model = Arc::new(compile(&model, &options).unwrap());
    let make = || Simulator::new(Arc::clone(&model), Settings::default()).unwrap();

    let mut run = make();
    run.set_input_function("u", continuous(|t| t * t)).unwrap();
    let message = text(&run.advance(1.0).unwrap_err());
    assert!(message.contains("rate of change of the input `u`"), "{message}");

    let mut run = make();
    let function = continuous(|t| t * t).with_rate(Arc::new(|t| Ok(2.0 * t)));
    run.set_input_function("u", function).unwrap();
    run.advance(3.0).unwrap();
    close(run.value("i").unwrap(), 6.0, 1e-12);

    // A sampled input with a rate is a line between its samples.
    let mut run = make();
    let function = sampled(1.0, |t| t * t).with_rate(Arc::new(|t| Ok(2.0 * t)));
    run.set_input_function("u", function).unwrap();
    run.advance(2.5).unwrap();
    close(run.value("v").unwrap(), 4.0 + 0.5 * 4.0, 1e-12);
    close(run.value("i").unwrap(), 4.0, 1e-12);
}

#[test]
fn a_function_in_the_equations_can_fail() {
    let mut library = Library::new();
    let square = library.add_host_function("square", &["1"], "1", &[None]).unwrap();
    let mut c = ComponentBuilder::new(&library, "Test");
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 0.0, Priority::High).unwrap();
    let change = Expr::call(square, vec![Expr::time() / second()]);
    c.equation(x.der() * second(), change).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let mut run = simulator(&model, Settings::default());
    let calls = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&calls);
    run.set_host_functions(Arc::new(move |_, values: &[f64], time| {
        seen.lock().unwrap().push((values[0], time));
        if values[0] > 2.0 {
            Err(HostError::new("too large", ()))
        } else {
            Ok(values[0] * values[0])
        }
    }));
    run.advance(1.5).unwrap();
    close(run.value("x").unwrap(), 1.125, 1e-5);
    assert!(calls.lock().unwrap().iter().all(|(value, time)| (value - time).abs() < 1e-6));
    let message = text(&run.advance(3.0).unwrap_err());
    assert!(
        message.contains("`square` failed at 2.") && message.contains("too large"),
        "{message}"
    );
    assert!(run.time() <= 2.0 && run.time() > 1.8, "{}", run.time());
}

/// `y` grows at the rate `u = t^2` from when `u` passes `limit`, so it depends on
/// the limit through the time of the event alone.
#[test]
fn sensitivities_know_how_a_function_moves_events() {
    let model = single(|c| {
        let u = c.input("u", "1", 0.0)?;
        let limit = c.parameter("limit", 0.25, "1")?;
        let y = c.variable("y", "1")?;
        c.initial(&y, 0.0, Priority::High)?;
        let on = u.clone().combine(rustscape_ir::BinaryOp::Greater, limit);
        c.equation(y.der() * second(), on.select(u, 0.0))
    });
    let options = Options { adjustable: vec!["limit".to_owned()], ..Options::default() };
    let model = Arc::new(compile(&model, &options).unwrap());
    let mut run = Simulator::new(model, tight(1e-9)).unwrap();
    run.set_input_function("u", continuous(|t| t * t)).unwrap();
    run.follow_sensitivities(&["limit"]).unwrap();
    run.advance(1.0).unwrap();
    close(run.value("y").unwrap(), (1.0 - 0.125) / 3.0, 1e-7);
    // The event is at sqrt(limit), so dy/dlimit = -limit / (2 sqrt(limit)).
    close(run.sensitivity("y", "limit").unwrap(), -0.25, 1e-5);
}

/// `y' = -y` from 1. A run of first order must stay one after it takes over the
/// state of a run of higher order: each step divides by `1 + h`.
#[test]
fn a_restored_state_does_not_bring_its_order() {
    let model = single(|c| {
        let y = c.variable("y", "1")?;
        c.initial(&y, 1.0, Priority::High)?;
        c.equation(y.der() * second(), -y)
    });
    let model = common::compiled(&model);
    let settings = |method| Settings { method, fixed_step: Some(0.125), ..Settings::default() };
    let make = |method| Simulator::new(Arc::clone(&model), settings(method)).unwrap();
    let mut first = make(rustscape_solve::Method::Bdf { max_order: 5 });
    first.advance(1.0).unwrap();
    let mut other = make(rustscape_solve::Method::BackwardEuler);
    other.restore(&first.snapshot()).unwrap();
    let before = other.value("y").unwrap();
    other.advance(1.25).unwrap();
    close(other.value("y").unwrap(), before / 1.125 / 1.125, 1e-9);
}

#[test]
fn too_many_samples_are_refused() {
    let mut run = simulator(&integrator(), Settings::default());
    let code = |errors: Vec<rustscape_ir::Diagnostic>| errors[0].code.clone();
    run.set_input_function("u", sampled(1e-300, |_| 1.0)).unwrap();
    let errors = run.advance(1.0).unwrap_err();
    assert!(text(&errors).contains("asking for `u` every 1e-300 s"), "{}", text(&errors));
    assert_eq!(code(errors).as_deref(), Some("invalid-setting"));
    run.set_input_function("u", sampled(0.5, |_| 1.0)).unwrap();
    run.record(&["y"], Sampling::Every(1e-300)).unwrap();
    assert_eq!(code(run.advance(1.0).unwrap_err()).as_deref(), Some("invalid-setting"));
    // The same for a function that is given in the middle of a run.
    run.record(&["y"], Sampling::Every(0.1)).unwrap();
    run.advance(0.5).unwrap();
    run.set_input_function("u", sampled(1e-18, |_| 1.0)).unwrap();
    assert_eq!(code(run.advance(1.0).unwrap_err()).as_deref(), Some("invalid-setting"));
    run.set_input_function("u", sampled(0.5, |_| 1.0)).unwrap();
    // A short interval is fine for a short time, and the run can go on.
    run.record(&["y"], Sampling::Every(1e-10)).unwrap();
    run.advance(0.5 + 1e-8).unwrap();
    assert_eq!(run.trace().times.len(), 101);
}

#[test]
fn recording_within_a_step_can_be_interrupted() {
    let mut run = simulator(&integrator(), Settings::default());
    run.record(&["y"], Sampling::Every(1e-6)).unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    // Far more often than there are steps.
    let check = move || match count.fetch_add(1, Ordering::Relaxed) {
        0..200 => Ok(()),
        _ => Err(HostError::new("enough", ())),
    };
    let errors = interruptible(check, || run.advance(1.0)).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("interrupted"));
    assert_eq!(asked.load(Ordering::Relaxed), 201);
    // Nothing of the step that was left remains, and the run can go on.
    assert!(run.trace().times.last().unwrap() <= &run.time());
    run.advance(1.0).unwrap();
    let times = &run.trace().times;
    assert_eq!(times.len(), 1_000_001);
    assert!(times.is_sorted_by(|a, b| a < b));
}

#[test]
fn samples_go_on_where_their_numbers_are_not_exact() {
    let mut run = simulator(&integrator(), Settings::default());
    run.advance(1e6).unwrap();
    // The number of the first sample is 1e17, to which 1 cannot be added.
    run.record(&["y"], Sampling::Every(1e-11)).unwrap();
    run.advance(1e6 + 1e-6).unwrap();
    let times = &run.trace().times;
    assert!((1000..=100_001).contains(&times.len()), "{} samples", times.len());
    assert!(times.is_sorted());
}

#[test]
fn an_end_beyond_all_steps_is_refused() {
    let settings = Settings { max_step: Some(0.1), ..Settings::default() };
    let mut run = simulator(&integrator(), settings);
    let errors = run.advance(1e300).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("invalid-setting"));
    assert!(errors[0].message.contains("steps would be needed"), "{}", text(&errors));
    assert_eq!(run.time(), 0.0);
}
