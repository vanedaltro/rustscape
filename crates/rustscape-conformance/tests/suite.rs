//! Exercises the whole harness with recorded traces in place of an engine.

use std::path::{Path, PathBuf};

use rustscape_conformance::manifest::Case;
use rustscape_conformance::report::{Report, Status, describe};
use rustscape_conformance::suite::{Runner, load_cases, load_features, run_cases};
use rustscape_conformance::trajectory::Trajectories;

/// Treats a CSV "model" as an already simulated result.
struct TraceRunner;

impl Runner for TraceRunner {
    fn supports(&self, model: &Path) -> bool {
        model.extension().is_some_and(|extension| extension == "csv")
    }

    fn run(&self, case: &Case) -> Result<Trajectories, String> {
        Trajectories::read_csv(&case.directory.join(&case.manifest.model))
    }
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn sample_report() -> Report {
    let features = load_features(&fixtures().join("features.toml")).unwrap();
    let cases = load_cases(&fixtures().join("cases"), &features).unwrap();
    Report::new("test-platform", &features, run_cases(&cases, &[&TraceRunner]))
}

#[test]
fn derives_each_status_from_results() {
    let report = sample_report();
    let status = |id: &str| report.features.iter().find(|f| f.id == id).unwrap().status;
    assert_eq!(status("alpha"), Status::Supported);
    assert_eq!(status("beta"), Status::Partial);
    assert_eq!(status("gamma"), Status::Unsupported);
    assert_eq!(status("delta"), Status::Unverified, "its only case did not run");
    assert_eq!(status("epsilon"), Status::Unverified, "it has no case");
}

#[test]
fn failure_names_signal_time_and_both_values() {
    let report = sample_report();
    let failures: Vec<_> = report.failures().collect();
    assert_eq!(failures.len(), 1);
    let text = describe(&failures[0].outcome);
    for part in ["`x`", "t = 1.5", "expected 3", "got 3.25"] {
        assert!(text.contains(part), "`{part}` missing from: {text}");
    }
}

#[test]
fn report_matches_snapshots() {
    let report = sample_report();
    check_snapshot("report.md", &report.to_markdown());
    check_snapshot("report.json", &report.to_json().unwrap());
}

#[test]
fn unknown_features_are_rejected() {
    let problems = load_cases(&fixtures().join("cases"), &[]).unwrap_err();
    assert!(problems.iter().any(|p| p.contains("ramp-pass") && p.contains("`alpha`")));
}

#[test]
fn published_suite_is_valid() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let features = load_features(&suite.join("features.toml")).unwrap();
    load_cases(&suite.join("cases"), &features).unwrap();
}

/// Set `UPDATE_SNAPSHOTS=1` to rewrite the stored files after a wanted change.
fn check_snapshot(name: &str, actual: &str) {
    let path = fixtures().join("expected").join(name);
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
    }
    let expected = std::fs::read_to_string(&path).unwrap();
    assert_eq!(actual, expected, "{name} changed; see check_snapshot to update it");
}
