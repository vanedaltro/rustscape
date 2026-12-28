//! `rustscape fit`.

mod common;

use std::fmt::Write;

use common::Directory;
use rustscape::analysis::{FitOptions, Measurement, Unknown};
use rustscape::session::{CompileOptions, InputFunction, Options, Project, fit};
use serde_json::Value;

/// A warm body in a room whose temperature is measured.
const COOLING: &str = "component cooling
  inputs
    room = {20, 'degC'};
  end
  parameters
    R = {5, 'K/W'};
    C = {40, 'J/K'};
  end
  variables
    T = {value = {60, 'degC'}, priority = priority.high};
  end
  equations
    R*C*der(T) == room - T;
  end
end
";

/// Rows of a table: minutes, the body and the room.
fn rows() -> Vec<(f64, f64, f64)> {
    (0..40)
        .map(|k| {
            let time = 0.25 * f64::from(k);
            let error = 0.05 * f64::from((k * 7919) % 13 - 6);
            let round = |own: f64| (100.0 * own).round() / 100.0;
            let body = 21.0 + 39.0 * (-60.0 * time / 150.0).exp() + error;
            (time, round(body), if k % 2 == 0 { 21.0 } else { 21.1 })
        })
        .collect()
}

fn table() -> String {
    let mut text = String::from("t;body (°C);room\nmin;;°C\n");
    for (time, body, room) in rows() {
        writeln!(text, "{time};{body};{room}").unwrap();
    }
    text.replace('.', ",")
}

const PROBLEM: &str = r#"{
  "vary": ["R = 1 .. 100 K/W from 8 K/W"],
  "trials": [
    {
      "file": "data/a.csv",
      "columns": ["time = t", "T = body", "room = room in degC"],
      "check": ["7 .. 10 min"]
    }
  ]
}"#;

fn here() -> Directory {
    let table = table();
    Directory::with(&[
        ("cooling.scape", COOLING),
        ("data/a.csv", &table),
        ("sub/problem.json", &PROBLEM.replace("data/", "../data/")),
    ])
}

const OPTIONS: [&str; 14] = [
    "fit",
    "cooling.scape",
    "--data",
    "data/a.csv",
    "--column",
    "time = t",
    "--column",
    "T = body",
    "--column",
    "room = room",
    "--check",
    "7 .. 10 min",
    "--vary",
    "R = 1 .. 100 K/W from 8 K/W",
];

fn with<'a>(more: &[&'a str]) -> Vec<&'a str> {
    [&OPTIONS[..], more].concat()
}

#[test]
fn the_answer_is_that_of_rust_to_the_last_bit() {
    let here = here();
    let done = here.run(&with(&["--format", "json", "--si"])).with(0);
    let answer: Value = serde_json::from_str(&done.output).unwrap();

    let model = Project::from_text("cooling.scape", COOLING).model(None, &[]).unwrap();
    let mut compile = CompileOptions::adjustable(&["R"]);
    let supplied = rustscape::compiler::InputDerivative::Supplied;
    compile.input_derivatives.push(("room".to_owned(), supplied));
    let compiled = model.compile(&compile).unwrap();
    let mut run = compiled.simulate(&Options::until(9.75 * 60.0)).unwrap();
    let si = |own: f64| own + 273.15;
    let room = rows().iter().map(|own| (60.0 * own.0, si(own.2))).collect();
    run.set_input_function("room", InputFunction::through(room)).unwrap();
    let points = rows().into_iter().filter(|own| own.0 < 7.0).map(|own| (60.0 * own.0, si(own.1)));
    let measured = Measurement::new("T", points.collect());
    let unknown = Unknown::new("R").within(1.0, 100.0).from(8.0);
    let found = fit(&[(&run, vec![measured])], &[unknown], &FitOptions::default()).unwrap();

    let bits = |own: &Value| own.as_f64().unwrap().to_bits();
    let (own, expected) = (&answer["parameters"][0], &found.parameters[0]);
    assert_eq!(bits(&own["value"]), expected.value.to_bits());
    assert_eq!(bits(&own["deviation"]), expected.deviation.unwrap().to_bits());
    assert_eq!(bits(&own["low"]), expected.interval.unwrap().0.to_bits());
    assert_eq!(bits(&own["high"]), expected.interval.unwrap().1.to_bits());
    assert_eq!(bits(&answer["sum_of_squares"]), found.sum_of_squares.to_bits());
    assert_eq!(answer["evaluations"], found.evaluations);
    assert!((expected.value * 40.0 - 150.0).abs() < 3.0, "{expected:?}");
}

#[test]
fn a_saved_question_gives_the_same_answer() {
    let here = here();
    let options = here.run(&with(&["--format", "csv"])).with(0);
    let arguments = ["fit", "cooling.scape", "--problem", "sub/problem.json", "--format", "csv"];
    let saved = here.run(&arguments).with(0);
    assert_eq!(options.output, saved.output);
    let again = here.run(&arguments).with(0);
    assert_eq!(again.output, saved.output);
}

#[test]
fn answers_have_several_forms() {
    let here = here();
    let done = here.run(&with(&["--curves", "curves.csv", "--progress"])).with(0);
    assert!(done.output.starts_with("Parameters:\n  R = 3."), "{done:?}");
    assert!(done.output.contains("T: 28 values fitted, error 0."), "{done:?}");
    assert!(done.output.contains("T: 12 values for checking, error 0."), "{done:?}");
    assert!(done.errors.starts_with("computation 1: sum of squares "), "{done:?}");
    let curves = here.read("curves.csv");
    assert_eq!(curves.lines().count(), 41);
    assert!(curves.lines().nth(1).unwrap().starts_with("data/a.csv,T,degC,3,0.0,"));
    here.run(&with(&["-o", "answer.json"])).with(0);
    let answer: Value = serde_json::from_str(&here.read("answer.json")).unwrap();
    assert_eq!((&answer["version"], &answer["converged"]), (&1.into(), &true.into()));
    assert_eq!(answer["trials"][0]["variables"][0]["checked"]["count"], 12);
    assert_eq!(answer["parameters"][0]["unit"], "K/W");
    let done = here.run(&with(&["--evaluations", "2"])).with(1);
    assert!(done.errors.contains("before it was at a minimum"), "{done:?}");
}

#[test]
fn a_preview_says_what_was_understood() {
    let here = here();
    let done = here.run(&["fit", "--preview", "--data", "data/a.csv"]).with(0);
    let expected = "data/a.csv: 3 columns and 40 rows in UTF-8
  separator: `;`
  decimals begin with: `,`
  names: line 1
  units: line 2
  first row: line 3
     column  unit  values
  1  t       min   from 0 to 9.75
";
    assert!(done.output.starts_with(expected), "{}", done.output);
    here.write("b.csv", "t [s];x [m]\n0;1,234\n1;2,345\n");
    let preview = ["fit", "--preview", "--data", "b.csv"];
    let done = here.run(&preview).with(0);
    assert!(done.errors.contains("warning[ambiguous-table]"), "{done:?}");
    assert!(done.errors.contains("choose the decimal: `,` or `.`"), "{done:?}");
    let done = here.run(&[&preview[..], &["--reading", "decimal=,"]].concat()).with(0);
    assert!(done.errors.is_empty() && done.output.contains("from 1.234 to 2.345"), "{done:?}");
    let done = here.run(&[&preview[..], &["--format", "json"]].concat()).with(0);
    let answer: Value = serde_json::from_str(&done.output).unwrap();
    assert_eq!(answer["tables"][0]["questions"][0]["choice"], "decimal");
    here.write("c.csv", "nothing\n");
    let done = here.run(&["fit", "--preview", "--data", "c.csv"]).with(1);
    assert!(done.errors.contains("error[unreadable-table]"), "{done:?}");
}

#[test]
fn mistakes_have_a_reason() {
    let here = here();
    for (arguments, code, part) in [
        (&["fit"][..], 2, "name a model file"),
        (&["fit", "cooling.scape"], 2, "say what to find"),
        (&["fit", "cooling.scape", "--vary", "R"], 2, "name a table"),
        (&["fit", "cooling.scape", "--column", "T = x"], 2, "`--problem`, write them there"),
        (&["fit", "--preview"], 2, "name a table"),
        (&["fit", "--preview", "--data", "none.csv"], 2, "cannot read `none.csv`"),
        (&with(&["--reading", "decimal=;"]), 2, "`decimal` of a table must be"),
        (&with(&["--reading", "decimal"]), 2, "needs CHOICE=VALUE"),
        (&with(&["--confidence", "95"]), 2, "must be below 1"),
        (&with(&["--check", "7 min"]), 2, "is not a span of time"),
        (&with(&["--vary", "Q"]), 1, "unknown-name"),
        (&with(&["--vary", "C = 1 .. 2 kg"]), 1, "unit-mismatch"),
        (&with(&["--check-data", "none.csv"]), 2, "cannot read `none.csv`"),
    ] {
        let done = here.run(arguments).with(code);
        assert!(done.errors.contains(part), "{arguments:?}: {done:?}");
    }
}
