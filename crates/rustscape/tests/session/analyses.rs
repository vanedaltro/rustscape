//! Analyses that begin from a simulation. All expected values follow from
//! `x' = (u - x) / tau`.

use std::sync::Arc;

use rustscape::HostError;
use rustscape::analysis::{Design, FitOptions, Measurement, Stop, Trim, Unknown};
use rustscape::session::{
    InputFunction, SampleOutcome, SweepOptions, fit, interruptible, logarithmic,
};

use crate::{bits, close, fails, precise, relax};

#[test]
fn points_and_linear_models() {
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    run.set("u", 2.0, None).unwrap();
    let point = run.operating_point().unwrap();
    assert!(point.satisfied && !point.equations.is_empty());
    close(point.simulation.value("x", None).unwrap(), 2.0, 1e-9);
    close(point.rates.iter().find(|rate| rate.name == "x").unwrap().value, 0.0, 1e-9);
    // The pattern has not started.
    assert!(!run.is_started());

    let request = Trim::default().fix("x", 1.5).free("u");
    let point = run.trim(&request).unwrap();
    close(point.simulation.value("u", None).unwrap(), 1.5, 1e-9);

    let linear = point.simulation.linearise(&["u"], &["x"]).unwrap();
    let poles = linear.poles().unwrap();
    assert_eq!(poles.len(), 1);
    close(poles[0].0, -0.5, 1e-9);
    close(poles[0].1, 0.0, 1e-9);
    let space = linear.state_space().unwrap();
    assert_eq!((space.states.len(), space.outputs[0].name.as_str()), (1, "x"));
    // The scale of the state is free, but not the product of both ways.
    let through = space.c.get(0, 0).unwrap() * space.b.get(0, 0).unwrap();
    close(through, 0.5, 1e-9);
    assert_eq!(space.a.get(1, 0), None);
    // At the corner frequency 1 / (2 pi tau), half of the power is left.
    let corner = 1.0 / (4.0 * std::f64::consts::PI);
    let response = linear.frequency_response("x", "u", &[corner]).unwrap();
    close(response.real[0], 0.5, 1e-9);
    close(response.imaginary[0], -0.5, 1e-9);
    close(response.gain_db[0], -10.0 * 2.0_f64.log10(), 1e-9);
    close(response.phase[0], -45.0, 1e-7);
    assert_eq!(linear.zeros("x", "u").unwrap(), [] as [(f64, f64); 0]);
    fails(linear.zeros("u", "u"), "unknown-name", "`u`");
}

fn end(tau: f64, u: f64) -> f64 {
    u * (1.0 - (-1.0 / tau).exp())
}

#[test]
fn sweeps_do_not_depend_on_threads() {
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    // The present values are those of the samples, unless the design has them.
    run.set("u", 2.5, None).unwrap();
    let taus: Vec<f64> = (1..=9).map(f64::from).collect();
    let design = Design::grid(&[("tau", &taus)]);
    let sweep = |threads, keep| {
        let options = SweepOptions { threads, keep, ..SweepOptions::default() };
        run.sweep(&design, &["x", "tau"], &options).unwrap()
    };
    let (one, many) = (sweep(1, false), sweep(4, true));
    for ((sample, other), tau) in one.iter().zip(&many).zip(&taus) {
        let (own, other) = (sample.done().unwrap(), other.done().unwrap());
        assert_eq!(bits(&own.outputs), bits(&other.outputs));
        close(own.outputs[0], end(*tau, 2.5), 1e-7);
        assert!(own.results.is_none());
        let results = other.results.as_ref().unwrap();
        let last = *results.column("x").unwrap().last().unwrap();
        assert_eq!(last.to_bits(), own.outputs[0].to_bits());
    }
    fails(run.sweep(&design, &["y"], &SweepOptions::default()), "unknown-name", "`y`");
    let wrong = Design::grid(&[("taw", &[1.0])]);
    assert!(run.sweep(&wrong, &["x"], &SweepOptions::default()).is_err());
    let stopped = SweepOptions { stop: Stop::default(), ..SweepOptions::default() };
    stopped.stop.stop();
    let samples = run.sweep(&design, &["x"], &stopped).unwrap();
    assert!(samples.iter().all(|own| matches!(own.outcome, SampleOutcome::Cancelled)));
}

#[test]
fn a_failed_sample_keeps_its_own_error() {
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    run.set_input_function("u", InputFunction::new(|_| Ok::<_, HostError>(2.0))).unwrap();
    let design = Design::grid(&[("tau", &[1.0, 2.0, 3.0])]);
    let samples = run.sweep_with(&design, &SweepOptions::default(), |own| {
        let tau = own.value("tau", None)?;
        if tau > 1.5 && tau < 2.5 {
            let broken = |time| Err::<f64, _>(HostError::new("broken", time));
            own.set_input_function("u", InputFunction::new(broken))?;
        }
        own.run()?;
        own.value("x", None)
    });
    let samples = samples.unwrap();
    close(*samples[0].done().unwrap(), end(1.0, 2.0), 1e-7);
    close(*samples[2].done().unwrap(), end(3.0, 2.0), 1e-7);
    let SampleOutcome::Failed(error) = &samples[1].outcome else { panic!("{samples:?}") };
    assert_eq!(error.original::<f64>().map(|time| *time), Some(0.0));
}

#[test]
fn slopes_and_fits() {
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    run.set("u", 2.0, None).unwrap();
    let times = [0.5, 1.0];
    let found = run.sensitivities(&["x"], &["tau", "u"], &times).unwrap();
    for (row, time) in times.into_iter().enumerate() {
        let decay = (-time / 2.0_f64).exp();
        close(found.values.get(row, 0).unwrap(), 2.0 * (1.0 - decay), 1e-7);
        close(found.of("x", "u").unwrap()[row], 1.0 - decay, 1e-6);
        // d/dtau of 2 (1 - exp(-t / tau)) is -2 t / tau^2 exp(-t / tau).
        close(found.of("x", "tau").unwrap()[row], -2.0 * time / 4.0 * decay, 1e-6);
    }
    fails(found.of("x", "level"), "unknown-name", "`level`");

    let measured = |u: f64| {
        let points = (1..=8).map(|k| f64::from(k) * 0.25);
        let points = points.map(|t| (t, u * (1.0 - (-t / 3.0).exp()))).collect();
        vec![Measurement::new("x", points)]
    };
    let unknowns = [Unknown::new("tau").within(0.1, 100.0)];
    let options = FitOptions::default();
    let one = run.fit(&measured(2.0), &unknowns, &options).unwrap();
    assert!(one.converged);
    close(one.parameters[0].value, 3.0, 1e-5);
    assert_eq!((one.parameters[0].unit.as_str(), one.covariance.rows), ("s", 1));

    // Two runs with different inputs, one of them a function.
    let mut other = relax().simulate(&precise(1.0)).unwrap();
    let constant = InputFunction::new(|_| Ok::<_, HostError>(5.0)).continuous();
    other.set_input_function("u", constant).unwrap();
    let both = fit(&[(&run, measured(2.0)), (&other, measured(5.0))], &unknowns, &options);
    close(both.unwrap().parameters[0].value, 3.0, 1e-5);

    let broken = InputFunction::new(|_| Err::<f64, _>(HostError::new("broken", Arc::new(5_u8))));
    other.set_input_function("u", broken).unwrap();
    let error = other.fit(&measured(5.0), &unknowns, &options).unwrap_err();
    assert_eq!(**error.original::<Arc<u8>>().unwrap(), 5);
}

/// A value that an analysis chose takes the place of a function, also for
/// analyses that begin from its runs.
#[test]
fn chosen_inputs_replace_functions_in_nested_analyses() {
    let function = InputFunction::new(|_| Ok::<_, HostError>(7.0)).continuous();
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    run.set_input_function("u", function).unwrap();
    let rest = |run: &rustscape::session::Simulation| {
        run.operating_point().and_then(|point| point.simulation.value("x", None))
    };
    close(rest(&run).unwrap(), 7.0, 1e-9);

    let design = Design::grid(&[("u", &[1.0, 2.0])]);
    let samples = run.sweep_with(&design, &SweepOptions::default(), |run| rest(run)).unwrap();
    close(*samples[0].done().unwrap(), 1.0, 1e-9);
    close(*samples[1].done().unwrap(), 2.0, 1e-9);

    let point = run.trim(&Trim::default().fix("x", 1.5).free("u")).unwrap();
    close(rest(&point.simulation).unwrap(), 1.5, 1e-9);

    // Measurements that belong to an input of 3 V.
    let points = [0.5, 1.0_f64].map(|time| (time, 3.0 * (1.0 - (-time / 2.0).exp())));
    let measured = [Measurement::new("x", points.to_vec())];
    let found = run.fit(&measured, &[Unknown::new("u")], &FitOptions::default()).unwrap();
    close(found.parameters[0].value, 3.0, 1e-6);
}

#[test]
fn every_analysis_can_be_interrupted() {
    let run = relax().simulate(&precise(1.0)).unwrap();
    let points = vec![(0.5, 1.0), (1.0, 2.0)];
    let fit = |calls: u32| {
        let count = std::cell::Cell::new(0);
        let check = move || {
            count.set(count.get() + 1);
            if count.get() > calls { Err(HostError::new("enough", 7_u8)) } else { Ok(()) }
        };
        interruptible(check, || {
            let unknowns = [Unknown::new("tau")];
            run.fit(&[Measurement::new("x", points.clone())], &unknowns, &FitOptions::default())
        })
    };
    // Also in the middle of a search, which otherwise avoids parameters that fail.
    for calls in [0, 1, 30] {
        let error = fit(calls).unwrap_err();
        assert_eq!((error.code(), error.original().as_deref()), ("interrupted", Some(&7_u8)));
    }
    let refuse = || Err(HostError::new("enough", 7_u8));
    let error = interruptible(refuse, || run.operating_point().map(|_| ())).unwrap_err();
    assert_eq!(error.code(), "interrupted");
}

#[test]
fn lists_of_frequencies_have_a_limit() {
    let list = logarithmic(1.0, 100.0, 2).unwrap();
    let expected = [1.0, 10.0_f64.sqrt(), 10.0, 1000.0_f64.sqrt(), 100.0];
    assert_eq!(list.len(), expected.len());
    assert!(list.iter().zip(expected).all(|(own, wanted)| (own / wanted - 1.0).abs() < 1e-14));
    for (lowest, highest, per_decade, reason) in [
        (1.0, 1e300, u32::MAX, "too many"),
        (0.0, 1.0, 10, "no frequencies"),
        (1.0, f64::INFINITY, 10, "no frequencies"),
        (f64::NAN, 1.0, 10, "no frequencies"),
        (1.0, 10.0, 0, "no frequencies"),
    ] {
        let error = logarithmic(lowest, highest, per_decade).unwrap_err();
        assert_eq!(error.code(), "invalid-argument");
        assert!(error.message().contains(reason), "{error}");
    }
}
