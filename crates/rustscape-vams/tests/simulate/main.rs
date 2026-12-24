//! Programs that are simulated. The expected values come from closed forms.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

mod analyses;
mod devices;
mod events;
mod extremes;
mod networks;
mod operators;
mod program;
mod tasks;

use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{Diagnostic, Model};
use rustscape_solve::{Settings, Simulator, Start};
use rustscape_vams::Project;

const HEAD: &str = "`include \"disciplines.vams\"\n`include \"constants.vams\"\n";

pub fn project(text: &str) -> Project {
    Project::new().source("test.va", format!("{HEAD}{text}"))
}

fn show(list: &[Diagnostic]) -> String {
    list.iter().map(|one| format!("{one}\n")).collect()
}

pub fn model(text: &str, overrides: &[(&str, &str)]) -> Model {
    project(text).model("top", overrides).unwrap_or_else(|list| panic!("{}", show(&list)))
}

/// The errors of a program that cannot be built.
pub fn errors(text: &str) -> Vec<Diagnostic> {
    project(text).model("top", &[]).err().unwrap_or_default()
}

/// A program, started from rest.
pub fn started(text: &str) -> Simulator {
    ready(&model(text, &[]))
}

pub fn ready(model: &Model) -> Simulator {
    let compiled =
        compile(model, &Options::default()).unwrap_or_else(|list| panic!("{}", show(&list)));
    let settings = Settings { relative_tolerance: 1e-7, ..Settings::default() };
    let mut run = Simulator::new(Arc::new(compiled), settings).unwrap();
    run.start(&Start::Steady).unwrap_or_else(|error| panic!("{}", show(&error)));
    run
}

#[track_caller]
pub fn close(run: &Simulator, name: &str, expected: f64, within: f64) {
    let value = run.value(name).unwrap_or_else(|| {
        let names: Vec<_> = run.model().model().variables.iter().map(|v| &v.name).collect();
        panic!("no `{name}` in {names:?}")
    });
    assert!((value - expected).abs() <= within, "{name} = {value}, not {expected}");
}
