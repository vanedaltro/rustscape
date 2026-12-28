//! `rustscape test`: runs the tests that stand beside models.

use std::path::PathBuf;

use rustscape::session::{TestOptions, TestReport, TestStatus, run_tests};

use crate::arguments::{Arguments, Command, Flag};
use crate::report::print;
use crate::{Outcome, Verdict, faults, refuse};

pub const COMMAND: Command = Command {
    name: "test",
    summary: "Run the tests that stand beside models.",
    usage: "[PATH ...] [OPTION ...]",
    flags: &[
        Flag::list(
            "--name",
            "TEXT",
            "only tests with this text in their name `FILE: TEST / CASE`; can be given\n\
             several times",
        ),
        Flag::switch("--list", "show the names of the tests without running them"),
        Flag::switch("--update", "store the curves that are missing or that a run has left"),
        Flag::with("--threads", "NUMBER", "how many tests at the same time (default: all cores)"),
        Flag::with("--format", "text|json", "how to show the results (default: text)"),
        Flag::with("--junit", "FILE", "also write the results as JUnit XML, for services"),
        Flag::switch("--github", "also write notes that GitHub shows at the lines of the tests"),
    ],
    notes: "\
Each PATH is a file such as `motor.test.toml`, or a directory in which these are
searched; without a path, it is the current directory. A file has the tests of the
model beside it:

  stop = \"2 s\"

  [[test]]
  name = \"warm-up\"
  cases = [\"light: load = 1 N*m\", \"heavy: load = 5 N*m\"]
  limits = [\"max(winding.T) <= 80 degC\"]
  curves = [\"motor.w within 0.1 rad/s and 1 ms\"]

The report does not depend on the number of threads. The exit code is 0 if all tests
passed, 1 if one failed, 3 if none failed but one could not run, and 2 if there is no
test. docs/model-tests.md describes the files, docs/command-line.md the JSON.

examples:
  rustscape test
  rustscape test models/motor.test.toml --name heavy
  rustscape test --github --junit results.xml
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => return refuse(format!("`--format` is `text` or `json`, not `{other}`")),
    };
    let (list, github) = (arguments.has("--list"), arguments.has("--github"));
    let junit = arguments.raw("--junit").map(PathBuf::from);
    if json && github {
        return refuse("`--github` writes notes between lines of text, which are no JSON");
    }
    if list && (json || github || junit.is_some() || arguments.has("--update")) {
        return refuse("`--list` runs no tests, so it has no results");
    }
    let mut paths: Vec<PathBuf> = arguments.free.iter().map(PathBuf::from).collect();
    if paths.is_empty() {
        paths.push(PathBuf::from("."));
    }
    let names = arguments.texts("--name")?.into_iter().map(ToOwned::to_owned).collect();
    let mut options =
        TestOptions { names, update: arguments.has("--update"), list, ..TestOptions::default() };
    options.runs.threads = faults::threads(arguments)?;
    let report = run_tests(&paths, &options)?;
    if let Some(path) = junit
        && let Err(problem) = std::fs::write(&path, report.to_junit())
    {
        return refuse(format!("cannot write `{}`: {problem}", path.display()));
    }
    if list {
        print(&report.to_list())?;
    } else if json {
        print(&report.to_json())?;
    } else if github {
        print(&with_notes(&report)?)?;
    } else {
        print(&report.to_text())?;
    }
    Ok(match report.status() {
        TestStatus::Passed => Verdict::Good,
        TestStatus::Failed => Verdict::Bad,
        _ => Verdict::Broken,
    })
}

/// The lines for people, which GitHub must not take for commands, and the notes.
fn with_notes(report: &TestReport) -> Outcome<String> {
    let mut secret = [0_u8; 16];
    if let Err(problem) = getrandom::fill(&mut secret) {
        return refuse(format!("the system has no random numbers: {problem}"));
    }
    let token = format!("{:032x}", u128::from_be_bytes(secret));
    let (begin, end) = TestReport::github_pause(&token);
    let root = std::env::var_os("GITHUB_WORKSPACE").map_or_else(|| ".".into(), PathBuf::from);
    Ok(format!("{begin}{}{end}{}", report.to_text(), report.to_github(&root)))
}
