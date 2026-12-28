//! The best design, against published problems and closed forms.
#![allow(clippy::unwrap_used)]

mod common;

use std::f64::consts::E;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use common::{close, experiment, near, q, single, text};
use rustscape_analysis::{
    Coverage, DesignCase, DesignParameter, DesignProblem, Ending, Experiment, Goal, Limit, Measure,
    OptimiseOptions, Optimum, Over, Part, RangeEnd, SearchProgress, SearchReport, SearchStep,
    SearchSteps, Stop, optimise,
};
use rustscape_ir::{Expr, HostError, Model, Priority};
use rustscape_solve::interruptible;

fn solve(base: &Experiment, problem: &DesignProblem) -> Optimum {
    with(base, problem, &OptimiseOptions::default())
}

fn with(base: &Experiment, problem: &DesignProblem, options: &OptimiseOptions) -> Optimum {
    optimise(base, problem, options).unwrap_or_else(|errors| panic!("{}", text(&errors)))
}

fn end(name: &str) -> Measure {
    Measure::end(name)
}

/// A model without time: named parameters, and variables as functions of them.
fn formulas(
    parameters: &[(&str, f64, &str)],
    outputs: &[(&str, &str)],
    define: impl Fn(&[Expr]) -> Vec<Expr>,
) -> Experiment {
    let model = single(|c| {
        let mut own = Vec::new();
        for (name, value, unit) in parameters {
            own.push(c.parameter(name, *value, unit)?);
        }
        for ((name, unit), value) in outputs.iter().zip(define(&own)) {
            let output = c.variable(name, unit)?;
            c.equation(output, value)?;
        }
        Ok(())
    });
    let names: Vec<&str> = parameters.iter().map(|own| own.0).collect();
    experiment(&model, &names)
}

/// Problem 71 of Hock and Schittkowski, "Test Examples for Nonlinear Programming
/// Codes" (1981).
#[test]
fn a_published_problem_is_solved_through_a_model() {
    let names = ["a", "b", "c", "d"];
    let base = formulas(
        &names.map(|name| (name, 2.0, "1")),
        &[("goal", "1"), ("product", "1"), ("sum", "1")],
        |x| {
            let square = |k: usize| &x[k] * &x[k];
            vec![
                &x[0] * &x[3] * (&x[0] + &x[1] + &x[2]) + &x[2],
                &x[0] * &x[1] * &x[2] * &x[3],
                square(0) + square(1) + square(2) + square(3),
            ]
        },
    );
    let parameters = names.map(|name| DesignParameter::between(name, 1.0, 5.0)).to_vec();
    let problem = DesignProblem::new(parameters, Goal::small(end("goal")))
        .subject_to(Limit::at_least(end("product"), 25.0))
        .subject_to(Limit::between(end("sum"), 40.0, 40.0));
    let found = solve(&base, &problem);
    let best = found.best();
    for (name, value) in names.iter().zip([1.0, 4.742_999_4, 3.821_150_3, 1.379_408_3]) {
        near(best.value(name).unwrap(), value, 1e-4);
    }
    near(best.goals[0].value.unwrap(), 17.014_017_3, 1e-4);
    assert!(best.kept && best.limits.iter().all(|own| own.decides), "{found}");
    assert_eq!(best.parameters[0].at, Some(RangeEnd::Lower));
    assert_eq!((found.ending, found.coverage), (Ending::Settled, Coverage::Searched));
    // The other starts end at (1, 5, 1.449, 3.449), which is a second place where
    // nothing near is better.
    assert_eq!((found.reached, found.starts), (5, 8), "{found}");
    // The forces are published: 0.5523 for the product and 0.1615 for the sum.
    near(best.limits[0].price.unwrap(), 0.552_29, 1e-3);
    near(best.limits[1].price.unwrap(), -0.161_47, 1e-3);
}

#[test]
fn sizes_of_nanofarads_and_megapascals_work_together() {
    // With x nF and y MPa: the smallest x + y with x y = 4 is at 2 and 2.
    let base =
        formulas(&[("C", 1e-9, "F"), ("p", 1e6, "Pa")], &[("cost", "F"), ("work", "F*Pa")], |x| {
            vec![&x[0] + &x[1] * q(1e-15, "F/Pa"), &x[0] * &x[1]]
        });
    let problem = |c: (f64, f64), p: (f64, f64)| {
        let parameters =
            vec![DesignParameter::between("C", c.0, c.1), DesignParameter::between("p", p.0, p.1)];
        DesignProblem::new(parameters, Goal::small(end("cost")))
            .subject_to(Limit::at_least(end("work"), 4e-3))
    };
    // Ranges with equal steps, and wide ones with equal factors.
    for problem in [problem((1e-10, 5e-9), (1e5, 5e6)), problem((1e-12, 1e-6), (1e3, 1e9))] {
        let found = solve(&base, &problem);
        let best = found.best();
        near(best.value("C").unwrap(), 2e-9, 1e-4);
        near(best.value("p").unwrap(), 2e6, 1e-4);
        near(best.goals[0].value.unwrap(), 4e-9, 1e-5);
        assert_eq!((found.reached, best.parameters[0].unit.as_str()), (8, "F"), "{found}");
        // If nothing else changes, one more farad costs one.
        near(best.parameters[0].slopes[0], 1.0, 1e-6);
        near(best.parameters[1].slopes[0], 1e-15, 1e-6);
        // The cost is 2 sqrt(work) in these units.
        near(best.limits[0].price.unwrap(), 5e-7, 1e-3);
    }
}

/// `x = a t e^(-t / T)`, whose largest value is `a T / e` at `T`.
fn hill() -> Model {
    single(|c| {
        let a = c.parameter("a", 2.0, "1/s")?;
        let time = c.parameter("T", 0.37, "s")?;
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1/s")?);
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&y, &a, Priority::High)?;
        c.equation(&time * y.der(), -&y)?;
        c.equation(x.der(), &y - &x / time)
    })
}

#[test]
fn a_limit_holds_between_the_steps_in_an_ordinary_run() {
    let base = experiment(&hill(), &["a", "T"]).until(3.0);
    let problem = DesignProblem::new(
        vec![DesignParameter::between("a", 0.1, 10.0)],
        Goal::large(Measure::integral("x")),
    )
    .subject_to(Limit::at_most(Measure::largest("x"), 0.5));
    let found = solve(&base, &problem);
    let best = found.best();
    near(best.value("a").unwrap(), 0.5 * E / 0.37, 1e-4);
    let largest = best.limits[0].readings[0];
    assert!(best.kept && best.limits[0].decides, "{found}");
    assert!(largest.value.unwrap() <= 0.500_005, "{largest:?}");
    close(largest.time.unwrap(), 0.37, 1e-3);
}

#[test]
fn a_time_that_must_come_early_is_kept() {
    // The variable reaches 0.5 at -T ln(1 - 0.5 / u), which is wanted at 1 s.
    let model = single(|c| {
        let time = c.parameter("T", 5.0, "s")?;
        let x = c.variable("x", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.equation(time * x.der(), 1.0 - x)
    });
    let base = experiment(&model, &["T"]).until(4.0);
    let parameters = vec![DesignParameter::between("T", 0.1, 50.0)];
    let reached = Measure::reaches("x", 0.5);
    // At the first place, and at most others, the time never comes.
    let problem = DesignProblem::new(parameters.clone(), Goal::small(end("x")))
        .subject_to(Limit::at_most(reached.clone(), 1.0));
    let found = solve(&base, &problem);
    near(found.best().value("T").unwrap(), std::f64::consts::LN_2.recip(), 1e-4);
    assert!(found.kept() && found.best().limits[0].decides, "{found}");

    // The latest time that still comes is just before the end.
    let problem = DesignProblem::new(parameters, Goal::large(reached));
    let found = solve(&base, &problem);
    near(found.best().value("T").unwrap(), 4.0 / std::f64::consts::LN_2, 1e-4);

    // A time that never comes is no number, neither in the progress nor for slopes.
    let seen: Arc<Mutex<Vec<SearchProgress>>> = Arc::default();
    let own = Arc::clone(&seen);
    let progress: SearchReport = Arc::new(move |now| own.lock().unwrap().push(now.clone()));
    let options = OptimiseOptions { progress: Some(progress), ..OptimiseOptions::default() };
    let parameters = vec![DesignParameter::between("T", 10.0, 50.0)];
    let problem = DesignProblem::new(parameters, Goal::small(Measure::reaches("x", 0.5)));
    let found = with(&base, &problem, &options);
    assert!(!found.kept() && found.best().goals[0].value.is_none(), "{found}");
    assert!(found.best().parameters[0].slopes.is_empty(), "{found:?}");
    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty());
    let never = |now: &SearchProgress| now.goal.is_none() && !now.kept && now.design.len() == 1;
    assert!(seen.iter().all(never), "{seen:?}");
}

/// Two gears with `a` and `b` teeth for a ratio of 0.377.
fn gears() -> Experiment {
    let teeth = [("a", 20.0, "1"), ("b", 20.0, "1")];
    formulas(&teeth, &[("error", "1"), ("size", "1")], |x| {
        let error = &x[0] / &x[1] - 0.377;
        vec![&error * &error, &x[0] + &x[1]]
    })
}

#[test]
fn whole_teeth_are_the_best_of_all_combinations() {
    let parameters = vec![DesignParameter::whole("a", 12, 60), DesignParameter::whole("b", 12, 80)];
    let problem = DesignProblem::new(parameters, Goal::small(end("error")))
        .subject_to(Limit::at_most(end("size"), 90.0));
    let mut best = (f64::INFINITY, 0.0, 0.0);
    for a in 12..=60 {
        for b in 12..=80 {
            let (a, b) = (f64::from(a), f64::from(b));
            let error = a / b - 0.377;
            if a + b <= 90.0 && error * error < best.0 {
                best = (error * error, a, b);
            }
        }
    }
    let found = solve(&gears(), &problem);
    let own = found.best();
    assert_eq!((own.value("a"), own.value("b")), (Some(best.1), Some(best.2)), "{found}");
    assert_eq!((found.coverage, found.ending), (Coverage::All(49 * 69), Ending::Complete));
    assert_eq!(own.parameters[0].neighbours.len(), 2);

    // A search of the same problem says that it is only one.
    let options = OptimiseOptions { combinations: 1000, ..OptimiseOptions::default() };
    let searched = with(&gears(), &problem, &options);
    assert_eq!(searched.best().parameters, own.parameters);
    assert_eq!(searched.coverage, Coverage::Searched);
    assert!(searched.runs < 49 * 69, "{searched}");

    // Too few runs for a search are no reason to say nothing.
    let options = OptimiseOptions { runs: 100, ..options };
    let short = with(&gears(), &problem, &options);
    assert_eq!((short.ending, short.kept()), (Ending::RunsUsed, true), "{short}");
}

#[test]
fn parts_and_lists_are_chosen_together_with_a_range() {
    // A motor with a gear that must bring a torque: speed = n / g, torque = m g.
    let names = [("n", 1.0, "1"), ("m", 1.0, "1"), ("g", 1.0, "1"), ("fan", 1.0, "1")];
    let base = formulas(&names, &[("speed", "1"), ("torque", "1")], |x| {
        vec![&x[0] / &x[2] - (&x[3] - 3.0) * (&x[3] - 3.0), &x[1] * &x[2]]
    });
    let parts = vec![
        Part::new("small", &[("n", 300.0), ("m", 1.0)]),
        Part::new("middle", &[("n", 200.0), ("m", 2.0)]),
        Part::new("strong", &[("n", 90.0), ("m", 4.0)]),
    ];
    let problem = DesignProblem::new(
        vec![
            DesignParameter::parts("motor", parts),
            DesignParameter::between("g", 1.0, 50.0),
            DesignParameter::list("fan", &[1.0, 2.5, 4.0]),
        ],
        Goal::large(end("speed")),
    )
    .subject_to(Limit::at_least(end("torque"), 20.0));
    let found = solve(&base, &problem);
    let best = found.best();
    // The speeds are 15, 20 and 18, less 0.25 for the fan.
    assert_eq!(best.parameters[0].part.as_deref(), Some("middle"), "{found}");
    near(best.value("g").unwrap(), 10.0, 1e-4);
    assert_eq!(best.value("fan"), Some(2.5));
    near(best.goals[0].value.unwrap(), 19.75, 1e-4);
    assert_eq!(found.coverage, Coverage::Each(9));
    assert!(best.limits[0].decides && best.parameters[0].neighbours.len() == 2, "{found}");
}

#[test]
fn a_limit_that_only_rules_out_another_choice_has_no_price() {
    // The error is the ratio, and only 3 is beyond 2.5. More room up to 3 brings
    // nothing, so nobody can say what a unit of it is worth.
    let names = [("ratio", 1.0, "1"), ("gain", 1.0, "1")];
    let base = formulas(&names, &[("heat", "1"), ("error", "1")], |x| {
        vec![6.0 / &x[0] + 1.0 / &x[1], x[0].clone()]
    });
    let parameters = vec![
        DesignParameter::list("ratio", &[1.0, 2.0, 3.0]),
        DesignParameter::between("gain", 1.0, 10.0),
    ];
    let problem = DesignProblem::new(parameters, Goal::small(end("heat")))
        .subject_to(Limit::at_most(end("error"), 2.5));
    let found = solve(&base, &problem);
    let best = found.best();
    assert_eq!(best.value("ratio"), Some(2.0), "{found}");
    assert!(best.limits[0].decides && best.limits[0].price.is_none(), "{found}");
}

#[test]
fn a_limit_keeps_its_price_in_one_case_if_it_rules_out_a_choice_in_another() {
    // The error is the gain in one case and the ratio in the other. A unit more of
    // the gain, which is at 2.5, saves 1 / 2.5^2, whatever the ratio does.
    let names = [("ratio", 1.0, "1"), ("gain", 1.0, "1"), ("other", 0.0, "1")];
    let base = formulas(&names, &[("heat", "1"), ("error", "1")], |x| {
        vec![6.0 / &x[0] + 1.0 / &x[1], &x[2] * &x[0] + (1.0 - &x[2]) * &x[1]]
    });
    let parameters = vec![
        DesignParameter::list("ratio", &[1.0, 2.0, 3.0]),
        DesignParameter::between("gain", 1.0, 10.0),
    ];
    let problem = DesignProblem::new(parameters, Goal::small(end("heat")))
        .subject_to(Limit::at_most(end("error"), 2.5))
        .in_case(DesignCase::new("gain", &[("other", 0.0)]))
        .in_case(DesignCase::new("ratio", &[("other", 1.0)]));
    let found = solve(&base, &problem);
    let best = found.best();
    assert_eq!(best.value("ratio"), Some(2.0), "{found}");
    near(best.value("gain").unwrap(), 2.5, 1e-4);
    near(best.limits[0].price.expect("a price"), -0.16, 1e-3);
}

#[test]
fn a_design_works_with_a_light_and_a_heavy_load() {
    // A rod with a cross section `a` stretches by F / a and weighs `a`.
    let base = formulas(
        &[("a", 1.0, "1"), ("force", 1.0, "1")],
        &[("stretch", "1"), ("weight", "1")],
        |x| vec![&x[1] / &x[0], x[0].clone()],
    );
    let parameters = vec![DesignParameter::between("a", 0.1, 90.0)];
    let problem = DesignProblem::new(parameters.clone(), Goal::small(end("weight")))
        .subject_to(Limit::at_most(end("stretch"), 0.5))
        .in_case(DesignCase::new("light", &[("force", 2.0)]))
        .in_case(DesignCase::new("heavy", &[("force", 7.0)]));
    let found = solve(&base, &problem);
    let limit = &found.best().limits[0];
    near(found.best().value("a").unwrap(), 14.0, 1e-4);
    assert_eq!((limit.case, limit.decides, limit.readings.len()), (1, true, 2), "{found}");

    // The mean of (F / a - 1)^2 is smallest at 53 / 9, and the largest one where
    // both cases are equally bad: at 4.5.
    let base = formulas(&[("a", 1.0, "1"), ("force", 1.0, "1")], &[("miss", "1")], |x| {
        vec![(&x[1] / &x[0] - 1.0) * (&x[1] / &x[0] - 1.0)]
    });
    for (over, wanted) in [(Over::Mean, 53.0 / 9.0), (Over::Worst, 4.5)] {
        let mut own = DesignProblem::new(parameters.clone(), Goal::small(end("miss")).over(over));
        own.cases.clone_from(&problem.cases);
        let found = solve(&base, &own);
        near(found.best().value("a").unwrap(), wanted, 1e-4);
        assert!(found.notes.is_empty(), "{found}");
    }
}

#[test]
fn two_goals_give_a_known_curve() {
    // Schaffer (1985): x^2 and (x - 2)^2, so that sqrt(f) + sqrt(g) = 2.
    let base = formulas(&[("x", 1.0, "1")], &[("f", "1"), ("g", "1")], |x| {
        vec![&x[0] * &x[0], (&x[0] - 2.0) * (&x[0] - 2.0)]
    });
    let problem = |own: DesignParameter| {
        DesignProblem::new(vec![own], Goal::small(end("f"))).and(Goal::small(end("g")))
    };
    let found = solve(&base, &problem(DesignParameter::between("x", -10.0, 10.0)));
    assert_eq!(found.designs.len(), 11, "{found}");
    let mut last = -1.0;
    for design in &found.designs {
        let goal = |k: usize| design.goals[k].value.unwrap();
        near(goal(0).sqrt() + goal(1).sqrt(), 2.0, 1e-3);
        assert!(goal(0) > last, "{found}");
        last = goal(0);
    }
    close(found.designs[0].value("x").unwrap(), 0.0, 1e-3);
    close(found.designs[10].value("x").unwrap(), 2.0, 1e-3);

    // Whole numbers: exactly those from 0 to 2.
    let found = solve(&base, &problem(DesignParameter::whole("x", -10, 10)));
    let values: Vec<f64> = found.designs.iter().map(|own| own.value("x").unwrap()).collect();
    assert_eq!((values, found.coverage), (vec![0.0, 1.0, 2.0], Coverage::All(21)));
}

/// Alone, the second goal does not care for `y`, but the best designs for both
/// have `y = 0`.
#[test]
fn the_ends_of_a_curve_are_on_it() {
    let base =
        formulas(&[("x", 0.5, "1"), ("y", 0.8, "1")], &[("f", "1"), ("g", "1"), ("h", "1")], |x| {
            let away = (&x[0] - 1.0) * (&x[0] - 1.0) + &x[1] * &x[1];
            vec![away, &x[0] * &x[0], x[0].clone()]
        });
    let ranges = || ["x", "y"].map(|name| DesignParameter::between(name, -3.0, 3.0)).to_vec();
    for (first, second) in [("f", "g"), ("g", "f")] {
        let problem = DesignProblem::new(ranges(), Goal::small(end(first)));
        let found = solve(&base, &problem.and(Goal::small(end(second))));
        assert!(found.designs.len() >= 10, "{found}");
        for own in &found.designs {
            // On the curve, sqrt(f) + sqrt(g) = 1.
            let sum: f64 = own.goals.iter().map(|goal| goal.value.unwrap().max(0.0).sqrt()).sum();
            near(sum, 1.0, 1e-3);
        }
        let ends = [&found.designs[0], &found.designs[found.designs.len() - 1]];
        let mut x = ends.map(|own| own.value("x").unwrap());
        x.sort_by(f64::total_cmp);
        close(x[0], 0.0, 1e-3);
        close(x[1], 1.0, 1e-3);
    }
}

#[test]
fn a_small_value_of_a_limit_counts_beside_a_large_one() {
    let base = formulas(&[("x", 10.0, "1")], &[("f", "1")], |x| vec![x[0].clone()]);
    let list = vec![DesignParameter::list("x", &[-5.0, 0.5, 2.0, 1e5])];
    let problem = DesignProblem::new(list, Goal::small(end("f"))).subject_to(Limit::between(
        end("f"),
        1.0,
        1e6,
    ));
    let found = solve(&base, &problem);
    assert_eq!((found.best().value("x"), found.kept()), (Some(2.0), true), "{found}");
}

#[test]
fn an_interrupted_curve_is_an_error() {
    let base = formulas(&[("x", 1.0, "1")], &[("f", "1"), ("g", "1")], |x| {
        vec![&x[0] * &x[0], (&x[0] - 2.0) * (&x[0] - 2.0)]
    });
    let whole = vec![DesignParameter::whole("x", -2, 3)];
    let problem = DesignProblem::new(whole, Goal::small(end("f"))).and(Goal::small(end("g")));
    // Whenever it happens, also while the answer is put together.
    let mut finished = 0;
    for calls in 0..200 {
        let count = AtomicUsize::new(0);
        let check = move || {
            let enough = count.fetch_add(1, Ordering::Relaxed) >= calls;
            if enough { Err(HostError::new("enough", ())) } else { Ok(()) }
        };
        let options = OptimiseOptions { threads: 1, ..OptimiseOptions::default() };
        match interruptible(check, || optimise(&base, &problem, &options)) {
            Ok(found) => {
                finished += 1;
                assert_eq!(found.designs.len(), 3, "{found}");
            }
            Err(errors) => assert!(text(&errors).contains("enough"), "{}", text(&errors)),
        }
    }
    assert!(finished > 0 && finished < 200, "{finished}");
}

#[test]
fn limits_that_conflict_are_named_with_the_closest_design() {
    let base = formulas(
        &[("x", 1.0, "1"), ("y", 1.0, "1")],
        &[("f", "1"), ("double", "1"), ("other", "1")],
        |x| vec![&x[0] + &x[1], 2.0 * &x[0], x[1].clone()],
    );
    // 2 x must be at least 8, and x at most 2; relative to 8 and 2, both are
    // missed by one third at x = 8 / 3.
    let limits = |problem: DesignProblem| {
        problem
            .subject_to(Limit::at_most(end("other"), 5.0))
            .subject_to(Limit::at_least(end("double"), 8.0))
            .subject_to(Limit::at_most(end("f"), 2.0))
    };
    let ranges = ["x", "y"].map(|name| DesignParameter::between(name, 0.0, 10.0)).to_vec();
    let found = solve(&base, &limits(DesignProblem::new(ranges, Goal::small(end("other")))));
    assert_eq!((found.kept(), &found.conflict[..]), (false, &[1, 2][..]), "{found}");
    close(found.best().value("x").unwrap(), 8.0 / 3.0, 1e-3);
    close(found.best().value("y").unwrap(), 0.0, 1e-3);

    let whole = ["x", "y"].map(|name| DesignParameter::whole(name, 0, 10)).to_vec();
    let found = solve(&base, &limits(DesignProblem::new(whole, Goal::small(end("other")))));
    assert_eq!((found.kept(), &found.conflict[..]), (false, &[1, 2][..]), "{found}");
    // With 2 and with 3, one limit is missed by a half. The first one counts.
    assert_eq!((found.best().value("x"), found.best().value("y")), (Some(2.0), Some(0.0)));
}

#[test]
fn a_kink_changes_to_the_search_without_derivatives() {
    let base = formulas(&[("x", 1.0, "1"), ("y", 1.0, "1")], &[("f", "1")], |x| {
        let size = |own: Expr| own.apply(rustscape_ir::UnaryOp::Abs);
        vec![size(&x[0] - 0.3) + 10.0 * size(&x[1] - &x[0]) + 0.1 * &x[0]]
    });
    let ranges = ["x", "y"].map(|name| DesignParameter::between(name, -4.0, 5.0)).to_vec();
    let found = solve(&base, &DesignProblem::new(ranges, Goal::small(end("f"))));
    close(found.best().value("x").unwrap(), 0.3, 1e-4);
    close(found.best().value("y").unwrap(), 0.3, 1e-4);
    assert!(found.notes.iter().any(|own| own.message.contains("derivatives")), "{found}");
}

/// A tank whose run fails for many parameters: the root of a negative number.
fn fragile() -> Experiment {
    let model = single(|c| {
        let (a, b) = (c.parameter("a", 1.0, "1")?, c.parameter("b", 1.0, "1")?);
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(q(1.0, "s") * x.der(), -&a * &x)?;
        let inside = 1.0 - &a * &a - &b * &b + 0.1 * &x;
        c.equation(y, inside.apply(rustscape_ir::UnaryOp::Sqrt) + &a + 2.0 * b)
    });
    experiment(&model, &["a", "b"]).until(1.0)
}

#[test]
fn answers_are_the_same_for_every_number_of_threads() {
    let ranges = |whole: bool| {
        let own = if whole {
            DesignParameter::whole("b", -3, 3)
        } else {
            DesignParameter::between("b", -2.0, 2.0)
        };
        vec![DesignParameter::between("a", -2.0, 2.0), own]
    };
    let smooth = DesignProblem::new(ranges(false), Goal::large(end("y")));
    let two = DesignProblem::new(ranges(false), Goal::large(end("y"))).and(Goal::large(end("x")));
    let mixed = DesignProblem::new(ranges(true), Goal::large(end("y")));
    let few = OptimiseOptions { combinations: 1, runs: 3000, ..OptimiseOptions::default() };
    for (problem, base) in [
        (&smooth, OptimiseOptions::default()),
        (&two, OptimiseOptions { points: 3, runs: 1000, ..OptimiseOptions::default() }),
        (&mixed, OptimiseOptions::default()),
        (&mixed, few),
    ] {
        let run = |threads: usize| {
            with(&fragile(), problem, &OptimiseOptions { threads, ..base.clone() })
        };
        let one = run(1);
        assert!(one.failed > 0 && !one.failures.is_empty(), "{one}");
        for threads in [4, 16] {
            let other = run(threads);
            // Texts of numbers are exact.
            assert_eq!(format!("{one:?}"), format!("{other:?}"));
        }
    }
}

/// Does a search in steps, and says how many there were.
fn in_steps(problem: &DesignProblem, options: &OptimiseOptions, runs: usize) -> (Optimum, usize) {
    let (mut steps, mut last) = (SearchSteps::default(), 0);
    for count in 1.. {
        match steps.advance(&fragile(), problem, options, runs).unwrap() {
            SearchStep::Done(found) => return (*found, count),
            SearchStep::Paused(progress) => {
                assert!(progress.runs > last, "{progress:?} after {last}");
                last = progress.runs;
            }
        }
    }
    unreachable!()
}

#[test]
fn steps_lead_to_the_same_answer() {
    let range = |name: &str| DesignParameter::between(name, -2.0, 2.0);
    let whole = |name: &str| DesignParameter::whole(name, -3, 3);
    let goal = || Goal::large(end("y"));
    let limit = || Limit::at_most(end("x"), 0.5);
    let ranges = DesignProblem::new(vec![range("a"), range("b")], goal()).subject_to(limit());
    let two = DesignProblem::new(vec![range("a"), range("b")], goal()).and(Goal::large(end("x")));
    let mixed = DesignProblem::new(vec![range("a"), whole("b")], goal())
        .in_case(DesignCase::new("one", &[]))
        .in_case(DesignCase::new("other", &[]));
    let lists = DesignProblem::new(vec![whole("a"), whole("b")], goal()).and(Goal::large(end("x")));
    let base = OptimiseOptions { points: 3, runs: 1000, ..OptimiseOptions::default() };
    for (problem, step) in [(&ranges, 7), (&two, 60), (&mixed, 40), (&lists, 1)] {
        for threads in [1, 4] {
            let options = OptimiseOptions { threads, ..base.clone() };
            let whole = with(&fragile(), problem, &options);
            let (found, count) = in_steps(problem, &options, step);
            assert!(count > 3, "{count}");
            assert_eq!(format!("{whole:?}"), format!("{found:?}"));
        }
    }
}

#[test]
fn a_search_in_steps_can_end_early() {
    let range = |name: &str| DesignParameter::between(name, -2.0, 2.0);
    let problem = DesignProblem::new(vec![range("a"), range("b")], Goal::large(end("y")));
    let options = OptimiseOptions { threads: 1, ..OptimiseOptions::default() };
    let mut steps = SearchSteps::default();
    let SearchStep::Paused(progress) = steps.advance(&fragile(), &problem, &options, 30).unwrap()
    else {
        panic!("the search is over");
    };
    steps.finish();
    // However few runs the step may do, it comes to an end.
    let SearchStep::Done(found) = steps.advance(&fragile(), &problem, &options, 1).unwrap() else {
        panic!("the search goes on");
    };
    assert_eq!(found.ending, Ending::Stopped);
    let goal = found.best().goals[0].value.unwrap();
    assert!(goal >= progress.goal.unwrap() - 1e-6, "{goal} {progress:?}");
    assert!(found.runs <= progress.runs + 3, "{found}");

    // Nothing is known before the first step.
    let mut steps = SearchSteps::default();
    steps.finish();
    let errors = steps.advance(&fragile(), &problem, &options, 1).unwrap_err();
    assert!(text(&errors).contains("stopped"), "{}", text(&errors));
}

#[test]
fn a_search_that_is_stopped_returns_its_best_design() {
    for whole in [false, true] {
        let stop = Stop::default();
        let seen: Arc<Mutex<Option<f64>>> = Arc::default();
        let calls = Arc::new(AtomicUsize::new(0));
        let own = (stop.clone(), Arc::clone(&seen), Arc::clone(&calls));
        let options = OptimiseOptions {
            threads: 1,
            stop,
            progress: Some(Arc::new(move |progress| {
                let (stop, seen, calls) = &own;
                if calls.fetch_add(1, Ordering::Relaxed) == 12 {
                    *seen.lock().unwrap() = progress.goal;
                    stop.stop();
                }
            })),
            ..OptimiseOptions::default()
        };
        let parameters = if whole {
            vec![DesignParameter::whole("a", 12, 60), DesignParameter::whole("b", 12, 80)]
        } else {
            vec![
                DesignParameter::between("a", 12.0, 60.0),
                DesignParameter::between("b", 12.0, 80.0),
            ]
        };
        let problem = DesignProblem::new(parameters, Goal::small(end("error")));
        let found = with(&gears(), &problem, &options);
        let goal = seen.lock().unwrap().unwrap();
        assert_eq!((found.ending, found.coverage), (Ending::Stopped, Coverage::Searched));
        let own = found.best();
        assert!(own.goals[0].value.unwrap() <= goal * (1.0 + 1e-9), "{found} {goal}");
        assert!(found.runs <= 20, "{found}");
    }

    // Stopped before it begins, there is nothing to return.
    let options = OptimiseOptions::default();
    options.stop.stop();
    let problem = DesignProblem::new(
        vec![DesignParameter::between("a", 1.0, 2.0)],
        Goal::small(end("error")),
    );
    let errors = optimise(&gears(), &problem, &options).unwrap_err();
    assert!(text(&errors).contains("stopped"), "{}", text(&errors));
}

#[test]
fn a_search_where_every_run_fails_says_so() {
    let ranges = ["a", "b"].map(|name| DesignParameter::between(name, 3.0, 4.0)).to_vec();
    let problem = DesignProblem::new(ranges, Goal::large(end("y")));
    let errors = optimise(&fragile(), &problem, &OptimiseOptions::default()).unwrap_err();
    assert!(errors.len() > 1 && text(&errors).contains("every run failed"), "{}", text(&errors));
}

#[test]
fn questions_without_sense_are_refused() {
    let range = |name: &str| vec![DesignParameter::between(name, 1.0, 2.0)];
    let goal = || Goal::small(end("error"));
    let empty = Limit { lower: None, ..Limit::at_least(end("size"), 1.0) };
    for (problem, part) in [
        (DesignProblem::new(Vec::new(), goal()), "no parameter"),
        (DesignProblem::new(range("none"), goal()), "none"),
        (DesignProblem::new(range("a"), Goal::small(end("none"))), "none"),
        (DesignProblem::new([range("a"), range("a")].concat(), goal()), "more than once"),
        (DesignProblem::new(vec![DesignParameter::between("a", 2.0, 1.0)], goal()), "higher"),
        (DesignProblem::new(vec![DesignParameter::between("a", -1e308, 1e308)], goal()), "wide"),
        (DesignProblem::new(vec![DesignParameter::list("a", &[])], goal()), "list"),
        (DesignProblem::new(range("a"), goal()).subject_to(empty), "no sense"),
        (DesignProblem::new(range("a"), goal().over(Over::Case("x".into()))), "no case"),
        (
            DesignProblem::new(range("a"), goal()).in_case(DesignCase::new("one", &[("a", 1.0)])),
            "also given",
        ),
    ] {
        let errors = optimise(&gears(), &problem, &OptimiseOptions::default()).unwrap_err();
        assert!(text(&errors).contains(part), "{part}: {}", text(&errors));
    }
}
