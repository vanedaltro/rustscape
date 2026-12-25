//! Running SPICE netlists.
#![allow(clippy::unwrap_used)]

mod analyses;
mod corpus;
mod devices;
mod dialects;
mod mistakes;
mod parts;
mod semiconductors;
mod subcircuits;
mod verilog;

use std::path::PathBuf;

use rustscape::Diagnostic;
use rustscape::session::{Computed, Error, Netlist, Options, Results, Table};
use rustscape::spice::{self, Analysis};

/// The directory with the original netlists.
fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../rustscape-spice/tests/corpus")
}

fn read(text: &str) -> Netlist {
    let netlist = Netlist::from_text("test.cir", text, &spice::Options::default());
    netlist.unwrap_or_else(|error| panic!("{error}"))
}

/// Runs the only analysis with tighter tolerances than usual.
fn compute(netlist: &Netlist) -> Result<Computed, Error> {
    let analysis = &netlist.analyses()[0];
    let mut options: Options = netlist.options(analysis);
    options.rtol = options.rtol.min(1e-6);
    netlist.run(analysis, &options)
}

/// Computes an analysis with the tolerances that everybody gets. Nothing may
/// need a warning.
#[track_caller]
fn without_warnings(netlist: &Netlist, analysis: &Analysis) -> Computed {
    let options = netlist.options(analysis);
    let run = || -> Result<(Computed, Vec<Diagnostic>), Error> {
        if matches!(analysis, Analysis::Transient { .. }) {
            let mut run = netlist.simulate(analysis, &options)?;
            run.run()?;
            return Ok((Computed::Run(run.results()), run.warnings()));
        }
        Ok((netlist.run(analysis, &options)?, Vec::new()))
    };
    let (computed, mut warnings) = run().unwrap_or_else(|e| panic!("{}: {e}", netlist.title()));
    if let Computed::Table(table) = &computed {
        warnings.extend(table.warnings.iter().cloned());
    }
    warnings.extend(netlist.warnings());
    assert!(warnings.is_empty(), "{}: {warnings:?}", netlist.title());
    computed
}

fn table(text: &str) -> Table {
    match compute(&read(text)).unwrap_or_else(|error| panic!("{error}")) {
        Computed::Table(table) => table,
        _ => panic!("this is a run"),
    }
}

fn run(text: &str) -> Results {
    match compute(&read(text)).unwrap_or_else(|error| panic!("{error}")) {
        Computed::Run(results) => results,
        _ => panic!("this is a table"),
    }
}

/// The only value of a variable in a table.
fn single(table: &Table, name: &str) -> f64 {
    let column = table.column(name).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(column.len(), 1);
    column[0]
}

/// A recorded value at some time.
fn at(results: &Results, name: &str, time: f64) -> f64 {
    let (times, values) = (results.times().unwrap(), results.column(name).unwrap());
    interpolated(times, values, time)
}

fn interpolated(times: &[f64], values: &[f64], time: f64) -> f64 {
    let above = times.partition_point(|own| *own <= time).clamp(1, times.len() - 1);
    let (from, to) = (times[above - 1], times[above]);
    let part = if to > from { (time - from) / (to - from) } else { 0.0 };
    values[above - 1] + part * (values[above] - values[above - 1])
}

#[track_caller]
fn close(found: f64, expected: f64, tolerance: f64) {
    let error = (found - expected).abs();
    assert!(error <= tolerance, "{found} instead of {expected}, off by {error:e}");
}
