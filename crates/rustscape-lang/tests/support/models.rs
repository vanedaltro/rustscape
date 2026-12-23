//! Helpers for tests that build models from text.

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Model, Severity};
use rustscape_lang::model::Project;
use rustscape_solve::{Settings, Simulator, Start};

/// A project from paths and texts.
pub fn project(files: &[(&str, &str)]) -> Project {
    files.iter().fold(Project::new(), |project, (path, text)| project.source(*path, *text))
}

pub fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Builds the first component of `files` that has the name `name`.
#[track_caller]
pub fn model_of(files: &[(&str, &str)], name: &str, overrides: &[(&str, &str)]) -> Model {
    match project(files).model(name, overrides) {
        Ok(model) => model,
        Err(errors) => panic!("{}", text(&errors)),
    }
}

/// A component `m` with the given sections.
pub fn component(sections: &str) -> String {
    format!("component m\n{sections}\nend\n")
}

/// Builds a component from its sections.
#[track_caller]
pub fn model(sections: &str) -> Model {
    let text = component(sections);
    model_of(&[("m.scape", &text)], "m", &[])
}

/// The errors of a component given by its sections, as `code: message`.
pub fn errors(sections: &str) -> Vec<String> {
    let text = component(sections);
    errors_of(&[("m.scape", &text)], "m", &[])
}

pub fn errors_of(files: &[(&str, &str)], name: &str, overrides: &[(&str, &str)]) -> Vec<String> {
    match project(files).model(name, overrides) {
        Ok(_) => Vec::new(),
        Err(errors) => errors.iter().filter(|e| e.severity == Severity::Error).map(brief).collect(),
    }
}

pub fn brief(message: &Diagnostic) -> String {
    format!("{}: {}", message.code.as_deref().unwrap_or("?"), message.message)
}

/// Checks that a component has exactly one error with this code, and returns
/// the whole message.
#[track_caller]
pub fn error(code: &str, sections: &str) -> String {
    let text = component(sections);
    error_of(code, &[("m.scape", &text)], "m", &[])
}

#[track_caller]
pub fn error_of(
    code: &str,
    files: &[(&str, &str)],
    name: &str,
    overrides: &[(&str, &str)],
) -> String {
    let Err(errors) = project(files).model(name, overrides) else {
        panic!("expected an error with code `{code}`");
    };
    let all = text(&errors);
    let errors: Vec<_> = errors.iter().filter(|e| e.severity == Severity::Error).collect();
    assert_eq!(errors.len(), 1, "{all}");
    assert_eq!(errors[0].code.as_deref(), Some(code), "{all}");
    assert!(!errors[0].labels.is_empty() || errors[0].help.is_some(), "no place: {all}");
    errors[0].to_string()
}

pub fn simulator(model: &Model, settings: Settings) -> Simulator {
    let compiled = compile(model, &Options::default()).unwrap_or_else(|e| panic!("{}", text(&e)));
    Simulator::new(Arc::new(compiled), settings).unwrap_or_else(|e| panic!("{}", text(&e)))
}

pub fn precise() -> Settings {
    Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-9, ..Settings::default() }
}

/// A simulator at the start, with all variables solved for.
#[track_caller]
pub fn started(model: &Model) -> Simulator {
    let mut simulator = simulator(model, precise());
    simulator.start(&Start::default()).unwrap_or_else(|e| panic!("{}", text(&e)));
    simulator
}

/// Values of variables, in SI units, after running a model from its start.
#[track_caller]
pub fn values(model: &Model, time: f64, names: &[&str]) -> Vec<f64> {
    let mut simulator = started(model);
    if time > 0.0 {
        simulator.advance(time).unwrap_or_else(|e| panic!("{}", text(&e)));
    }
    let value =
        |name: &&str| simulator.value(name).unwrap_or_else(|| panic!("no variable `{name}`"));
    names.iter().map(value).collect()
}

/// The start value of `y` in a component with `sections` that define it.
#[track_caller]
pub fn value_at(sections: &str, time: f64) -> f64 {
    values(&model(sections), time, &["y"])[0]
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}

/// Runs a model with narrow tolerances.
#[track_caller]
pub fn run(model: &Model, until: f64) -> Simulator {
    let mut run = started(model);
    run.advance(until).unwrap_or_else(|e| panic!("{}", text(&e)));
    run
}

/// Why a run stops before `until`.
#[track_caller]
pub fn failure(model: &Model, until: f64) -> String {
    let mut run = simulator(model, Settings::default());
    match run.advance(until) {
        Ok(_) => panic!("the run did not fail"),
        Err(errors) => text(&errors),
    }
}

/// Times and new values at which a recorded variable changes.
pub fn changes(run: &Simulator, name: &str) -> Vec<(f64, f64)> {
    let trace = run.trace();
    let values = trace.get(name).unwrap_or_else(|| panic!("no variable `{name}`"));
    let changed = (1..values.len()).filter(|k| values[*k] != values[k - 1]);
    changed.map(|k| (trace.times[k], values[k])).collect()
}
