//! Sensitivities along runs and parameter fitting.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use std::ops::ControlFlow;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{close, experiment, near, q, single, text, tight};
use rustscape_analysis::{
    Distribution, Draws, Experiment, FitOptions, FitProgress, FitSearch, Measurement, Trial,
    Unknown, fit, fit_with, sensitivities,
};
use rustscape_ir::{Expr, HostError, Model, Operator, Priority, UnaryOp};
use rustscape_solve::{InputFunction, Start};

/// A capacitor that is charged through a resistor.
fn charging() -> Model {
    single(|c| {
        let u = c.input("u", "V", q(5.0, "V"))?;
        let r = c.parameter("R", 2.0, "kOhm")?;
        let capacitance = c.parameter("C", 100.0, "uF")?;
        let v = c.variable("v", "V")?;
        c.initial(&v, q(0.0, "V"), Priority::High)?;
        c.equation(capacitance * v.der(), (u - &v) / r)
    })
}

#[test]
fn a_capacitor_voltage_depends_on_the_resistance_as_it_should() {
    let base = experiment(&charging(), &["R", "C"]);
    let times = [0.0, 0.05, 0.05, 0.2, 0.6];
    let found = sensitivities(&base, &["v", "der(v)"], &["R", "u"], &times).unwrap();
    let time_constant = 0.2;
    for (k, time) in times.iter().enumerate() {
        let decay = (-time / time_constant).exp();
        close(found.values[k][0], 5.0 * (1.0 - decay), 1e-5);
        let of_resistance = -5.0 * decay * time / time_constant / 2000.0;
        close(found.of("v", "R")[k], of_resistance, 1e-4 * of_resistance.abs() + 1e-15);
        close(found.of("v", "u")[k], 1.0 - decay, 1e-4 * (1.0 - decay) + 1e-15);
    }
    assert_eq!((found.of("v", "C"), found.warnings.len()), (Vec::new(), 0));
    assert_eq!(found.parameters[1].unit.to_string(), "V");
    near(found.of("der(v)", "u")[0], 5.0, 1e-6);

    let message = text(&sensitivities(&base, &["w"], &["L"], &[1.0, 0.5]).unwrap_err());
    for part in ["`w`", "`L`", "0.5 s is not in order"] {
        assert!(message.contains(part), "{message}");
    }
}

#[test]
fn a_start_at_rest_depends_on_parameters() {
    let base = experiment(&charging(), &["R"]).from_start(Start::Steady);
    let found = sensitivities(&base, &["v"], &["R", "u"], &[0.0, 0.3]).unwrap();
    for k in 0..2 {
        close(found.of("v", "R")[k], 0.0, 1e-9);
        near(found.of("v", "u")[k], 1.0, 1e-6);
    }
}

#[test]
fn a_model_with_a_delay_is_differenced() {
    // x' = -k x(t - 1) with x = 1 before: x = 1 - k t in the first second.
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
    let found = sensitivities(&experiment(&model, &["k"]), &["x"], &["k"], &[0.5, 2.0]).unwrap();
    // x = 1 - k t + k^2 (t - 1)^2 / 2 until t = 2.
    near(found.of("x", "k")[0], -0.5, 1e-6);
    near(found.of("x", "k")[1], -2.0 + 0.5, 1e-5);
    assert!(text(&found.warnings).contains("pairs of slightly different runs"));
}

/// An input that is a function keeps being one while it is moved.
#[test]
fn an_input_function_is_moved_as_a_whole() {
    let model = |delayed: bool| {
        single(|c| {
            let u = c.input("u", "1", 0.0)?;
            let x = c.variable("x", "1")?;
            c.initial(&x, 0.0, Priority::High)?;
            c.equation(x.der() * q(1.0, "s"), u)?;
            let y = c.variable("y", "1")?;
            if !delayed {
                return c.equation(y, x);
            }
            let (delay, history) = (q(1.0, "s"), Some(Expr::from(0.0)));
            let delay = Operator::Delay { input: x, delay, maximum: None, history };
            let late = c.operator("late", &delay)?;
            c.equation(y, late)
        })
    };
    let function = InputFunction::continuous(Arc::new(|time| Ok(2.0 * time)));
    for (delayed, value, slope) in [(false, 9.0, 3.0), (true, 4.0, 2.0)] {
        let experiment = experiment(&model(delayed), &[]).with_input("u", function.clone());
        let found = sensitivities(&experiment, &["y"], &["u"], &[3.0]).unwrap();
        near(found.values[0][0], value, 1e-5);
        near(found.of("y", "u")[0], slope, 1e-5);
    }
}

/// Other parameters cannot repair the program that supplies an input.
#[test]
fn a_fit_ends_when_a_function_fails() {
    let calls = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&calls);
    let function = InputFunction::sampled(
        0.1,
        Arc::new(move |_| match count.fetch_add(1, Ordering::Relaxed) {
            // The first evaluation needs six samples.
            0..9 => Ok(5.0),
            _ => Err(HostError::new("the file has ended", 7_i32)),
        }),
    );
    let experiment = experiment(&charging(), &["R"]).with_input("u", function);
    let points = vec![(0.2, 2.0), (0.5, 3.0)];
    let trial = Trial { experiment, measurements: vec![Measurement::new("v", points)] };
    let errors = fit(&[trial], &[Unknown::new("R")], &FitOptions::default()).unwrap_err();
    let cause = errors[0].cause.as_ref().unwrap();
    assert_eq!(cause.error.value::<i32>(), Some(&7));
}

/// What a run gives, with normal errors.
fn measured(
    experiment: &Experiment,
    output: &str,
    times: &[f64],
    deviation: f64,
    seed: u64,
) -> Measurement {
    let exact = experiment.clone().with_settings(tight(1e-10));
    let found = sensitivities(&exact, &[output], &[], times).unwrap();
    let mut draws = Draws::new(seed, 0);
    let noise = Distribution::normal(0.0, 1.0);
    let point = |(time, row): (&f64, &Vec<f64>)| (*time, row[0] + deviation * draws.value(&noise));
    let points = times.iter().zip(&found.values).map(point).collect();
    Measurement::new(output, points).with_deviation(deviation)
}

fn regular(count: u32, step: f64) -> Vec<f64> {
    (0..count).map(|k| step * f64::from(k)).collect()
}

#[test]
fn known_parameters_are_found_from_noisy_data() {
    // The inertia and the friction of a motor, with its resistance.
    let model = single(|c| {
        let u = c.input("u", "V", q(6.0, "V"))?;
        let r = c.parameter("R", 1.2, "Ohm")?;
        let inertia = c.parameter("J", 2e-4, "kg*m^2")?;
        let friction = c.parameter("B", 1e-4, "N*m*s")?;
        let (i, w) = (c.variable("i", "A")?, c.variable("w", "rad/s")?);
        c.initial(&i, q(0.0, "A"), Priority::High)?;
        c.initial(&w, q(0.0, "rad/s"), Priority::High)?;
        let (k, rad) = (q(0.05, "N*m/A"), q(1.0, "rad"));
        c.equation(u, r * &i + q(3.0, "mH") * i.der() + &k * &w / &rad)?;
        c.equation(inertia * w.der() / &rad, k * i - friction * w / rad)
    });
    let truth = experiment(&model, &["R", "J", "B"]);
    let times = regular(120, 0.002);
    let measurements =
        vec![measured(&truth, "w", &times, 0.5, 11), measured(&truth, "i", &times, 0.02, 12)];
    let trial = Trial { experiment: truth.clone(), measurements };
    let unknowns = [
        Unknown::new("R").from(3.0).within(0.1, 100.0),
        Unknown::new("J").from(1e-3).within(1e-6, 1.0),
        Unknown::new("B").from(1e-3).within(0.0, 1.0),
    ];
    let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
    assert!(found.converged && found.warnings.is_empty(), "{found}{}", text(&found.warnings));
    for (estimate, wanted) in found.parameters.iter().zip([1.2, 2e-4, 1e-4]) {
        let (low, high) = estimate.interval.unwrap();
        assert!(low < wanted && wanted < high, "{found}");
        near(estimate.value, wanted, 0.1);
        assert!(estimate.deviation.unwrap() < 0.05 * wanted, "{found}");
    }
    // Deviations were right, so the sum of squares is about the number of
    // values.
    assert!((180.0..300.0).contains(&found.sum_of_squares), "{found}");
    assert_eq!(found.residuals.len(), 240);
    let own = &found.residuals[130];
    assert_eq!((own.trial, own.measurement, own.time), (0, 1, times[10]));
    near(found.covariance[(0, 0)].sqrt(), found.parameters[0].deviation.unwrap(), 1e-12);
    assert_eq!(found.covariance[(0, 1)], found.covariance[(1, 0)]);
}

#[test]
fn confidence_intervals_contain_the_truth_as_often_as_they_say() {
    let truth = experiment(&charging(), &["R"]);
    let times = regular(30, 0.02);
    let mut hits = 0;
    for seed in 0..60 {
        let data = measured(&truth, "v", &times, 0.05, seed);
        let trial = Trial { experiment: truth.clone(), measurements: vec![data] };
        let options = FitOptions { confidence: 0.8, ..FitOptions::default() };
        let found = fit(&[trial], &[Unknown::new("R").from(1500.0)], &options).unwrap();
        let (low, high) = found.parameters[0].interval.unwrap();
        hits += i32::from(low < 2000.0 && 2000.0 < high);
    }
    // 48 are expected, with a deviation of 3.
    assert!((39..=57).contains(&hits), "{hits}");
}

#[test]
fn exact_data_gives_exact_parameters() {
    let truth = experiment(&charging(), &["R"]);
    let mut data = measured(&truth, "v", &regular(20, 0.03), 1.0, 1);
    let exact =
        sensitivities(&truth.clone().with_settings(tight(1e-10)), &["v"], &[], &regular(20, 0.03));
    for (point, row) in data.points.iter_mut().zip(exact.unwrap().values) {
        point.1 = row[0];
    }
    data.deviation = None;
    let base = truth.with_settings(tight(1e-8));
    let trial = Trial { experiment: base, measurements: vec![data] };
    let found = fit(&[trial], &[Unknown::new("R").from(1e5)], &FitOptions::default()).unwrap();
    assert!(found.converged, "{found}");
    near(found.value("R").unwrap(), 2000.0, 1e-6);
}

#[test]
fn parameters_that_cannot_be_told_apart_are_named() {
    // Only the product of resistance and capacitance matters.
    let truth = experiment(&charging(), &["R", "C"]);
    let data = measured(&truth, "v", &regular(40, 0.02), 0.02, 5);
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let unknowns = [Unknown::new("R").from(1500.0), Unknown::new("C"), Unknown::new("u")];
    let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
    let message = text(&found.warnings);
    assert!(message.contains("only a combination of `R`, `C`"), "{message}");
    assert_eq!((found.parameters[0].interval, found.parameters[1].deviation), (None, None));
    let (low, high) = found.parameters[2].interval.unwrap();
    assert!(low < 5.0 && 5.0 < high && high - low < 0.2, "{found}");
    near(found.value("R").unwrap() * found.value("C").unwrap(), 0.2, 0.05);
    assert!(found.to_string().contains("not determined"));

    // One parameter does not matter at all.
    let model = single(|c| {
        let p = c.parameter("p", 1.0, "1")?;
        let idle = c.parameter("idle", 1.0, "1")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(x, p)?;
        c.equation(y, idle)
    });
    let base = experiment(&model, &["p", "idle"]);
    let data = Measurement::new("x", vec![(0.0, 2.0), (0.1, 2.0), (0.2, 2.0)]);
    let trial = Trial { experiment: base, measurements: vec![data] };
    let unknowns = [Unknown::new("p"), Unknown::new("idle")];
    let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
    near(found.value("p").unwrap(), 2.0, 1e-6);
    assert!(text(&found.warnings).contains("`idle` has no influence"));
}

#[test]
fn bounds_are_kept_and_reported() {
    let truth = experiment(&charging(), &["R"]);
    let data = measured(&truth, "v", &regular(20, 0.03), 0.01, 3);
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let unknowns = [Unknown::new("R").within(2500.0, 9000.0), Unknown::new("u").from(4.0)];
    let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
    assert_eq!(found.value("R"), Some(2500.0));
    assert!(found.parameters[0].is_at_bound && found.parameters[0].interval.is_none());
    assert!(found.parameters[1].interval.is_some() && found.converged);
    assert!(text(&found.warnings).contains("`R` ended at its bound 2500"));
}

#[test]
fn several_trials_and_failing_guesses_are_handled() {
    // y = u ln(p), which only exists for positive p.
    let model = single(|c| {
        let p = c.parameter("p", 3.0, "1")?;
        let u = c.input("u", "1", 1.0)?;
        let y = c.variable("y", "1")?;
        c.equation(y, p.apply(UnaryOp::Ln) * u)
    });
    let base = experiment(&model, &["p"]);
    let trial = |u: f64| Trial {
        experiment: base.clone().with("u", u),
        measurements: vec![Measurement::new("y", vec![(0.0, u * 0.5_f64.ln())])],
    };
    let found =
        fit(&[trial(1.0), trial(2.0)], &[Unknown::new("p").from(4.0)], &FitOptions::default());
    let found = found.unwrap();
    // A full step from 4 would lead to a negative value, where the logarithm
    // does not exist.
    near(found.value("p").unwrap(), 0.5, 1e-6);
    assert_eq!(found.residuals[1].trial, 1);
}

#[test]
fn mistakes_are_explained() {
    let base = experiment(&charging(), &["R"]);
    let trial = |points: Vec<(f64, f64)>| Trial {
        experiment: base.clone(),
        measurements: vec![Measurement::new("v", points)],
    };
    let failed = |trials: &[Trial], unknowns: &[Unknown]| {
        text(&fit(trials, unknowns, &FitOptions::default()).unwrap_err())
    };
    assert!(failed(&[], &[]).contains("nothing to fit to"));
    let own = [trial(vec![(-1.0, 0.0)])];
    assert!(failed(&own, &[Unknown::new("R")]).contains("impossible time"));
    let own = [trial(vec![(1.0, 0.0)])];
    let message = failed(&own, &[Unknown::new("R"), Unknown::new("u").within(1.0, 1.0)]);
    assert!(message.contains("1 measured values cannot determine 2"), "{message}");
    assert!(message.contains("bounds of `u` leave no choice"), "{message}");
    assert!(failed(&own, &[Unknown::new("C")]).contains("list it in the compiler options"));
    let options = FitOptions { confidence: 1.0, ..FitOptions::default() };
    assert!(fit(&own, &[Unknown::new("R")], &options).is_err());
    // Without a value left over nothing is known about the errors.
    let own = [trial(vec![(0.2, 3.0)])];
    let found = fit(&own, &[Unknown::new("R")], &FitOptions::default()).unwrap();
    assert!(text(&found.warnings).contains("too few measured values"));
    close(found.residuals[0].computed, 3.0, 1e-5);
}

#[test]
fn a_search_that_ends_early_says_so() {
    // The logarithm needs a positive p, but the data ask for a negative one.
    let model = single(|c| {
        let p = c.parameter("p", 1.0, "1")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(x, 1e-3 * p.clone().apply(UnaryOp::Ln))?;
        c.equation(y, p)
    });
    let trial = Trial {
        experiment: experiment(&model, &["p"]),
        measurements: vec![
            Measurement::new("y", vec![(0.0, -1.0)]),
            Measurement::new("x", vec![(0.0, 0.0)]).with_deviation(1e3),
        ],
    };
    let found = fit(&[trial], &[Unknown::new("p")], &FitOptions::default()).unwrap();
    assert!(!found.converged && found.value("p").unwrap() > 0.0, "{found}");
    assert!(text(&found.warnings).contains("was stopped after"), "{}", text(&found.warnings));

    let truth = experiment(&charging(), &["R"]);
    let data = measured(&truth, "v", &regular(20, 0.03), 0.01, 3);
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let options = FitOptions { evaluations: 2, ..FitOptions::default() };
    let found = fit(&[trial], &[Unknown::new("R").from(500.0)], &options).unwrap();
    assert!(!found.converged && found.evaluations == 2);
}

#[test]
fn progress_changes_nothing_and_can_end_a_fit() {
    let truth = experiment(&charging(), &["R"]);
    let data = measured(&truth, "v", &regular(20, 0.03), 0.01, 3);
    let trials = [Trial { experiment: truth, measurements: vec![data] }];
    let (unknowns, options) = ([Unknown::new("R").from(500.0)], FitOptions::default());
    let alone = fit(&trials, &unknowns, &options).unwrap();
    let mut seen: Vec<FitProgress> = Vec::new();
    let found = fit_with(&trials, &unknowns, &options, &mut |own| {
        seen.push(own.clone());
        ControlFlow::Continue(())
    })
    .unwrap();
    assert_eq!(found, alone);
    // One report for each computation, and never a worse one.
    let counts: Vec<usize> = seen.iter().map(|own| own.evaluations).collect();
    assert_eq!(counts, (1..=alone.evaluations).collect::<Vec<_>>());
    assert!(seen.windows(2).all(|own| own[1].sum_of_squares <= own[0].sum_of_squares));
    let (first, last) = (&seen[0], seen.last().unwrap());
    assert_eq!((first.values[0], last.values[0]), (500.0, alone.parameters[0].value));
    assert_eq!(last.sum_of_squares, alone.sum_of_squares);

    // The same in steps, for somebody who has other work between them.
    let mut search = FitSearch::new(trials.to_vec(), &unknowns, &options).unwrap();
    let mut steps = Vec::new();
    while search.advance().unwrap() {
        steps.push(search.progress());
    }
    assert!(steps == seen && !search.advance().unwrap());
    assert_eq!(search.finish().unwrap(), alone);

    for count in 1..3 {
        let mut stop = |own: &FitProgress| match own.evaluations {
            own if own < count => ControlFlow::Continue(()),
            _ => ControlFlow::Break(()),
        };
        let early = fit_with(&trials, &unknowns, &options, &mut stop).unwrap();
        assert!(!early.converged && early.evaluations == count);
        assert_eq!(early.parameters[0].value, seen[count - 1].values[0]);
        assert!(text(&early.warnings).contains("was stopped after"));
    }
}

/// `y = a + b t`.
fn line(a: f64, scale: f64) -> Model {
    single(|c| {
        let (a, b) = (c.parameter("a", a, "1")?, c.parameter("b", 1.0, "1")?);
        let y = c.variable("y", "1")?;
        c.equation(y, scale * a + b * Expr::time() / q(1.0, "s"))
    })
}

fn fit_line(
    model: &Model,
    points: Vec<(f64, f64)>,
    unknowns: &[Unknown],
) -> rustscape_analysis::Fit {
    let trial = Trial {
        experiment: experiment(model, &["a", "b"]),
        measurements: vec![Measurement::new("y", points)],
    };
    fit(&[trial], unknowns, &FitOptions::default()).unwrap()
}

#[test]
fn a_bound_does_not_hide_the_best_values_of_the_others() {
    // Both parameters do nearly the same, and one of them cannot go where the
    // data want it.
    let points: Vec<(f64, f64)> =
        regular(20, 0.05).into_iter().map(|t| (5.0 + t, 15.0 + t)).collect();
    let (sum, square) = points
        .iter()
        .fold((0.0, 0.0), |(sum, square), (t, y)| (sum + t * (y - 4.0), square + t * t));
    for (a, b) in [(1.0, 1.0), (3.9, 2.0), (3.9, -20.0), (4.0, 3.0)] {
        let unknowns = [Unknown::new("a").from(a).within(-100.0, 4.0), Unknown::new("b").from(b)];
        let found = fit_line(&line(1.0, 1.0), points.clone(), &unknowns);
        assert!(found.converged && found.parameters[0].is_at_bound, "{found}");
        assert_eq!(found.value("a"), Some(4.0));
        near(found.value("b").unwrap(), sum / square, 1e-6);
    }
}

#[test]
fn bad_first_guesses_do_not_end_the_search_early() {
    let wave = |t: f64| 1e-3 * (77.0 * t).sin();
    let points: Vec<(f64, f64)> =
        regular(10, 0.1).into_iter().map(|t| (t, 1.0 + t + wave(t))).collect();
    let mut last = None;
    for guess in [1e-7, 1.0, 1e12] {
        let unknowns = [Unknown::new("a").from(guess), Unknown::new("b")];
        let found = fit_line(&line(1.0, 1.0), points.clone(), &unknowns);
        assert!(found.converged && found.warnings.is_empty(), "{found}{}", text(&found.warnings));
        near(found.value("a").unwrap(), 1.0, 1e-3);
        let own = found.parameters[0].deviation.unwrap();
        near(own, last.unwrap_or(own), 1e-3);
        last = Some(own);
    }
    // From nothing to a value that is tiny in its unit.
    let points = regular(10, 0.1).into_iter().map(|t| (t, 1e-3 + t)).collect();
    let found = fit_line(&line(0.0, 1e9), points, &[Unknown::new("a")]);
    near(found.value("a").unwrap(), 1e-12, 1e-4);

    let truth = experiment(&charging(), &["R"]);
    let data = measured(&truth, "v", &regular(20, 0.03), 1e-3, 3);
    let trial = Trial { experiment: truth, measurements: vec![data] };
    for guess in [1e2, 1e6, 1e12] {
        let own = [Unknown::new("R").from(guess)];
        let found = fit(std::slice::from_ref(&trial), &own, &FitOptions::default()).unwrap();
        assert!(found.converged, "{found}");
        near(found.value("R").unwrap(), 2000.0, 1e-3);
    }
}

#[test]
fn warnings_about_the_runs_are_passed_on() {
    let model = single(|c| {
        let k = c.parameter("k", 1.0, "1")?;
        let y = c.variable("y", "1")?;
        c.equation(&y, k * Expr::time() / q(1.0, "s"))?;
        let rate = || q(2.0, "1/s");
        let slew = Operator::Slew { input: y, rise: rate(), fall: rate() };
        c.operator("z", &slew).map(|_| ())
    });
    let points = regular(5, 0.2).into_iter().map(|t| (t, 1.5 * t)).collect();
    let trial = Trial {
        experiment: experiment(&model, &["k"]),
        measurements: vec![Measurement::new("z", points)],
    };
    let found = fit(&[trial], &[Unknown::new("k")], &FitOptions::default()).unwrap();
    near(found.value("k").unwrap(), 1.5, 1e-4);
    assert!(text(&found.warnings).contains("pairs of slightly different runs"));
}

/// Two capacitors, each charged through a resistor of its own.
#[test]
fn pairs_that_hide_each_other_are_named_as_pairs() {
    let model = single(|c| {
        for k in 1..=2 {
            let r = c.parameter(&format!("R{k}"), 2.0, "kOhm")?;
            let capacitance = c.parameter(&format!("C{k}"), 100.0 * f64::from(k), "uF")?;
            let v = c.variable(&format!("v{k}"), "V")?;
            c.initial(&v, q(0.0, "V"), Priority::High)?;
            c.equation(capacitance * v.der(), (q(5.0, "V") - &v) / r)?;
        }
        Ok(())
    });
    let names = ["R1", "R2", "C1", "C2"];
    let truth = experiment(&model, &names);
    let times = regular(40, 0.02);
    for seed in 0..10 {
        let measurements = vec![
            measured(&truth, "v1", &times, 0.02, seed),
            measured(&truth, "v2", &times, 0.02, seed + 100),
        ];
        let trial = Trial { experiment: truth.clone(), measurements };
        let unknowns = names.map(Unknown::new);
        let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
        assert_eq!(found.undetermined, [["R1", "C1"], ["R2", "C2"]], "{found}");
        assert!(found.parameters.iter().all(|own| own.interval.is_none()), "{found}");
        assert_eq!(found.patterns, []);
        let codes: Vec<_> = found.warnings.iter().map(|own| own.code.as_deref()).collect();
        assert_eq!(codes, [Some("not-determined"); 2]);
    }
}

/// The first one of a pair ends at its bound, which says nothing about the other one.
#[test]
fn a_bound_does_not_determine_what_hides_behind_it() {
    let truth = experiment(&charging(), &["R", "C"]);
    for seed in 0..10 {
        let data = measured(&truth, "v", &regular(40, 0.02), 0.01, seed);
        let trial = Trial { experiment: truth.clone(), measurements: vec![data] };
        let unknowns =
            [Unknown::new("R").from(800.0).within(100.0, 1000.0), Unknown::new("C").from(1e-6)];
        let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
        assert_eq!(found.undetermined, [["R", "C"]], "{seed}: {found}");
        assert!(found.parameters.iter().all(|own| own.interval.is_none()), "{seed}: {found}");
        let codes: Vec<_> = found.warnings.iter().map(|own| own.code.as_deref()).collect();
        assert_eq!(codes, [Some("not-determined")], "{seed}: {found}");
    }
}

/// Not many values are needed to see that a model is too low in the middle.
#[test]
fn a_pattern_is_found_in_few_values() {
    let truth = experiment(&charging(), &["R"]);
    let mut data = measured(&truth, "v", &regular(26, 0.04), 0.001, 5);
    for (time, value) in &mut data.points {
        *value += 0.3 * (*time - 0.3) * (0.8 - *time);
    }
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let found = fit(&[trial], &[Unknown::new("R")], &FitOptions::default()).unwrap();
    assert_eq!(found.patterns.len(), 1, "{:?}", found.residuals);
}

/// Something swings that is not in the model.
#[test]
fn a_model_that_cannot_follow_is_found() {
    let truth = experiment(&charging(), &["R"]);
    let times = regular(50, 0.02);
    let mut data = measured(&truth, "v", &times, 0.01, 5);
    for (time, value) in &mut data.points {
        *value -= 0.3 * (*time * 5.0).sin();
    }
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let found = fit(&[trial], &[Unknown::new("R")], &FitOptions::default()).unwrap();
    let [own] = found.patterns.as_slice() else { panic!("{found}") };
    assert!((own.trial, own.measurement) == (0, 0) && own.correlation > 0.8, "{own:?}");
    assert!(own.error > 0.05 && own.error < 0.3, "{own:?}");
    assert!(text(&found.warnings).contains("what is left of `v` is not random"));
}

/// Of a thousand good fits, with errors of several kinds, none gets a warning.
#[test]
fn good_fits_get_no_warning() {
    let truth = experiment(&charging(), &["R", "C"]);
    let exact = truth.clone().with_settings(tight(1e-10));
    let kinds = [
        Distribution::normal(0.0, 1.0),
        Distribution::uniform(-1.0, 1.0),
        Distribution::normal(0.0, 1.0),
    ];
    let mut contained = 0;
    for seed in 0..1000 {
        let count = [8, 25, 60, 150][usize::try_from(seed % 4).unwrap()];
        let times = regular(count, 1.0 / f64::from(count));
        let found = sensitivities(&exact, &["v"], &[], &times).unwrap();
        let mut draws = Draws::new(seed, 7);
        let kind = usize::try_from(seed / 4 % 3).unwrap();
        let mut error = || {
            let own = 0.05 * draws.value(&kinds[kind]);
            // Some errors are much larger than others.
            if kind == 2 { own * own.abs() * 100.0 } else { own }
        };
        let points = times.iter().zip(&found.values).map(|(t, row)| (*t, row[0] + error()));
        let trial = Trial {
            experiment: truth.clone(),
            measurements: vec![Measurement::new("v", points.collect())],
        };
        let unknowns = [Unknown::new("R").from(1500.0), Unknown::new("u")];
        let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
        assert!(found.converged && found.undetermined.is_empty(), "{seed}: {found}");
        assert_eq!(found.patterns, [], "{seed}");
        // Eight values with large errors can leave a wide interval, which is true.
        let notes = found.warnings.iter().all(|own| own.code.as_deref() == Some("uncertain"));
        assert!(notes && (count == 8 || found.warnings.is_empty()), "{seed}: {found}");
        let (low, high) = found.parameters[0].interval.unwrap();
        contained += i32::from(low < 2000.0 && 2000.0 < high);
    }
    // 950 are expected, with a deviation of 7.
    assert!((915..=980).contains(&contained), "{contained}");
}

/// What the fit finds is right, but says little.
#[test]
fn badly_determined_parameters_get_a_note() {
    // The current through a resistor that hardly matters beside another one.
    let model = single(|c| {
        let (a, b) = (c.parameter("a", 1.0, "1")?, c.parameter("b", 1.0, "1")?);
        let y = c.variable("y", "1")?;
        let slow = 1.0 + 0.01 * Expr::time() / q(1.0, "s");
        c.equation(y, a + b * slow)
    });
    let truth = experiment(&model, &["a", "b"]);
    let data = measured(&truth, "y", &regular(30, 0.03), 0.01, 3);
    let trial = Trial { experiment: truth, measurements: vec![data] };
    let unknowns = [Unknown::new("a"), Unknown::new("b")];
    let found = fit(&[trial], &unknowns, &FitOptions::default()).unwrap();
    let notes = text(&found.warnings);
    assert!(notes.contains("`a` and `b` can hardly be told apart"), "{found}{notes}");
    assert!(found.undetermined.is_empty() && found.parameters[0].interval.is_some());
    assert!(found.warnings.iter().all(|own| own.code.as_deref() == Some("uncertain")));
}
