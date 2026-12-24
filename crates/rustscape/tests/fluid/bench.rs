//! Runs networks of fluids and closes their accounts.

use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{FluidMeter, FluidReport};
use rustscape::solver::{Settings, Simulator};

pub fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// A simulator of a component `bench` with these sections. `files` are further
/// definitions with their paths.
pub fn try_run(files: &[(&str, &str)], sections: &str) -> Result<Simulator, String> {
    try_run_within(1e-9, 1e-11, files, sections)
}

/// The same with a relative and an absolute tolerance.
pub fn try_run_within(
    relative_tolerance: f64,
    absolute_tolerance: f64,
    files: &[(&str, &str)],
    sections: &str,
) -> Result<Simulator, String> {
    let mut project =
        Project::new().source("bench.scape", format!("component bench\n{sections}\nend\n"));
    for (path, file) in files {
        project = project.source(*path, *file);
    }
    let model = project.model("bench", &[]).map_err(|errors| text(&errors))?;
    let model = compile(&model, &Options::default()).map_err(|errors| text(&errors))?;
    let settings = Settings { relative_tolerance, absolute_tolerance, ..Settings::default() };
    Simulator::new(Arc::new(model), settings).map_err(|errors| text(&errors))
}

#[track_caller]
pub fn run(files: &[(&str, &str)], sections: &str) -> Simulator {
    try_run(files, sections).unwrap_or_else(|errors| panic!("{errors}"))
}

#[track_caller]
pub fn advance(run: &mut Simulator, time: f64) {
    run.advance(time).unwrap_or_else(|errors| panic!("{}", text(&errors)));
}

/// Checks that nothing but the sources creates or destroys anything, and that
/// the flows of each quantity close at the junctions.
#[track_caller]
pub fn closes(meter: &FluidMeter, run: &Simulator, sources: &[&str], share: f64) -> FluidReport {
    let report = meter.report(run).unwrap();
    assert!(report.open(sources, share).is_empty(), "{report}");
    for account in &report.accounts {
        let sum = report.at_junctions(&account.quantity);
        assert!(sum.abs() <= share * account.exchanged, "junctions: {sum:e}\n{report}");
    }
    assert!(report.accounts.iter().all(|account| account.exchanged > 0.0), "{report}");
    report
}

#[track_caller]
pub fn close(found: f64, expected: f64, tolerance: f64) {
    let error = (found / expected - 1.0).abs();
    assert!(error <= tolerance, "{found} instead of {expected}, relative error {error:e}");
}
