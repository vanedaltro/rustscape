//! The best design of models in files, with functions of the program and with
//! models that are built for a choice.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustscape::HostError;
use rustscape::session::{
    CompileOptions, Coverage, DesignCase, DesignParameter, DesignProblem, DesignStudy, Goal,
    InputFunction, Limit, Measure, MeasureKind, OptimiseOptions, Options, Part, Project,
    RunFunction, SearchStep, interruptible,
};

use crate::{close, fails, precise, relax};

/// The level of `x' = (u - x) / tau` at 1 s from an input of 4 V.
fn level(tau: f64) -> f64 {
    4.0 * (1.0 - (-1.0 / tau).exp())
}

fn tau(lower: f64, upper: f64) -> Vec<DesignParameter> {
    vec![DesignParameter::between("tau", lower, upper)]
}

#[test]
fn a_simulation_is_the_pattern_of_a_search() {
    let mut run = relax().simulate(&precise(1.0)).unwrap();
    run.set("u", 2.0, None).unwrap();
    // The slowest one that still reaches 1.2 V of 2 V.
    let problem = DesignProblem::new(tau(0.1, 5.0), Goal::small(Measure::end("x")))
        .subject_to(Limit::at_least(Measure::end("x"), 1.2));
    let found = run.optimise(&problem, &OptimiseOptions::default()).unwrap();
    close(found.best().value("tau").unwrap(), -1.0 / 0.4_f64.ln(), 1e-4);
    assert_eq!(found.best().parameters[0].unit, "s");
    assert!(!run.is_started());

    // An input that follows a function gives way to a value of the search.
    run.set_input_function("u", InputFunction::new(|_| Ok::<_, HostError>(3.0))).unwrap();
    let from = Limit::between(Measure::end("x"), 1.0, 1.0);
    let problem = DesignProblem::new(tau(0.1, 5.0), Goal::small(Measure::end("tau")))
        .subject_to(from.clone());
    let found = run.optimise(&problem, &OptimiseOptions::default()).unwrap();
    close(found.best().value("tau").unwrap(), -1.0 / (2.0_f64 / 3.0).ln(), 1e-4);
    let input = vec![DesignParameter::between("u", 0.0, 9.0)];
    let problem = DesignProblem::new(input, Goal::small(Measure::end("u"))).subject_to(from);
    let found = run.optimise(&problem, &OptimiseOptions::default()).unwrap();
    close(found.best().value("u").unwrap(), 4.0 / level(2.0), 1e-4);

    let wrong = DesignProblem::new(tau(0.1, 5.0), Goal::small(Measure::end("y")));
    let error = run.optimise(&wrong, &OptimiseOptions::default()).unwrap_err();
    assert!(error.message().contains("`y`"), "{error}");
}

#[test]
fn a_function_judges_finished_runs() {
    let run = relax().simulate(&Options { interval: Some(0.1), ..precise(1.0) }).unwrap();
    // The area between the recorded points and a wanted curve.
    let miss: RunFunction = Arc::new(|run| {
        let results = run.results();
        let (times, x) = (results.times()?, results.column("x")?);
        let wanted = |time: f64| 4.0 * (1.0 - (-time / 1.7).exp());
        Ok(times.iter().zip(x.iter()).map(|(time, x)| (x - wanted(*time)).abs()).sum())
    });
    let functions = [("miss".to_owned(), miss)];
    let problem = DesignProblem::new(tau(0.5, 5.0), Goal::small(Measure::function("miss")));
    let solve = |threads: usize| {
        let options = OptimiseOptions { threads, ..OptimiseOptions::default() };
        run.optimise_with(&problem, &options, &functions).unwrap()
    };
    let found = solve(4);
    close(found.best().value("tau").unwrap(), 1.7, 1e-4);
    assert_eq!(format!("{found:?}"), format!("{:?}", solve(1)));

    fails(run.optimise(&problem, &OptimiseOptions::default()), "unknown-name", "`miss`");
}

/// A chain of equal filters. Their number decides the shape of the model.
const CHAIN: &str = "component chain
  parameters (Size = true)
    n = 2;
  end
  parameters
    tau = {1, 's'};
    price = 1;
    limit = {5, 'V'};
  end
  variables
    x = {value = {zeros(n, 1), 'V'}, priority = priority.high};
    last = {0, 'V'};
    cost = 0;
  end
  equations
    assert(price > 0);
    tau*der(x) == [{4, 'V'}; x(1:n-1)] - x;
    last == x(n);
    cost == n*price;
  end
end
";

fn chain(parameters: Vec<DesignParameter>) -> DesignStudy {
    DesignStudy {
        problem: DesignProblem::new(parameters, Goal::large(Measure::end("last")))
            .subject_to(Limit::at_least(Measure::end("cost"), 3.0)),
        run: precise(1.0),
        ..DesignStudy::default()
    }
}

#[test]
fn models_are_built_for_what_decides_their_shape() {
    let project = Project::from_text("chain.scape", CHAIN);
    let mut study =
        chain(vec![DesignParameter::whole("n", 2, 5), DesignParameter::between("tau", 0.5, 2.0)]);
    let found = project.optimise(&study).unwrap();
    let best = found.best();
    assert_eq!((best.value("n"), best.kept), (Some(3.0), true), "{found}");
    close(best.value("tau").unwrap(), 0.5, 1e-6);
    // Three filters with 0.5 s after 1 s.
    let decay = (-2.0_f64).exp();
    close(best.goals[0].value.unwrap(), 4.0 * (1.0 - decay * (1.0 + 2.0 + 2.0)), 1e-6);
    assert_eq!(found.coverage, Coverage::Each(4));

    // Two cheap ones with a better price, for which one part gives no model.
    let parts = vec![
        Part::new("none", &[]).with("price", "-1"),
        Part::new("cheap", &[]).with("price", "1"),
        Part::new("dear", &[]).with("price", "2"),
    ];
    study.problem.parameters =
        vec![DesignParameter::whole("n", 2, 5), DesignParameter::parts("kind", parts)];
    let solve = |threads: usize| {
        let mut study = study.clone();
        study.search.threads = threads;
        project.optimise(&study).unwrap()
    };
    let found = solve(1);
    let best = found.best();
    assert_eq!(best.value("n"), Some(2.0), "{found}");
    assert_eq!(best.parameters[1].part.as_deref(), Some("dear"), "{found}");
    assert_eq!((found.coverage, found.failed > 0), (Coverage::All(12), true), "{found}");
    for threads in [4, 16] {
        assert_eq!(format!("{found:?}"), format!("{:?}", solve(threads)));
    }

    // In steps, the same.
    let mut search = project.search(study.clone()).unwrap();
    let mut steps = 1;
    let whole = loop {
        match search.advance(3).unwrap() {
            SearchStep::Done(found) => break found,
            SearchStep::Paused(_) => steps += 1,
        }
    };
    assert!(steps > 3, "{steps}");
    assert_eq!(format!("{found:?}"), format!("{whole:?}"));

    // A range cannot decide the shape.
    let error = project.optimise(&chain(vec![DesignParameter::between("n", 2.0, 5.0)]));
    fails(error, "not-adjustable", "`n`");
}

#[test]
fn cases_and_prepared_inputs_work_with_a_project() {
    let project = Project::from_text("relax.scape", crate::RELAX);
    let mut study = DesignStudy {
        overrides: vec![("tau".to_owned(), "3 s".to_owned())],
        problem: DesignProblem::new(tau(0.1, 5.0), Goal::large(Measure::end("tau")))
            .subject_to(Limit::at_least(Measure::reaches("x", 1.0), 0.0))
            .subject_to(Limit::at_most(Measure::reaches("x", 1.0), 0.5)),
        run: precise(1.0),
        ..DesignStudy::default()
    };
    // From 2 V, half of it is reached at tau ln 2.
    let half = |run: &mut rustscape::session::Simulation| {
        run.set_input_function("u", InputFunction::new(|_| Ok::<_, HostError>(2.0)))
    };
    let found = project.optimise_with(&study, half).unwrap();
    close(found.best().value("tau").unwrap(), 0.5 / 2.0_f64.ln(), 1e-4);

    study.problem = study
        .problem
        .in_case(DesignCase::new("strong", &[("u", 4.0)]))
        .in_case(DesignCase::new("weak", &[("u", 1.5)]));
    let found = project.optimise(&study).unwrap();
    close(found.best().value("tau").unwrap(), 0.5 / 3.0_f64.ln(), 1e-4);
    assert_eq!(found.best().limits[1].case, 1, "{found}");
}

/// A controller that sees the level late, so that it overshoots.
const LATE: &str = "component late
  parameters
    gain = {2, '1/s'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    der(x) == gain*({1, 'V'} - delay(x, {0.3, 's'}, History = {0, 'V'}));
  end
end
";

#[test]
fn a_model_with_a_delay_is_searched_with_pairs_of_runs() {
    let model = Project::from_text("late.scape", LATE).model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::adjustable(&["gain"])).unwrap();
    let pattern = compiled.simulate(&Options { rtol: 1e-6, ..Options::until(6.0) }).unwrap();
    let gain = vec![DesignParameter::between("gain", 0.2, 4.0)];
    let problem = DesignProblem::new(gain, Goal::large(Measure::end("gain")))
        .subject_to(Limit::at_most(Measure::largest("x"), 1.1));
    let found = pattern.optimise(&problem, &OptimiseOptions::default()).unwrap();
    let best = found.best();
    assert!(best.kept && best.limits[0].decides, "{found}");
    assert!(found.notes.iter().any(|own| own.message.contains("pairs of")), "{found}");

    // The highest gain between two others, by halving.
    let overshoot = |gain: f64| {
        let options =
            Options { rtol: 1e-9, atol: 1e-10, max_step: Some(0.01), ..Options::until(6.0) };
        let mut run = compiled.simulate(&options).unwrap();
        run.set("gain", gain, None).unwrap();
        run.run().unwrap();
        run.results().column("x").unwrap().iter().copied().fold(0.0, f64::max)
    };
    let (mut low, mut high) = (0.2, 4.0);
    for _ in 0..30 {
        let middle = f64::midpoint(low, high);
        if overshoot(middle) <= 1.1 { low = middle } else { high = middle }
    }
    close(best.value("gain").unwrap() / low, 1.0, 1e-4);
}

#[test]
fn a_search_can_be_interrupted() {
    let run = relax().simulate(&precise(1.0)).unwrap();
    let problem = DesignProblem::new(tau(0.1, 5.0), Goal::small(Measure::end("x")));
    for (calls, threads) in [(0, 1), (30, 1), (30, 4)] {
        let count = Arc::new(AtomicUsize::new(0));
        let check = move || {
            let enough = count.fetch_add(1, Ordering::Relaxed) >= calls;
            if enough { Err(HostError::new("enough", 7_u8)) } else { Ok(()) }
        };
        let options = OptimiseOptions { threads, ..OptimiseOptions::default() };
        let error = interruptible(check, || run.optimise(&problem, &options)).unwrap_err();
        assert_eq!((error.code(), error.original().as_deref()), ("interrupted", Some(&7_u8)));
    }
}

#[test]
fn measures_are_plain_data() {
    // What other languages hand over can be compared and copied.
    let measure = Measure { variable: "x".to_owned(), kind: MeasureKind::End };
    assert_eq!(measure, Measure::end("x"));
    let options = CompileOptions::adjustable(&["tau"]);
    let study = DesignStudy { compile: options, ..chain(tau(1.0, 2.0)) };
    assert_eq!(study.clone().problem, study.problem);
}
