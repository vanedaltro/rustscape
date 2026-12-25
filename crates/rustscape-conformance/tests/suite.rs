//! Exercises the whole harness with recorded traces in place of an engine.

use std::path::{Path, PathBuf};

use rustscape_conformance::clauses::{self, Shown};
use rustscape_conformance::engine::{RustModels, TextModels, VerilogModels};
use rustscape_conformance::manifest::{Case, Manifest};
use rustscape_conformance::report::{Report, Status, describe};
use rustscape_conformance::suite::{
    End, Observed, Outcome, Runner, load_cases, load_features, run_cases,
};
use rustscape_conformance::trajectory::Trajectories;
use rustscape_conformance::{digital, mixed};

/// Treats a CSV "model" as an already simulated result.
struct TraceRunner;

impl Runner for TraceRunner {
    fn supports(&self, manifest: &Manifest) -> bool {
        let model = manifest.model.as_ref();
        model.and_then(|path| path.extension()).is_some_and(|extension| extension == "csv")
    }

    fn run(&self, case: &Case) -> Result<Observed, String> {
        let model = case.manifest.model.as_ref().ok_or("there is no trace")?;
        let trace = Trajectories::read_csv(&case.directory.join(model))?;
        Ok(Observed { messages: Vec::new(), end: End::Reached(trace) })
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

/// Everything about the language is refused, unverified or proven by cases, and
/// the list of features is that of the published plan.
#[test]
fn published_suite_passes_and_covers_the_language() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let features = load_features(&suite.join("features.toml")).unwrap();
    let cases = load_cases(&suite.join("cases"), &features).unwrap();
    let results = run_cases(&cases, &[&RustModels, &TextModels, &VerilogModels]);
    let report = Report::new("test", &features, results);
    let failures: Vec<String> = report
        .failures()
        .map(|case| format!("{}: {}", case.name, describe(&case.outcome)))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(report.cases.iter().all(|case| case.outcome != Outcome::NotRun));

    let area = "Simscape language";
    let language: Vec<_> = report.features.iter().filter(|f| f.area == area).collect();
    for feature in &language {
        assert!(feature.cases > 0, "no case for `{}`", feature.title);
    }
    let plan = std::fs::read_to_string(suite.join("../docs/compatibility.md")).unwrap();
    let table = plan.split(&format!("## {area}")).nth(1).unwrap().split("\n## ").next().unwrap();
    let rows = table.lines().filter(|line| line.starts_with('|')).skip(2);
    let rows: Vec<String> =
        rows.map(|row| row.split('|').nth(1).unwrap().trim().replace('`', "")).collect();
    let titles: Vec<&str> = language.iter().map(|feature| feature.title.as_str()).collect();
    assert_eq!(titles, rows);
}

/// Compares the list of clauses and the page with the cases.
fn check_coverage(cases: &[Shown], list: &str, page: &str) {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let list = clauses::load(&suite.join(list)).unwrap();
    let problems = clauses::problems(&list, cases);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    let page = std::fs::read_to_string(suite.join("../docs/language").join(page)).unwrap();
    let page = page.replace("\r\n", "\n");
    let current = clauses::placed(&page, &clauses::table(&list, cases)).unwrap();
    assert!(page == current, "the table is not current; run `just coverage`");
}

/// A case that fails is found by the test above, so one that exists is proof.
#[test]
fn the_coverage_of_the_manual_is_shown_by_cases_and_published() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let features = load_features(&suite.join("features.toml")).unwrap();
    let cases = load_cases(&suite.join("cases"), &features).unwrap();
    let cases: Vec<Shown> = cases.iter().map(Shown::from).collect();
    check_coverage(&cases, "verilog-a.toml", "verilog-a.md");
}

#[test]
fn digital_programs_do_what_the_standard_says() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/digital");
    let cases = digital::load(&suite).unwrap();
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| Some(format!("{}: {}", case.name, case.judge(&suite).err()?)))
        .collect();
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}

#[test]
fn the_coverage_of_digital_verilog_is_shown_by_cases_and_published() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/digital");
    let cases: Vec<Shown> = digital::load(&suite).unwrap().iter().map(Shown::from).collect();
    check_coverage(&cases, "verilog.toml", "verilog.md");
}

#[test]
fn programs_with_both_parts_do_what_the_manual_says() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/mixed");
    let cases = mixed::load(&suite).unwrap();
    let failed: Vec<String> = cases
        .iter()
        .filter_map(|case| Some(format!("{}: {}", case.name, case.judge(&suite).err()?)))
        .collect();
    assert!(failed.is_empty(), "{}", failed.join("\n\n"));
}

#[test]
fn the_coverage_of_mixed_signals_is_shown_by_cases_and_published() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/mixed");
    let cases: Vec<Shown> = mixed::load(&suite).unwrap().iter().map(Shown::from).collect();
    check_coverage(&cases, "verilog-ams.toml", "mixed-signal.md");
}

#[test]
fn text_models_are_judged_by_values_messages_and_end() {
    let suite = fixtures().join("text");
    let features = load_features(&suite.join("features.toml")).unwrap();
    let cases = load_cases(&suite.join("cases"), &features).unwrap();
    let results = run_cases(&cases, &[&TextModels]);
    let expected = [
        ("builds-after-all", "although an error is expected"),
        ("does-not-stop", "there was no error, although one is expected"),
        ("not-built", "m.ssc:9:"),
        ("other-signal", "no signal `y`, only x"),
        ("passes", "passed"),
        ("stops-as-expected", "passed"),
        ("stops-at-another-time", "`end of the run` at t = 2.5: expected 2.5, got 1.99999"),
        ("stops-early", "too large"),
        ("unexpected-note", "unexpected `no-effect`"),
    ];
    assert_eq!(results.len(), expected.len());
    for (result, (name, part)) in results.iter().zip(expected) {
        let text = describe(&result.outcome);
        assert!(result.name == name && text.contains(part), "{}: {text}", result.name);
        assert_eq!(matches!(result.outcome, Outcome::Passed { .. }), part == "passed");
    }
}

/// Continuous integration and releases rely on this.
#[test]
fn the_command_fails_if_a_case_fails() {
    let output = Path::new(env!("CARGO_TARGET_TMPDIR")).join("failing");
    let command = std::process::Command::new(env!("CARGO_BIN_EXE_rustscape-conformance"))
        .args([fixtures().join("text"), output.clone()])
        .output()
        .unwrap();
    assert_eq!(command.status.code(), Some(1));
    let text = String::from_utf8(command.stdout).unwrap();
    assert!(text.contains("stops-early: error") && text.contains("9 cases, 7 failing"), "{text}");
    let report = std::fs::read_to_string(output.join("report.md")).unwrap();
    assert!(report.contains("| partial | 2/9 |"), "{report}");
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
