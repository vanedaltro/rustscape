//! Tests that stand beside models, which a build with the feature `tests` runs.
//!
//! The page gives all files of a project at once: models, files such as
//! `motor.test.toml`, and stored curves. Then it asks for one run after the other, so
//! that it can show how far they are, and ends the engine to end a run. Every answer has
//! the lines of `rustscape test`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rustscape::Diagnostic;
use rustscape::analysis::Stop;
use rustscape::session::{
    Channel, FileReport, Outcome, TestBench, TestCheck, TestCurve, TestFiles, TestRun,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editor::Files;
use crate::engine::Engine;
use crate::reply;

/// The most points of a curve in an answer. No window has so many beside each other.
const POINTS: usize = 4000;

/// What the page can do with tests.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Act {
    /// Takes the files of a project. The answer has the tests of each file, in the order
    /// of `rustscape test`.
    Open,
    /// Runs a test.
    Run,
    /// Runs a test and gives the file with its stored curves a new `content`, or none if
    /// that is not needed. The page writes it.
    Update,
    /// Runs a test once more and gives the curve that the check at a place is about.
    Curve,
    /// Writes a first file with a test for a component, which the model passes as it is.
    /// The answer has its `text`.
    First,
    /// Forgets the files.
    Drop,
}

/// A request about tests. As that of a question about a run, it is no enum with fields.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    act: Act,
    /// All files by their paths, for [`Act::Open`] and [`Act::First`].
    #[serde(default)]
    files: Files,
    /// The path of a file with tests.
    #[serde(default)]
    path: String,
    /// The number of the test in it, and that of the case.
    #[serde(default)]
    test: usize,
    case: Option<usize>,
    /// The line and the column of a check.
    #[serde(default)]
    place: (u32, u32),
    /// For [`Act::First`]: the full name of the component, when its runs end, and the
    /// variables that somebody looks at.
    #[serde(default)]
    component: String,
    #[serde(default)]
    stop: String,
    #[serde(default)]
    names: Vec<String>,
}

/// The files of a project with tests.
#[derive(Debug)]
pub struct Testing {
    files: TestFiles,
    /// The file whose tests ran last. Its models are read already, and those of all files
    /// would need too much memory.
    bench: Option<(String, TestBench)>,
    /// Ends runs from outside.
    stop: Stop,
}

fn invalid(text: &str) -> rustscape::session::Error {
    Diagnostic::error("invalid-request", text).into()
}

/// Whether a file has tests.
fn has_tests(path: &str) -> bool {
    path.ends_with(".test.toml")
}

impl Testing {
    /// What the page has to know of a file before a test runs.
    fn listed(&self, path: &str) -> Value {
        let mut report = FileReport::default();
        report.path = path.into();
        let bench = match TestBench::open(path, self.files.clone()) {
            Ok(bench) => bench,
            Err(error) => {
                report.messages = error.messages().to_vec();
                return json!({
                    "path": path,
                    "tests": [],
                    "messages": reply::messages(error.messages()),
                    "text": report.to_text()
                });
            }
        };
        let tests = bench.tests().tests.iter().enumerate().map(|(number, own)| {
            let stored = |case| bench.stored_in(number, case).as_deref().map(shown);
            let cases = own.cases.iter().enumerate();
            let cases =
                cases.map(|(at, own)| json!({"name": own.name, "stored": stored(Some(at))}));
            json!({
                "name": own.name,
                "line": own.line,
                "column": own.column,
                "cases": cases.collect::<Vec<_>>(),
                "stored": own.cases.is_empty().then(|| stored(None))
            })
        });
        let tests: Vec<Value> = tests.collect();
        report.unused = bench.unused();
        json!({"path": path, "tests": tests, "messages": [], "text": report.to_text()})
    }

    /// The file with the tests, if there is such a test and such a case.
    fn bench(&mut self, path: &str, test: usize, case: Option<usize>) -> Outcome<&TestBench> {
        if self.bench.as_ref().is_none_or(|own| own.0 != path) {
            // Its memory is needed for the next one.
            self.bench = None;
            self.bench = Some((path.to_owned(), TestBench::open(path, self.files.clone())?));
        }
        let known = |own: &&TestBench| {
            let test = own.tests().tests.get(test);
            test.is_some_and(|own| case.map_or(own.cases.is_empty(), |at| at < own.cases.len()))
        };
        let own = self.bench.as_ref().map(|own| &own.1).filter(known);
        own.ok_or_else(|| invalid("there is no such test"))
    }
}

/// A path as the page writes it.
fn shown(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn check(own: &TestCheck) -> Value {
    json!({
        "kind": own.kind.name(),
        "text": own.text,
        "line": own.line,
        "column": own.column,
        "status": own.status.name(),
        "lower": own.lower,
        "upper": own.upper,
        "value": own.value,
        "time": own.time,
        "message": own.message
    })
}

/// How a test ended, with its lines in the report of the command line.
fn ended(path: &str, run: TestRun) -> Value {
    let mut answer = json!({
        "ok": true,
        "status": run.status.name(),
        "checks": run.checks.iter().map(check).collect::<Vec<_>>(),
        "messages": reply::messages(&run.messages)
    });
    let mut report = FileReport::default();
    report.path = path.into();
    report.runs.push(run);
    answer["text"] = report.to_text().into();
    answer
}

/// A curve with fewer points that looks the same: of each short stretch the ends, the
/// smallest and the largest value.
fn thinned(times: &[f64], values: &[f64]) -> (Vec<f64>, Vec<f64>) {
    if times.len() <= POINTS {
        return (times.to_vec(), values.to_vec());
    }
    let length = times.len().div_ceil(POINTS / 4);
    let mut rows = Vec::with_capacity(POINTS + 4);
    for first in (0..times.len()).step_by(length) {
        let last = (first + length).min(times.len()) - 1;
        let (mut low, mut high) = (first, first);
        for row in first..=last {
            low = if values[row] < values[low] { row } else { low };
            high = if values[row] > values[high] { row } else { high };
        }
        let mut own = [first, low, high, last];
        own.sort_unstable();
        rows.extend(own);
    }
    rows.dedup();
    let of = |all: &[f64]| rows.iter().map(|row| all[*row]).collect();
    (of(times), of(values))
}

/// A curve for a picture. Numbers that are not finite have no form in JSON and become
/// nothing.
fn curve(own: &TestCurve) -> Value {
    let points = |times: &[f64], values: &[f64]| {
        let (times, values) = thinned(times, values);
        json!({"times": times, "values": values})
    };
    let deviation = |own: &rustscape::session::Deviation| [own.time, own.stored, own.value];
    json!({
        "ok": true,
        "check": check(&own.check),
        "unit": own.unit,
        "axis": own.axis.name(),
        "level": own.level,
        "limits": own.limits,
        "point": own.point,
        "run": points(&own.times, &own.values),
        "stored": own.stored.as_ref().map(|own| points(&own.times, &own.values)),
        "near": own.stored.as_ref().map(|own| (own.near, own.near_time)),
        "first": own.check.first.as_ref().map(deviation),
        "largest": own.check.largest.as_ref().map(deviation)
    })
}

/// A number with two digits that is above another one by about a tenth.
fn above(value: f64) -> f64 {
    let own = if value == 0.0 { 1.0 } else { value + 0.1 * value.abs() };
    format!("{own:.1e}").parse().unwrap_or(own)
}

/// A file with one test, whose limits are these.
fn written(component: &str, stop: &str, limits: &[String]) -> String {
    let word = |own: &str| Value::from(own).to_string();
    let limits: Vec<String> = limits.iter().map(|own| format!("  {},\n", word(own))).collect();
    format!(
        "component = {}\nstop = {}\n\n[[test]]\nname = \"stays in its limits\"\nlimits = [\n{}]\n",
        word(component),
        word(stop),
        limits.concat()
    )
}

/// The first test of a model. Its limits are a little above what comes now.
fn first(files: &TestFiles, component: &str, stop: &str, names: &[String]) -> Outcome<Value> {
    const PATH: &str = "first.test.toml";
    let open = |limits: &[String]| {
        let mut files = files.clone();
        files.insert(PATH, written(component, stop, limits));
        TestBench::open(PATH, files)
    };
    let known = open(&["max(x) <= 0".to_owned()])?.variables(0)?;
    let is_wanted = |own: &&Channel| names.contains(&own.name);
    let mut wanted: Vec<&Channel> = known.iter().filter(is_wanted).take(2).collect();
    if wanted.is_empty() {
        // Nobody thinks of a derivative first.
        wanted = known.iter().filter(|own| !own.name.starts_with("der(")).take(5).collect();
    }
    let limit = |own: &Channel, value: f64| {
        let unit = if own.unit == "1" { String::new() } else { format!(" {}", own.unit) };
        format!("max({}) <= {value}{unit}", own.name)
    };
    let limits: Vec<String> = wanted.iter().map(|own| limit(own, 0.0)).collect();
    let run = open(&limits)?.run(0, None, &Stop::default());
    let run = run.ok_or_else(|| invalid("the test was stopped"))?;
    let found = wanted.iter().zip(&run.checks);
    let found = found.filter_map(|(own, check)| Some(limit(own, above(check.value?))));
    let limits: Vec<String> = found.take(2).collect();
    if limits.is_empty() {
        let none = || invalid("the model has no variable for a first limit");
        return Err(if run.messages.is_empty() { none() } else { run.messages.into() });
    }
    Ok(json!({"ok": true, "text": written(component, stop, &limits)}))
}

impl Engine {
    /// Ends tests from another thread, also in the middle of one, for as long as this
    /// engine lives. A page ends the whole engine instead.
    pub fn end_of_tests(&mut self) -> impl Fn() + Send + 'static {
        let stop = self.stop.get_or_insert_default().clone();
        move || stop.stop()
    }

    pub(crate) fn tests(&mut self, action: Action) -> Outcome<Value> {
        let Action { act, files, path, test, case, place, component, stop, names } = action;
        if matches!(act, Act::Open | Act::First) {
            // The memory of the last ones is needed.
            self.testing = None;
            let mut own = TestFiles::in_memory(self.library(&files));
            let paths: BTreeMap<PathBuf, &String> =
                files.keys().filter(|own| has_tests(own)).map(|own| (own.into(), own)).collect();
            for (path, text) in &files {
                own.insert(path, text);
            }
            if matches!(act, Act::First) {
                return first(&own, &component, &stop, &names);
            }
            let own =
                Testing { files: own, bench: None, stop: self.stop.clone().unwrap_or_default() };
            let listed: Vec<Value> = paths.values().map(|path| own.listed(path)).collect();
            self.testing = Some(own);
            return Ok(json!({"ok": true, "files": listed}));
        }
        if matches!(act, Act::Drop) {
            self.testing = None;
            return Ok(json!({"ok": true}));
        }
        let Some(own) = &mut self.testing else {
            return Err(invalid("no tests were opened yet"));
        };
        let stop = own.stop.clone();
        let bench = own.bench(&path, test, case)?;
        let stopped = || invalid("the test was stopped");
        match act {
            Act::Curve => {
                let own = bench.curve(test, case, place, &stop)?;
                own.as_ref().map(curve).ok_or_else(stopped)
            }
            Act::Update => {
                let (run, written) = bench.update(test, case, &stop).ok_or_else(stopped)?;
                let mut answer = ended(&path, run);
                if let Some((path, content)) = written {
                    answer["path"] = shown(&path).into();
                    answer["content"] = content.into();
                }
                Ok(answer)
            }
            _ => Ok(ended(&path, bench.run(test, case, &stop).ok_or_else(stopped)?)),
        }
    }
}
