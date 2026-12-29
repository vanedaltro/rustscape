//! The package `packs/marine`: generators, hydraulics and control against closed
//! forms, a separate integration and the balance of all energies, on a body of its
//! own, on one that the coefficients of a file describe, and on mechanisms.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../pack_bench/mod.rs"]
mod bench;
mod by_hand;
mod control;
mod converter;
mod energy;
mod generators;
mod hydraulics;
mod latching;
mod limits;
mod others;
mod tuning;

use std::f64::consts::PI;
use std::path::PathBuf;

use rustscape::session::{CompileOptions, Options, Project, Simulation};

/// The package and those that it needs.
const PACKS: &str = "marine electrical fluid_power";

/// Frequency of a wave with a period of 8 s.
const W: f64 = 2.0 * PI / 8.0;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A model with the packages.
fn with_packages(mut project: Project) -> Project {
    for name in PACKS.split_whitespace() {
        project.add_library(root().join("packs").join(name).join("models")).unwrap();
    }
    project
}

/// A component `trial` with these parts and connections. Names without a package that
/// begin with a letter and a point are short for others.
fn trial(sections: &str) -> Project {
    let sections = sections
        .replace("MT.", "foundation.mechanical.translational.")
        .replace("MR.", "foundation.mechanical.rotational.")
        .replace("MS.", "foundation.mechanical.sources.")
        .replace("EE.", "foundation.electrical.elements.")
        .replace("ES.", "foundation.electrical.sources.")
        .replace("SS.", "foundation.signal.sources.")
        .replace("M.", "marine.");
    let text = format!("component trial\n{sections}\nend\n");
    with_packages(Project::from_text("trial.scape", &text))
}

fn fine(stop: f64) -> Options {
    Options { rtol: 1e-8, atol: 1e-10, energy: true, ..Options::until(stop) }
}

/// Runs the first component of a project to the end, with accounts of energy.
#[track_caller]
fn run_with(project: &Project, component: &str, options: &Options) -> Simulation {
    let model = project.model(Some(component), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap_or_else(|e| panic!("{e}"));
    let mut run = model.simulate(options).unwrap_or_else(|error| panic!("{error}"));
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

#[track_caller]
fn run(sections: &str, options: &Options) -> Simulation {
    run_with(&trial(sections), "trial", options)
}

/// A value at the end.
#[track_caller]
fn value(run: &Simulation, name: &str) -> f64 {
    run.value(name, None).unwrap_or_else(|error| panic!("{error}"))
}

/// Compares with a tolerance relative to what is expected.
#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = (actual - expected).abs();
    assert!(error <= share * expected.abs(), "{actual} instead of {expected}");
}

/// Checks that nothing is missing, that all parts are understood, and that no part except
/// `givers` gives energy. The body that `rustscape waves write` makes has no account of its
/// own: what it gives is the rest, and only the parts beside it can be checked.
#[track_caller]
fn audit(run: &Simulation, givers: &[&str]) {
    let report = run.energy().unwrap();
    assert!(report.left_out.is_empty(), "{report}");
    let most = report.accounts.iter().map(|own| own.exchanged).fold(0.0, f64::max);
    for own in &report.accounts {
        assert!(own.resolved || own.component == "body", "`{}`\n{report}", own.component);
        let source = own.supplied > 1e-6 * most;
        assert!(!source || givers.contains(&own.component.as_str()), "{}\n{report}", own.component);
        assert!(own.mismatch.unwrap_or(0.0) <= 1e-4 * most, "{}\n{report}", own.component);
    }
    if report.accounts.iter().any(|own| !own.resolved) {
        return;
    }
    assert!(most > 0.0 && report.imbalance().abs() < 1e-6 * most, "{report}");
}

/// Energy that parts whose names begin with `part` have stored since the start.
#[track_caller]
fn stored(run: &Simulation, part: &str) -> f64 {
    let report = run.energy().unwrap();
    let own = report.accounts.iter().filter(|own| own.component.starts_with(part));
    own.map(|own| own.stored).sum()
}
