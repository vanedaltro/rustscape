//! The initialisation explainer: broken models, and what is named as the cause.
//!
//! What contradicts what follows from each model by hand. The closest values are
//! those with the smallest sum of squared distances in typical sizes.

use rustscape::Diagnostic;
use rustscape::session::{CompileOptions, Options, Project, readable};
use rustscape::solver::{StartCause, StartProblem};

/// Why a model does not start: from its construction or from its first run.
fn explained(text: &str) -> Result<Vec<StartCause>, Vec<Diagnostic>> {
    let project = Project::from_text("broken.scape", text);
    let model = project.model(None, &[]).map_err(|error| error.messages().to_vec())?;
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let run = compiled.simulate(&Options::default()).unwrap();
    let causes = run.explain_start().unwrap();
    assert!(!run.is_started(), "the run itself stays as it is");
    Ok(causes)
}

/// The only cause.
fn cause(text: &str, problem: StartProblem) -> StartCause {
    let mut causes = explained(text).unwrap();
    assert_eq!(causes.len(), 1, "{causes:?}");
    assert_eq!(causes[0].problem, problem, "{}", readable(&causes[0].message));
    causes.remove(0)
}

fn targets(cause: &StartCause) -> Vec<&str> {
    cause.targets.iter().map(|target| &*target.name).collect()
}

fn equations(cause: &StartCause) -> Vec<&str> {
    cause.equations.iter().map(|own| own.text.as_deref().unwrap_or("?")).collect()
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "{actual} instead of {expected}");
}

const LEVER: &str = "component broken
  variables
    a = {value = {1, 'm'}, priority = priority.high};
    b = {value = {2, 'm'}, priority = priority.high};
    c = {value = {5, 'm'}, priority = priority.high};
    other = {value = {7, 'm'}, priority = priority.high};
    idle = {0, 'm'};
  end
  equations
    c == a + b;
    der(a) == {0, 'm/s'};
    der(b) == {0, 'm/s'};
    der(other) == {0, 'm/s'};
    idle == 2*other;
  end
end";

#[test]
fn three_initial_values_that_cannot_all_hold() {
    let cause = cause(LEVER, StartProblem::Targets);
    // `other` has high priority too, but does not take part.
    assert_eq!(targets(&cause), ["a", "b", "c"]);
    assert_eq!(equations(&cause), ["c = a + b"]);
    // Two metres are missing and are shared equally.
    for (target, (wanted, closest)) in
        cause.targets.iter().zip([(1.0, 5.0 / 3.0), (2.0, 8.0 / 3.0), (5.0, 13.0 / 3.0)])
    {
        near(target.wanted, wanted);
        near(target.closest, closest);
    }
    let text = readable(&cause.message);
    assert!(text.contains("`a` should be 1 m; the closest is 1.66667 m"), "{text}");
    assert!(text.contains("broken.scape:10:5"), "{text}");
}

#[test]
fn values_that_fit_need_no_explanation() {
    let fitting = LEVER.replace("{5, 'm'}", "{3, 'm'}");
    assert_eq!(explained(&fitting).unwrap(), []);
    // With a low priority, a value is only a first guess.
    let low = LEVER.replacen("priority.high", "priority.low", 1);
    assert_eq!(explained(&low).unwrap(), []);
}

#[test]
fn speeds_of_masses_that_touch() {
    // Only the time derivative of the last equation links the speeds.
    let cause = cause(
        "component broken
  parameters
    m = {1, 'kg'};
  end
  variables
    x1 = {0, 'm'};
    x2 = {0, 'm'};
    v1 = {value = {1, 'm/s'}, priority = priority.high};
    v2 = {value = {3, 'm/s'}, priority = priority.high};
    f = {0, 'N'};
  end
  equations
    der(x1) == v1;
    der(x2) == v2;
    m*der(v1) == f;
    m*der(v2) == -f;
    x1 == x2;
  end
end",
        StartProblem::Targets,
    );
    assert_eq!(targets(&cause), ["v1", "v2"]);
    assert_eq!(equations(&cause), ["der(x1) = v1", "der(x2) = v2", "x1 = x2"]);
    let differentiated: Vec<bool> = cause.equations.iter().map(|own| own.differentiated).collect();
    assert_eq!(differentiated, [false, false, true]);
    cause.targets.iter().for_each(|target| near(target.closest, 2.0));
}

#[test]
fn charged_capacitors_in_parallel() {
    let cause = cause(
        "component broken
  components
    a = foundation.electrical.elements.capacitor(vc = {value = {1, 'V'}, priority = priority.high});
    b = foundation.electrical.elements.capacitor(vc = {value = {2, 'V'}, priority = priority.high});
    r = foundation.electrical.elements.resistor;
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(a.p, b.p, r.p);
    connect(a.n, b.n, r.n, g.V);
  end
end",
        StartProblem::Targets,
    );
    assert_eq!(targets(&cause), ["a.vc", "b.vc"]);
    let owners: Vec<&str> = cause.equations.iter().map(|own| &*own.owner).collect();
    // The resistor has the same voltage but is not to blame.
    assert_eq!(owners, ["a", "a", "b", "b"]);
}

#[test]
fn a_value_outside_what_a_bound_allows() {
    let cause = cause(
        "component broken
  variables
    x = {value = {2, 'm'}, imin = {0, 'm'}};
    y = {value = {1, 'm'}, priority = priority.high};
  end
  equations
    y == x + {3, 'm'};
    der(y) == {0, 'm/s'};
  end
end",
        StartProblem::Targets,
    );
    assert_eq!((targets(&cause), equations(&cause)), (vec!["y"], vec!["y = x + 3"]));
    assert_eq!(cause.limited, ["x"]);
    near(cause.targets[0].closest, 3.0);
}

/// Nothing pulls at `x` where the root ends, but `x` has no bounds.
#[test]
fn a_value_for_which_an_equation_is_undefined() {
    let text = "component broken
  variables
    x = {value = -4, priority = priority.high};
    y = 1;
  end
  equations
    y == sqrt(x);
    der(x) == {1, '1/s'};
  end
end";
    let cause = cause(text, StartProblem::Targets);
    assert_eq!((targets(&cause), equations(&cause)), (vec!["x"], vec!["y = sqrt(x)"]));
    assert_eq!(cause.limited, Vec::<String>::new());
    let text = readable(&cause.message);
    assert!(text.contains("because the equations ask for 0\n"), "{text}");
}

/// Above 0.5 A, `x` would have to be 4 A, which its bound does not allow.
#[test]
fn a_value_in_a_branch_that_cannot_hold() {
    let cause = cause(
        "component broken
  variables
    i = {value = {1, 'A'}, priority = priority.high};
    x = {value = {2, 'A'}, imax = {3, 'A'}};
  end
  equations
    if i > {0.5, 'A'}
      x == {4, 'A'};
    else
      x == {1, 'A'};
    end
    der(i) == {0, 'A/s'};
  end
end",
        StartProblem::Targets,
    );
    assert_eq!((targets(&cause), cause.equations.len()), (vec!["i"], 1));
    let text = readable(&cause.message);
    assert!(text.contains("because the equations ask for 0.5 A"), "{text}");
}

/// The closest values are exactly zero, whatever rounding makes of them.
#[test]
fn closest_values_of_zero_are_written_as_zero() {
    let cause = cause(
        "component broken
  variables
    a = {value = {1, 'm'}, priority = priority.high};
    b = {value = {1, 'm'}, priority = priority.high};
  end
  equations
    a + b == {0, 'm'};
    der(a) == {0, 'm/s'};
  end
end",
        StartProblem::Targets,
    );
    assert_eq!(targets(&cause), ["a", "b"]);
    let text = readable(&cause.message);
    assert!(text.contains("`a` should be 1 m; the closest is 0 m"), "{text}");
}

#[test]
fn an_equation_that_never_holds() {
    let cause = cause(
        "component broken
  variables
    x = {1, 'm'};
    y = {0, 'm'};
  end
  equations
    y == 2*x;
    x^2 == {-4, 'm^2'};
  end
end",
        StartProblem::Equations,
    );
    assert_eq!(equations(&cause), ["x ^ 2 = -4"]);
    assert!(cause.message.message.starts_with("no values were found"), "{:?}", cause.message);
}

#[test]
fn a_solution_outside_the_bounds() {
    let cause = cause(
        "component broken
  variables
    x = {value = {2, 'm'}, imin = {0, 'm'}};
    y = {0, 'm'};
    z = {0, 'm'};
  end
  equations
    y == x + {3, 'm'};
    2*y == {4, 'm'};
    z == x - y;
  end
end",
        StartProblem::Equations,
    );
    assert_eq!(equations(&cause), ["y = x + 3", "2 * y = 4"]);
    assert_eq!(cause.limited, ["x"]);
    assert!(readable(&cause.message).contains("`x` must be at least 0 m"));
}

#[test]
fn initial_equations_that_contradict_each_other() {
    let cause = cause(
        "component broken
  variables
    x = {0, 'V'};
    y = {0, 'V'};
    z = {0, 'V'};
  end
  equations
    der(x) == {1, 'V/s'};
    y == 3*x;
    z == x + y;
  end
  equations (Initial = true)
    x == {2, 'V'};
    y == {5, 'V'};
  end
end",
        StartProblem::Equations,
    );
    assert_eq!(equations(&cause), ["y = 3 * x", "x = 2", "y = 5"]);
    let initial: Vec<bool> = cause.equations.iter().map(|own| own.initial).collect();
    assert_eq!(initial, [false, true, true]);
}

#[test]
fn a_logarithm_of_zero() {
    let cause = cause(
        "component broken
  variables
    x = 0;
    y = 0;
  end
  equations
    log(x) == -x - 1/x;
    y == x;
  end
end",
        StartProblem::Undefined,
    );
    assert_eq!(equations(&cause), ["ln(x) = -x - 1 / x"]);
    assert_eq!(cause.values, [("x".to_owned(), 0.0)]);
}

#[test]
fn a_solution_that_is_too_far_away() {
    // The slope at zero leads away from the only root, which Newton's method
    // in Python finds from -1.75.
    let cause = cause(
        "component broken
  variables
    x = 0;
  end
  equations
    x^3 - 2*x + 1.9 == 0;
  end
end",
        StartProblem::Search,
    );
    assert_eq!(cause.values[0].0, "x");
    near(cause.values[0].1, -1.755_629_004_764_414);
}

#[test]
fn an_assertion_that_is_violated() {
    let cause = cause(
        "component broken
  variables
    level = {value = {3, 'm'}, priority = priority.high};
  end
  equations
    der(level) == {0, 'm/s'};
    assert(level < {2, 'm'}, 'the tank is too full');
  end
end",
        StartProblem::Other,
    );
    assert_eq!(cause.message.code.as_deref(), Some("assertion"));
    let text = readable(&cause.message);
    assert!(text.contains("the tank is too full") && text.contains("level < 2"), "{text}");
}

#[test]
fn a_table_that_is_too_short() {
    let cause = cause(
        "component broken
  variables
    x = {value = {7, 'm'}, priority = priority.high};
    y = 0;
  end
  equations
    der(x) == {0, 'm/s'};
    y == tablelookup({[0 1 2], 'm'}, [0 1 4], x, extrapolation = error);
  end
end",
        StartProblem::Other,
    );
    assert_eq!(cause.message.code.as_deref(), Some("outside-table"));
    assert!(readable(&cause.message).contains("7 [m] and the table covers 0 to 2 [m]"));
}

#[test]
fn different_voltage_sources_in_parallel() {
    let cause = cause(
        "component broken
  components
    a = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    b = foundation.electrical.sources.dc_voltage(v0 = {6, 'V'});
    r = foundation.electrical.elements.resistor;
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(a.p, b.p, r.p);
    connect(a.n, b.n, r.n, g.V);
  end
end",
        StartProblem::Other,
    );
    assert_eq!(cause.message.code.as_deref(), Some("too-many-equations"));
    let text = readable(&cause.message);
    assert!(text.contains("a.v = a.v0") && text.contains("b.v = b.v0"), "{text}");
    assert!(!text.contains("r.v"), "the resistor is not to blame: {text}");
}

#[test]
fn a_circuit_without_a_reference() {
    let messages = explained(
        "component broken
  components
    source = foundation.electrical.sources.dc_voltage;
    r = foundation.electrical.elements.resistor;
  end
  connections
    connect(source.p, r.p);
    connect(source.n, r.n);
  end
end",
    )
    .unwrap_err();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].code.as_deref(), Some("no-reference"));
    assert!(messages[0].message.contains("source.p, source.n, r.p, r.n"), "{:?}", messages[0]);
}

/// Each element is a conflict of its own. Together they take seconds even without
/// optimisation, unless the time grows with the square of their number.
#[test]
fn many_separate_conflicts() {
    let text = "component broken
  variables
    x = {value = zeros(20000, 1), priority = priority.high};
  end
  equations
    x == ones(20000, 1);
  end
end";
    let causes = explained(text).unwrap();
    assert_eq!(causes.len(), 20_000);
    assert_eq!(targets(&causes[19_999]), ["x(20000)"]);
    near(causes[19_999].targets[0].closest, 1.0);
}

/// A division by what a source makes zero, found through another part.
#[test]
fn a_division_by_a_voltage_that_is_zero() {
    let text = "component broken
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {0, 'V'});
    r = foundation.electrical.elements.resistor;
    g = foundation.electrical.elements.reference;
  end
  variables
    v = {0, 'V'};
    share = 0;
    x = {value = 1, priority = priority.high};
  end
  equations
    v == source.p.v - source.n.v;
    der(x) == -x/{1, 's'};
    share == {2, 'V'}*x/(2*v);
  end
  connections
    connect(source.p, r.p);
    connect(source.n, r.n, g.V);
  end
end";
    let found = cause(text, StartProblem::Undefined);
    let message = readable(&found.message);
    for part in ["`broken` divides by zero: `v` is 0 V", "`source`: source.v = source.v0"] {
        assert!(message.contains(part), "no {part} in {message}");
    }
    // With a voltage, or where the other side of a condition counts, it starts.
    let fine = explained(&text.replace("{0, 'V'});", "{3, 'V'});")).unwrap();
    assert_eq!(fine.len(), 0, "{fine:?}");
    let guarded =
        text.replace("{2, 'V'}*x/(2*v);", "if v > {1, 'V'}, {2, 'V'}*x/(2*v) else x end;");
    let fine = explained(&guarded).unwrap();
    assert_eq!(fine.len(), 0, "{fine:?}");
}

/// The message of a run that does not start.
fn unstarted(text: &str) -> String {
    let project = Project::from_text("broken.scape", text);
    let model = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    model.simulate(&Options::default()).unwrap().run().unwrap_err().to_string()
}

/// What a run says at once agrees with the explanation.
#[test]
fn a_run_names_the_value_that_cannot_be_used() {
    let text = "component broken
  parameters
    p = {-3, 'V'};
  end
  variables
    x = {1, 'V'};
    y = 0;
    z = {value = 1, priority = priority.high};
  end
  equations
    x == p;
    y == log(x/{1, 'V'});
    der(z) == (y - z)/{1, 's'};
  end
end";
    let message = unstarted(text);
    for part in ["an equation of `broken` has no value: `x` is -3 V", "x = p"] {
        assert!(message.contains(part), "no {part} in {message}");
    }
}

/// An equation that looks like a line near zero is not certain to be one:
/// `|x + 10| = 10` also has the solution -20, and `max(x, -10) = -20` has none.
#[test]
fn limits_and_absolute_values_give_no_certain_value() {
    let model = |equations: &str| {
        format!(
            "component broken
  variables
    x = 1;
    y = 0;
    z = {{value = 1, priority = priority.high}};
  end
  equations
    {equations}
    der(z) == (y - z)/{{1, 's'}};
  end
end"
        )
    };
    let two = model("abs(x + 10) == 10; y == 1/x;");
    let message = unstarted(&two);
    assert!(!message.contains("divides by zero"), "{message}");
    let near = cause(&two, StartProblem::Search);
    assert!(readable(&near.message).contains("`x` is -20"), "{}", readable(&near.message));
    let none = model("max(x, -10) == -20; y == 1/(x + 20);");
    let message = unstarted(&none);
    assert!(!message.contains("divides by zero"), "{message}");
    assert_ne!(explained(&none).unwrap()[0].problem, StartProblem::Undefined);
}
