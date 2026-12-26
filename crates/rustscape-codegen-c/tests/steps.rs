//! Generated code computes the same as the engine. These tests need a C
//! compiler and do nothing without one.
#![allow(clippy::unwrap_used)]

mod common;

use std::process::Command;
use std::sync::Arc;

use common::compiler::{self, Change, WARNINGS, both, compare, execute, find, store};
use common::models::{self, FILTER, HIT, MIXED, PLACES};
use rustscape_codegen_c::{Number, Options, generate};
use rustscape_compile::{InputDerivative, compile};
use rustscape_lang::model::Project;
use rustscape_realtime::{Initial, Method, Settings, StepPlan, prepare};

fn plan(text: &str, settings: &Settings) -> StepPlan {
    let model = common::model(text);
    prepare(&model, settings, &Initial::default())
        .unwrap_or_else(|errors| panic!("{}", common::messages(&errors)))
}

/// Requires the documented agreement of double precision, also of all flags,
/// with both ways to solve linear equations.
fn agree(name: &str, plan: &StepPlan, changes: &[(usize, Change)], steps: usize) {
    let Some(compiler) = find() else { return };
    let directory = common::directory(name);
    for options in both(Number::Double) {
        let found = compare(&compiler, &directory, plan, &options, changes, steps).unwrap();
        assert!(found.largest <= 1e-9 && found.status.is_none(), "{name}: {found:?}");
    }
}

#[test]
fn events_modes_and_impacts() {
    for (name, text) in [("mixed", MIXED), ("hit", HIT), ("places", PLACES)] {
        for method in [Method::BackwardEuler, Method::Trapezoidal] {
            let settings = Settings { method, event_iterations: 4, ..Settings::new(1e-3) };
            let plan = plan(text, &settings);
            let kernel = !plan.elimination.kernel.rows.is_empty();
            assert!(kernel || name != "places");
            agree(&format!("{name}-{method:?}"), &plan, &[], 1000);
        }
    }
}

/// The run has all kinds of trouble: too few iterations, singular equations,
/// numbers that are not finite, and conditions that do not hold.
#[test]
fn trouble_is_flagged_alike() {
    let flags = |plan: &StepPlan| {
        let rows = compiler::reference(plan, &[], 1000);
        rows.iter().fold(0, |all, row| all | row.flags)
    };
    let hasty = Settings {
        newton_iterations: 1,
        mode_iterations: 1,
        event_iterations: 1,
        impulse_iterations: 1,
        ..Settings::new(1e-3)
    };
    let mixed = plan(MIXED, &hasty);
    let trouble = "component trouble
  variables
    a = 0;
    b = 0;
    c = {value = 1, priority = priority.high};
    d = 0;
    e = 0;
  end
  variables (Event = true)
    kick = 0;
  end
  events
    when edge(time > {0.2, 's'})
      kick = 10;
    end
  end
  equations
    if time < {0.5, 's'}
      a == 2;
      b == 1;
    else
      a + b == 3;
      2*a + 2*b == 6;
    end
    der(c)*{1, 's'} == -2;
    d == log(c);
    e^3 + e == kick;
    assert(c > 0.5, 'c is large', Action = simscape.enum.assert.action.warn);
  end
end
";
    let trouble = plan(trouble, &hasty);
    // Not converged, conditions and events open, jump, singular, not finite,
    // violated.
    assert_eq!(flags(&mixed) | flags(&trouble), 127);
    agree("hasty", &mixed, &[], 1000);
    agree("trouble", &trouble, &[], 1000);
}

#[test]
fn every_function() {
    let plan = plan(&models::functions(&[]), &Settings::new(1e-3));
    agree("functions", &plan, &[], 1000);
}

#[test]
fn every_kind_of_table() {
    let kinds = |extrapolation| ["linear", "smooth"].map(|i| (i, extrapolation));
    let open = [kinds("linear"), kinds("nearest")].concat();
    for (name, text) in [
        ("tables", models::tables(&open, -1.0, 3.0)),
        ("limited-tables", models::tables(&kinds("error"), 0.5, 1.5)),
    ] {
        let plan = plan(&text, &Settings::new(1e-3));
        let left = compiler::reference(&plan, &[], 1000).iter().any(|row| row.flags & 64 != 0);
        assert_eq!(left, name == "limited-tables");
        agree(name, &plan, &[], 1000);
    }
}

#[test]
fn large_systems() {
    let plan = plan(&models::ladder(120), &Settings::new(1e-4));
    let straight = generate(&plan, &Options::default()).unwrap();
    assert!(straight.source.contains("factor_divides["), "large systems need loops");
    agree("ladder", &plan, &[], 100);
}

/// The step after an input jumps, a parameter changes and a restart.
#[test]
fn inputs_and_parameters() {
    let model = common::adjustable(FILTER, &["R", "C"]);
    let changes = [
        (10, Change::Input(0, 5.0, 0.0)),
        (300, Change::Parameter(0, 3300.0)),
        (300, Change::Parameter(1, 2e-6)),
        (500, Change::Input(0, -1.0, 0.0)),
        (500, Change::Restart),
    ];
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        let settings = Settings { method, ..Settings::new(1e-5) };
        let plan = prepare(&model, &settings, &Initial::default()).unwrap();
        assert_eq!((&*plan.parameters[0].0, &*plan.parameters[1].0), ("R", "C"));
        agree(&format!("filter-{method:?}"), &plan, &changes, 1000);
    }
}

/// A model that uses the rate of an input gets it with the value.
#[test]
fn inputs_with_rates() {
    let Some(compiler) = find() else { return };
    let text = "component loaded
  inputs
    u = {0, 'V'};
  end
  variables
    v = {0, 'V'};
    i = {0, 'A'};
  end
  equations
    v == u;
    i == {2, 'F'}*der(u);
  end
end
";
    let model = Project::new().source("loaded.scape", text).model("loaded", &[]).unwrap();
    let options = rustscape_compile::Options {
        input_derivatives: [("u".to_owned(), InputDerivative::Supplied)].into(),
        ..rustscape_compile::Options::default()
    };
    let model = Arc::new(compile(&model, &options).unwrap());
    let plan = prepare(&model, &Settings::new(0.1), &Initial::default()).unwrap();
    let code = generate(&plan, &Options::default()).unwrap();
    let changes = [(0, Change::Input(0, 1.3, 3.0)), (2, Change::Input(0, 1.0, -0.5))];
    let place = common::directory("loaded");
    let rows = compiler::run(&compiler, &place, &plan, &code, &changes, 4).unwrap();
    let at = |name: &str| code.values.iter().position(|other| other == name).unwrap();
    let found: Vec<(f64, f64)> =
        rows.iter().map(|r| (r.values[at("loaded_v_v")], r.values[at("loaded_v_i")])).collect();
    for ((v, i), expected) in found.iter().zip([(1.3, 6.0), (1.3, 6.0), (1.0, -1.0), (1.0, -1.0)]) {
        assert!((v - expected.0).abs() < 1e-12 && (i - expected.1).abs() < 1e-12, "{found:?}");
    }
    agree("loaded", &plan, &changes, 4);
}

/// A resistance changes without new code. Backward Euler gives
/// `v' = v + h/(R C) (u - v')`, which is easy to follow by hand.
#[test]
fn a_changed_resistance_has_its_effect() {
    let Some(compiler) = find() else { return };
    let model = common::adjustable(FILTER, &["R"]);
    let plan = prepare(&model, &Settings::new(1e-4), &Initial::default()).unwrap();
    let changes = [(0, Change::Input(0, 5.0, 0.0)), (20, Change::Parameter(0, 4e3))];
    for number in [Number::Double, Number::Single] {
        let options = Options { number, ..Options::default() };
        let code = generate(&plan, &options).unwrap();
        let place = common::directory(&format!("resistance-{number:?}"));
        let rows = compiler::run(&compiler, &place, &plan, &code, &changes, 40).unwrap();
        let place = code.values.iter().position(|name| name == "filter_v_v").unwrap();
        let mut v = 0.0;
        for (step, row) in rows.iter().enumerate() {
            let share = 1e-4 / (if step < 20 { 1e3 } else { 4e3 } * 1e-6);
            v = (v + share * 5.0) / (1.0 + share);
            let tolerance = if number == Number::Double { 1e-14 } else { 1e-6 };
            assert!((row.values[place] - v).abs() <= tolerance * 5.0, "{step}: {row:?} not {v}");
        }
    }
}

/// Two instances take turns. Each must compute what it does alone.
#[test]
fn instances_are_independent() {
    let Some(compiler) = find() else { return };
    let model = common::adjustable(FILTER, &["R"]);
    let plan = prepare(&model, &Settings::new(1e-4), &Initial::default()).unwrap();
    let code = generate(&plan, &Options::default()).unwrap();
    let place = common::directory("instances");
    let main = "#include <stdio.h>
#include \"filter.h\"

static filter_model one, two, alone;

int main(void)
{
    int k;
    filter_init(&one);
    filter_init(&two);
    filter_set_input(&one, filter_u_u, 5.0);
    filter_set_input(&two, filter_u_u, 3.0);
    filter_set_parameter(&two, filter_p_R, 200.0);
    for (k = 0; k < 50; k++) {
        filter_step(&one);
        filter_step(&two);
    }
    filter_init(&alone);
    filter_set_input(&alone, filter_u_u, 5.0);
    for (k = 0; k < 50; k++) {
        filter_step(&alone);
    }
    /* Wrong positions and values change nothing. */
    k = filter_set_input(&alone, 1, 1.0) + filter_set_input(&alone, -1, 1.0)
        + filter_set_parameter(&alone, 1, 1.0)
        + filter_set_input(&alone, 0, filter_value(&alone, -1));
    printf(\"%d %d %d\\n\", k, filter_value(&one, filter_v_v) == filter_value(&alone, filter_v_v),
        filter_value(&two, filter_v_v) > filter_value(&one, filter_v_v) - 2.0);
    return 0;
}
";
    std::fs::write(place.join("main.c"), main).unwrap();
    let program = place.join("run");
    let source = store(&place, &code);
    let mut command = Command::new(&compiler);
    command.args(WARNINGS).arg("-o").arg(&program).arg(place.join("main.c")).arg(source);
    execute(command.arg("-lm")).unwrap();
    assert_eq!(execute(&mut Command::new(&program)).unwrap(), "0 1 1\n");
}

/// Smooth tables are computed with the same operations in the same order as in
/// the engine, so that every bit is the same. Nothing here needs a function of
/// the C library.
#[test]
fn smooth_tables_are_the_same_to_the_last_bit() {
    let Some(compiler) = find() else { return };
    let text = "component surface
  parameters
    a = [-1, 0.3, 2];
    b = [0, 0.7, 1.9, 3];
    f = [1, 3, -2, 0.1; 0, 0.4, 1, 2; 4, 2, 1, 7];
  end
  variables
    s = {value = -1.3, priority = priority.high};
    x = 0;
    y = 0;
  end
  equations
    der(s) == {1, '1/s'};
    x + 0.05*x*x*x == s;
    y + 0.1*tablelookup(a, b, f, y, x, interpolation = smooth) == s + 1;
  end
end
";
    let plan = plan(text, &Settings::new(5e-3));
    let place = common::directory("surface");
    for options in both(Number::Double) {
        let found = compare(&compiler, &place, &plan, &options, &[], 1000).unwrap();
        assert!(found.identical && found.status.is_none(), "{found:?}");
    }
}

/// Words of a model that look like code neither become code nor decide what else
/// the code needs. Variables can have names that C uses itself.
#[test]
fn words_of_the_model_stay_in_comments() {
    let text = "component words
  variables
    int = {value = 1, priority = priority.high};
    NAN = 0;
  end
  equations
    der(int)*{1, 's'} == -int;
    NAN == 2*int;
    assert(floor(-0.5) > 0, '*/ m-> modulo( worse( /* @ZERO ??/', Action = simscape.enum.assert.action.warn);
  end
end
";
    let plan = plan(text, &Settings::new(1e-3));
    agree("words", &plan, &[], 100);
}

/// An edge that is much shorter than a step, and a pulse between two steps.
#[test]
fn edges_shorter_than_a_step() {
    let text = "
component edges
  variables
    u = 0; w = 0; x = {value = 0, priority = priority.high};
  end
  equations
    if time <= {0.1, 's'}
      u == 0;
    elseif time < {0.101, 's'}
      u == (time - {0.1, 's'})/{1, 'ms'};
    else
      u == 1;
    end
    w == (if time > {0.31, 's'} && time < {0.311, 's'}, 100 else 0 end);
    {1, 's'}*der(x) == u + w - x;
  end
end
";
    for method in [Method::BackwardEuler, Method::Trapezoidal] {
        for step in [0.2, 0.03, 4e-4] {
            let plan = plan(text, &Settings { method, ..Settings::new(step) });
            agree("edges", &plan, &[], 1000);
        }
    }
}

/// `#include <math.h>` must not find the generated file.
#[test]
fn models_can_be_named_like_headers() {
    let plan = plan(&FILTER.replace("component filter", "component math"), &Settings::new(1e-5));
    let Some(compiler) = find() else { return };
    let code = generate(&plan, &Options::default()).unwrap();
    let place = common::directory("header");
    store(&place, &code);
    let mut command = Command::new(&compiler);
    command.args(WARNINGS).arg("-I").arg(&place).arg("-c").arg("-o").arg(place.join("code.o"));
    execute(command.arg(place.join(format!("{}.c", code.name)))).unwrap();
}

/// Options that ignore infinite numbers would remove the checks for them.
#[test]
fn inexact_rules_are_refused() {
    let Some(compiler) = find() else { return };
    let code = generate(&plan(FILTER, &Settings::new(1e-5)), &Options::default()).unwrap();
    let place = common::directory("rules");
    let source = store(&place, &code);
    for (option, accepted) in [("-O2", true), ("-ffast-math", false), ("-ffinite-math-only", false)]
    {
        let mut command = Command::new(&compiler);
        command.arg(option).arg("-c").arg("-o").arg(place.join("code.o")).arg(&source);
        assert_eq!(execute(&mut command).is_ok(), accepted, "{option}");
    }
}

/// The comparison itself notices changes in the code.
#[test]
fn mistakes_would_be_found() {
    let Some(compiler) = find() else { return };
    let place = common::directory("mistakes");
    for (text, from, to) in [
        (MIXED, "= m->old[0] - g *", "= m->old[0] + g *"),
        (MIXED, "restore(m, &m->before, !active)", "restore(m, &m->before, 0)"),
        (MIXED, "m->steps++;", "m->steps += 2;"),
        (HIT, "again = active && (overloaded || open)", "again = 0 && (overloaded || open)"),
        (HIT, "restore(m, &m->after, !overloaded)", "restore(m, &m->after, 1)"),
    ] {
        let plan = plan(text, &Settings::new(1e-3));
        let mut code = generate(&plan, &Options::default()).unwrap();
        assert!(code.source.contains(from), "{from} is not in the code");
        code.source = code.source.replace(from, to);
        let expected = compiler::reference(&plan, &[], 1000);
        let actual = compiler::run(&compiler, &place, &plan, &code, &[], 1000).unwrap();
        let found = compiler::difference(&plan, &expected, &actual);
        assert!(found.largest > 1e-9 || found.status.is_some(), "{from} makes no difference");
    }
}
