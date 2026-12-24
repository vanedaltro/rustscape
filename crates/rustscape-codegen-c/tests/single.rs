//! Single precision has the accuracy that the documentation of the crate
//! promises. These tests need a C compiler and do nothing without one.
#![allow(clippy::unwrap_used)]

mod common;

use common::compiler::{self, Difference, both, compare, find};
use common::models::{self, FILTER, HIT, MIXED, PLACES};
use rustscape_codegen_c::{Number, Options, generate};
use rustscape_realtime::{Initial, Method, Settings, prepare};

/// The promised accuracy of values that are integrated or set by events, of all
/// others, and the share of steps in which those may be worse than `NOISE`.
const KEPT: f64 = 2e-3;
const OTHERS: f64 = 0.1;
const NOISY: f64 = 0.02;

/// Fluids whose pressures or energies need more digits. The code has to say so.
const NEED_DOUBLES: [&str; 12] = [
    "controlled_flows",
    "pneumatic_cylinder",
    "hydraulic_actuator",
    "two_streams",
    "water_at_work",
    "water_through_valves_warms",
    "condensing_refrigerant",
    "cooled_condenser",
    "heated_evaporator",
    "heated_vessel",
    "refrigeration_cycle",
    "steam_pipe",
];

fn is_accurate(name: &str, found: &Difference, steps: usize) {
    #[allow(clippy::cast_precision_loss)]
    let noisy = found.noisy as f64 / steps as f64;
    eprintln!("{name}: {:.1e} {:.1e} {noisy}", found.largest, found.other);
    // One sample of `mixed` is taken a step later, and what follows it then
    // differs until the next one.
    let noisy = if name == "mixed" { 0.0 } else { noisy };
    let good = found.largest <= KEPT && found.other <= OTHERS && noisy <= NOISY;
    assert!(good && found.status.is_none(), "{name}: {found:?}");
}

#[test]
fn examples_are_accurate() {
    let Some(compiler) = find() else { return };
    let mut count = 0;
    for (name, text, duration) in common::examples() {
        let model = common::model(&text);
        let Ok(plan) = prepare(&model, &Settings::new(duration / 1e3), &Initial::default()) else {
            continue;
        };
        let [options, _] = both(Number::Single);
        if name == "noisy_measurement" {
            // Its random numbers need more digits.
            let errors = generate(&plan, &options).unwrap_err();
            assert!(common::messages(&errors).contains("`even.z`"));
            assert_eq!(errors[0].code.as_deref(), Some("not-representable"));
            continue;
        }
        let place = common::directory(&format!("single/{name}"));
        let found = compare(&compiler, &place, &plan, &options, &[], 1000).unwrap();
        if NEED_DOUBLES.contains(&&*name) {
            let status = found.status.as_deref().unwrap_or_default();
            assert!(!status.is_empty() && !status.contains(": 0 instead"), "{name}: {found:?}");
            continue;
        }
        is_accurate(&name, &found, 1000);
        count += 1;
    }
    assert!(count > 40, "only {count} examples ran");
}

#[test]
fn functions_tables_and_impacts_are_accurate() {
    let Some(compiler) = find() else { return };
    let kinds = [("linear", "linear"), ("smooth", "nearest")];
    for (name, text) in [
        ("functions", models::functions(&[])),
        ("tables", models::tables(&kinds, -1.0, 3.0)),
        ("ladder", models::ladder(30)),
        ("mixed", MIXED.to_owned()),
        ("hit", HIT.to_owned()),
        ("places", PLACES.to_owned()),
    ] {
        for method in [Method::BackwardEuler, Method::Trapezoidal] {
            let settings = Settings { method, ..Settings::new(1e-3) };
            let plan = prepare(&common::model(&text), &settings, &Initial::default()).unwrap();
            let place = common::directory(&format!("single-{name}-{method:?}"));
            for options in both(Number::Single) {
                let found = compare(&compiler, &place, &plan, &options, &[], 300).unwrap();
                is_accurate(name, &found, 300);
            }
        }
    }
}

/// Each step adds less than the last digit of the value. By hand, x is
/// 1 + 1e-4 t.
#[test]
fn slow_values_do_not_stand_still() {
    let Some(compiler) = find() else { return };
    let text = "component slow
  variables
    x = {value = 1, priority = priority.high};
  end
  equations
    der(x) == {1e-4, '1/s'};
  end
end
";
    let plan = prepare(&common::model(text), &Settings::new(1e-4), &Initial::default()).unwrap();
    let options = Options { number: Number::Single, ..Options::default() };
    let code = generate(&plan, &options).unwrap();
    let place = common::directory("slow");
    let x = code.values.iter().position(|name| name == "slow_v_x").unwrap();
    let rows = compiler::run(&compiler, &place, &plan, &code, &[], 100_000).unwrap();
    let last = rows.last().unwrap();
    assert!((last.values[x] - 1.001).abs() < 2e-7, "{}", last.values[x]);
    assert!((last.time - 10.0).abs() < 2e-6, "{}", last.time);
}

/// Neither files nor their use in a program name the other type.
#[test]
fn nothing_is_calculated_with_doubles() {
    let plan = prepare(&common::model(MIXED), &Settings::new(1e-3), &Initial::default()).unwrap();
    for (number, other) in [(Number::Single, "double"), (Number::Double, "float")] {
        let code = generate(&plan, &Options { number, ..Options::default() }).unwrap();
        for text in [&code.header, &code.source] {
            let words = |line: &str| {
                line.split(|c: char| !c.is_alphanumeric() && c != '_').any(|word| word == other)
            };
            assert_eq!(text.lines().find(|line| words(line)), None);
        }
    }
}

/// `1e-60` is zero as a `float`, so that a resistance would disappear.
#[test]
fn numbers_out_of_range_are_refused() {
    let text = FILTER.replace("{1, 'uF'}", "{1e-60, 'F'}");
    let settings = Settings::new(1e-3);
    let model = common::model(&text);
    let single = Options { number: Number::Single, ..Options::default() };
    let plan = prepare(&model, &settings, &Initial::default()).unwrap();
    let errors = generate(&plan, &single).unwrap_err();
    assert!(errors.iter().all(|error| error.code.as_deref() == Some("not-representable")));
    assert!(generate(&plan, &Options::default()).is_ok());

    // The step itself, although the parts of it that jumps use would fit.
    let plan = prepare(&common::model(FILTER), &Settings::new(1e39), &Initial::default()).unwrap();
    let errors = generate(&plan, &single).unwrap_err();
    assert!(common::messages(&errors).contains("the length of a step"));
}
