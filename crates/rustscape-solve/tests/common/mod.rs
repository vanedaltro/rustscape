//! Shared helpers for tests of the simulator.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

use std::sync::Arc;

use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{ComponentBuilder, Diagnostic, Library, Model};
use rustscape_solve::{Settings, Simulator};

#[path = "../../../rustscape-ir/tests/common/mod.rs"]
pub mod parts;

/// A model made of one component.
pub fn single(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> Model {
    let mut library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "Test");
    define(&mut builder).unwrap();
    let component = builder.finish().unwrap();
    let id = library.add(component);
    library.flatten(id).unwrap()
}

pub fn compiled(model: &Model) -> Arc<CompiledModel> {
    Arc::new(compile(model, &Options::default()).unwrap())
}

pub fn simulator(model: &Model, settings: Settings) -> Simulator {
    Simulator::new(compiled(model), settings).unwrap()
}

pub fn tight(relative_tolerance: f64) -> Settings {
    Settings { relative_tolerance, absolute_tolerance: relative_tolerance, ..Settings::default() }
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}
