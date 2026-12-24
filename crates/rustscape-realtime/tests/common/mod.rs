//! Models and helpers shared by the tests.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

use std::sync::Arc;

use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::Diagnostic;
use rustscape_lang::model::Project;
use rustscape_realtime::{
    Initial, Settings, SplitPlan, SplitSettings, Stepper, prepare, prepare_split,
};

/// The component in a text.
pub fn model(text: &str) -> Arc<CompiledModel> {
    adjustable(text, &[])
}

/// The same with parameters that can be changed while it runs.
pub fn adjustable(text: &str, parameters: &[&str]) -> Arc<CompiledModel> {
    let line = text.lines().find(|line| line.trim().starts_with("component ")).unwrap();
    let name = line.split_whitespace().nth(1).unwrap();
    let project = Project::new().source(format!("{name}.scape"), text);
    let model = project.model(name, &[]).unwrap_or_else(|e| panic!("{}", self::text(&e)));
    let options = Options {
        adjustable: parameters.iter().map(ToString::to_string).collect(),
        ..Options::default()
    };
    Arc::new(compile(&model, &options).unwrap_or_else(|e| panic!("{}", self::text(&e))))
}

/// Whether the tests run in parts; see `in_parts.rs`.
pub fn in_parts() -> bool {
    module_path!().starts_with("in_parts")
}

pub fn stepper(model: &Arc<CompiledModel>, settings: &Settings) -> Stepper {
    if in_parts() {
        return Stepper::split(split(model, settings, &SplitSettings::default()));
    }
    let plan = prepare(model, settings, &Initial::default());
    Stepper::new(Arc::new(plan.unwrap_or_else(|errors| panic!("{}", text(&errors)))))
}

pub fn split(
    model: &Arc<CompiledModel>,
    settings: &Settings,
    split: &SplitSettings,
) -> Arc<SplitPlan> {
    let plan = prepare_split(model, settings, &Initial::default(), split);
    Arc::new(plan.unwrap_or_else(|errors| panic!("{}", text(&errors))))
}

/// Settings of the variable-step solver for reference results.
pub fn tight(tolerance: f64) -> rustscape_solve::Settings {
    rustscape_solve::Settings {
        relative_tolerance: tolerance,
        absolute_tolerance: tolerance,
        conserve_impulses: true,
        ..rustscape_solve::Settings::default()
    }
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

#[track_caller]
pub fn close(actual: f64, expected: f64, tolerance: f64) {
    let error = (actual - expected).abs();
    assert!(error <= tolerance, "{actual} instead of {expected}, off by {error:e}");
}
