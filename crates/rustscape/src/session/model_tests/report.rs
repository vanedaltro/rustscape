//! What tests found, for people and for programs.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::{readable, severity};
use super::curve::Deviation;
use super::file::{ModelTest, TestText};
use crate::{Diagnostic, Origin, Severity};

/// How a test ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum TestStatus {
    /// Everything is as wanted.
    #[default]
    Passed,
    /// The model does something else than wanted.
    Failed,
    /// The test could not run, for example because a name in it is misspelt or the
    /// model has a mistake.
    Broken,
}

impl TestStatus {
    /// `passed`, `failed` or `broken`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Broken => "broken",
        }
    }

    /// Whether everything is as wanted.
    #[must_use]
    pub const fn is_good(self) -> bool {
        matches!(self, Self::Passed)
    }
}

/// What a test looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CheckKind {
    /// A measure of the run and its limit.
    Limit,
    /// A variable and its stored curve.
    Curve,
    /// An error that must happen.
    Error,
}

impl CheckKind {
    /// `limit`, `curve` or `error`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Limit => "limit",
            Self::Curve => "curve",
            Self::Error => "error",
        }
    }
}

/// One thing that a test wanted, and what came. Values are in
/// [`unit`](Self::unit), and times in seconds.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TestCheck {
    /// What it looks at.
    pub kind: CheckKind,
    /// The text of the file, such as `max(T) <= 80 degC`.
    pub text: String,
    /// The line of this text.
    pub line: u32,
    /// The column of this text.
    pub column: u32,
    /// Whether it is as wanted.
    pub status: TestStatus,
    /// The variable or parameter, or nothing for an error.
    pub variable: String,
    /// The unit of all values.
    pub unit: String,
    /// The lower limit.
    pub lower: Option<f64>,
    /// The upper limit.
    pub upper: Option<f64>,
    /// What came: the measure, or the value where the run first left the stored
    /// curve. There is none for a time that never came.
    pub value: Option<f64>,
    /// When it came, for an extreme, a curve or an error in a run.
    pub time: Option<f64>,
    /// Where the run first was too far from the stored curve.
    pub first: Option<Deviation>,
    /// Where it was farthest from it.
    pub largest: Option<Deviation>,
    /// The times at which the stored curve and the run end, if they differ.
    pub ends: Option<(f64, f64)>,
    /// Whether the curve was stored in this run instead of compared.
    pub updated: bool,
    /// What was wanted, what came and when, in words.
    pub message: String,
}

impl TestCheck {
    pub(super) fn new(kind: CheckKind, place: &TestText) -> Self {
        Self {
            kind,
            text: place.text.clone(),
            line: place.line,
            column: place.column,
            status: TestStatus::Passed,
            variable: String::new(),
            unit: String::new(),
            lower: None,
            upper: None,
            value: None,
            time: None,
            first: None,
            largest: None,
            ends: None,
            updated: false,
            message: String::new(),
        }
    }
}

/// One run of a test: in one of its cases, or the only one.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct TestRun {
    /// The name of the test.
    pub test: String,
    /// The name of the case.
    pub case: Option<String>,
    /// The line of the name of the test.
    pub line: u32,
    /// The column of the name of the test.
    pub column: u32,
    /// How it ended.
    pub status: TestStatus,
    /// What was looked at. It is empty if the model could not run.
    pub checks: Vec<TestCheck>,
    /// Why it could not run, or the errors that came instead of the wanted one.
    pub messages: Vec<Diagnostic>,
    /// How long it took. This is not in the text and the JSON, which are the same
    /// for every run.
    pub seconds: f64,
}

impl TestRun {
    pub(super) fn new(test: &ModelTest, case: Option<&str>) -> Self {
        Self {
            test: test.name.clone(),
            case: case.map(ToOwned::to_owned),
            line: test.line,
            column: test.column,
            ..Self::default()
        }
    }

    /// The name of the test and of the case, such as `warm-up / heavy`.
    #[must_use]
    pub fn title(&self) -> String {
        match &self.case {
            Some(case) => format!("{} / {case}", self.test),
            None => self.test.clone(),
        }
    }
}

/// What the tests of a file found.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct FileReport {
    /// The file.
    pub path: PathBuf,
    /// Its runs, in the order of the file.
    pub runs: Vec<TestRun>,
    /// The mistakes of the file, because of which none of its tests ran.
    pub messages: Vec<Diagnostic>,
    /// Files with stored curves that no test uses.
    pub unused: Vec<PathBuf>,
}

/// What tests found. It is the same for every number of threads, except for the
/// times that runs took.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct TestReport {
    /// The files, in the order in which they were found.
    pub files: Vec<FileReport>,
    /// Whether the tests were stopped, so that some may be missing.
    pub stopped: bool,
}

/// A path as reports show it, which is the same on every system.
pub(super) fn slashes(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) { text.replace('\\', "/") } else { text }
}

/// How many runs passed, failed and could not run.
type Counts = [usize; 3];

impl FileReport {
    /// A file with mistakes counts as one test that could not run.
    fn counts(&self) -> Counts {
        let count = |status| self.runs.iter().filter(|run| run.status == status).count();
        let broken = usize::from(!self.messages.is_empty());
        [count(TestStatus::Passed), count(TestStatus::Failed), count(TestStatus::Broken) + broken]
    }

    /// The lines about this file in [`TestReport::to_text`].
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        let path = slashes(&self.path);
        if !self.messages.is_empty() {
            let _ = writeln!(text, "ERROR {path}");
            for message in &self.messages {
                indented(&mut text, &readable(message), 6);
            }
        }
        for run in &self.runs {
            let word = match run.status {
                TestStatus::Passed => "ok   ",
                TestStatus::Failed => "FAIL ",
                TestStatus::Broken => "ERROR",
            };
            let _ = writeln!(text, "{word} {path}:{}: {}", run.line, run.title());
            for check in &run.checks {
                if !check.status.is_good() || check.updated {
                    let _ = writeln!(text, "      line {}: {}", check.line, check.text);
                    indented(&mut text, &check.message, 8);
                }
            }
            for message in &run.messages {
                indented(&mut text, &readable(message), 6);
            }
        }
        for path in &self.unused {
            let _ = writeln!(text, "note: no test uses `{}`", slashes(path));
        }
        text
    }
}

impl TestReport {
    /// All runs of all files.
    pub fn runs(&self) -> impl Iterator<Item = &TestRun> {
        self.files.iter().flat_map(|file| &file.runs)
    }

    fn counts(&self) -> Counts {
        self.files.iter().map(FileReport::counts).fold([0; 3], |mut all, own| {
            all.iter_mut().zip(own).for_each(|(all, own)| *all += own);
            all
        })
    }

    /// Failed if a test failed, otherwise broken if one could not run, otherwise
    /// passed.
    #[must_use]
    pub fn status(&self) -> TestStatus {
        match self.counts() {
            [_, 0, 0] if !self.stopped => TestStatus::Passed,
            [_, 0, _] => TestStatus::Broken,
            _ => TestStatus::Failed,
        }
    }

    /// Whether all tests ran and found everything as wanted.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.status().is_good()
    }

    /// The names of the tests, a line for each, with what is wrong with the files
    /// after them.
    #[must_use]
    pub fn to_list(&self) -> String {
        let mut text = String::new();
        for file in &self.files {
            for run in &file.runs {
                let _ = writeln!(text, "{}: {}", slashes(&file.path), run.title());
            }
            for message in &file.messages {
                let _ = writeln!(text, "{}\n", readable(message));
            }
        }
        text
    }

    /// Lines for people: each test, and for one that is not as wanted what was
    /// wanted, what came and when.
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        self.files.iter().for_each(|file| text.push_str(&file.to_text()));
        if self.stopped {
            text.push_str("the tests were stopped, and some did not run\n");
        }
        let [passed, failed, broken] = self.counts();
        let all = passed + failed + broken;
        let tests = if all == 1 { "1 test".to_owned() } else { format!("{all} tests") };
        let _ = write!(text, "\n{tests}: {passed} passed, {failed} failed");
        let _ =
            if broken > 0 { writeln!(text, ", {broken} could not run") } else { writeln!(text) };
        text
    }

    /// Everything as JSON; `docs/command-line.md` describes it.
    #[must_use]
    pub fn to_json(&self) -> String {
        let [passed, failed, broken] = self.counts();
        let files: Vec<Value> = self.files.iter().map(file_value).collect();
        let whole = json!({
            "version": 1,
            "status": self.status().name(),
            "passed": passed,
            "failed": failed,
            "broken": broken,
            "stopped": self.stopped,
            "files": files,
        });
        format!("{whole:#}\n")
    }

    /// A report in the form of `JUnit`, which services for continuous integration
    /// read.
    #[must_use]
    pub fn to_junit(&self) -> String {
        let [passed, failed, broken] = self.counts();
        // A sum of nothing is a negative zero.
        let time = self.runs().map(|run| run.seconds).fold(0.0, |all, own| all + own);
        let mut text = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        let _ = writeln!(
            text,
            "<testsuites tests=\"{}\" failures=\"{failed}\" errors=\"{broken}\" time=\"{time:.3}\">",
            passed + failed + broken
        );
        for file in &self.files {
            let [passed, failed, broken] = file.counts();
            let path = slashes(&file.path);
            let time = file.runs.iter().map(|run| run.seconds).fold(0.0, |all, own| all + own);
            let _ = writeln!(
                text,
                "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{failed}\" errors=\"{broken}\" \
                 skipped=\"0\" time=\"{time:.3}\">",
                escaped(&path),
                passed + failed + broken
            );
            if !file.messages.is_empty() {
                let all: Vec<String> = file.messages.iter().map(readable).collect();
                let first = &file.messages[0].message;
                junit_case(&mut text, &path, "the file with the tests", 0.0);
                junit_problem(&mut text, "error", code(&file.messages), first, &all.join("\n\n"));
            }
            for run in &file.runs {
                junit_case(&mut text, &path, &run.title(), run.seconds);
                let tag = match run.status {
                    TestStatus::Passed => {
                        text.push_str("/>\n");
                        continue;
                    }
                    TestStatus::Failed => "failure",
                    TestStatus::Broken => "error",
                };
                let (kind, first) = first_problem(run);
                junit_problem(&mut text, tag, &kind, &first, &problems(&path, run));
            }
            text.push_str("  </testsuite>\n");
        }
        text.push_str("</testsuites>\n");
        text
    }

    /// Notes at the lines of the tests in GitHub, as commands that a workflow
    /// writes to its output. Paths in them begin at `root`, the directory of the
    /// repository.
    ///
    /// Write other text between [`github_pause`](Self::github_pause) and its end, so
    /// that no name in it can be a command.
    #[must_use]
    pub fn to_github(&self, root: &Path) -> String {
        let mut text = String::new();
        for file in &self.files {
            let path = inside(&file.path, root);
            let mut note = |line: u32, column: u32, title: &str, message: &str| {
                let _ = writeln!(
                    text,
                    "::error file={},line={line},col={column},title={}::{}",
                    property(&path),
                    property(title),
                    data(message)
                );
            };
            for message in &file.messages {
                let (line, column) = place(message, &file.path).unwrap_or((1, 1));
                note(line, column, "Tests cannot be read", &readable(message));
            }
            for run in file.runs.iter().filter(|run| !run.status.is_good()) {
                let bad: Vec<&TestCheck> =
                    run.checks.iter().filter(|check| !check.status.is_good()).collect();
                for check in &bad {
                    let title = format!("Failed: {}", run.title());
                    let mut message = format!("{}\n{}", check.text, check.message);
                    if check.kind == CheckKind::Error {
                        // They belong to this check, which is the only one.
                        run.messages.iter().for_each(|own| {
                            let _ = write!(message, "\n\n{}", readable(own));
                        });
                    }
                    note(check.line, check.column, &title, &message);
                }
                if bad.is_empty() {
                    let title = format!("Could not run: {}", run.title());
                    for message in run.messages.iter().filter(|own| is_error(own)) {
                        let own = place(message, &file.path);
                        let (line, column) = own.unwrap_or((run.line, run.column));
                        note(line, column, &title, &readable(message));
                    }
                }
            }
        }
        text
    }

    /// The commands before and after text that must not be read as commands by
    /// GitHub. `token` must be a word that nobody can guess.
    #[must_use]
    pub fn github_pause(token: &str) -> (String, String) {
        (format!("::stop-commands::{token}\n"), format!("::{token}::\n"))
    }
}

fn is_error(message: &Diagnostic) -> bool {
    message.severity == Severity::Error
}

fn code(messages: &[Diagnostic]) -> &str {
    let first = messages.iter().find(|own| is_error(own));
    first.and_then(|own| own.code.as_deref()).unwrap_or("general")
}

/// Where a message points to in a file.
fn place(message: &Diagnostic, path: &Path) -> Option<(u32, u32)> {
    let shown = path.display().to_string();
    message.labels.iter().find_map(|(origin, _)| match origin {
        Origin::Source { file, line, column } if **file == *shown => Some((*line, *column)),
        _ => None,
    })
}

fn indented(text: &mut String, own: &str, width: usize) {
    for line in own.lines() {
        let _ = writeln!(text, "{}", format!("{:width$}{line}", "").trim_end());
    }
}

fn file_value(file: &FileReport) -> Value {
    json!({
        "path": slashes(&file.path),
        "messages": file.messages.iter().map(message_value).collect::<Vec<_>>(),
        "unused": file.unused.iter().map(|path| slashes(path)).collect::<Vec<_>>(),
        "tests": file.runs.iter().map(run_value).collect::<Vec<_>>(),
    })
}

fn run_value(run: &TestRun) -> Value {
    json!({
        "name": run.test,
        "case": run.case,
        "line": run.line,
        "column": run.column,
        "status": run.status.name(),
        "checks": run.checks.iter().map(check_value).collect::<Vec<_>>(),
        "messages": run.messages.iter().map(message_value).collect::<Vec<_>>(),
    })
}

fn check_value(check: &TestCheck) -> Value {
    let deviation = |own: &Deviation| {
        json!({
            "time": own.time,
            "stored": own.stored,
            "value": own.value,
            "difference": own.difference,
        })
    };
    let ends = check.ends.map(|(stored, run)| json!({ "stored": stored, "run": run }));
    json!({
        "kind": check.kind.name(),
        "text": check.text,
        "line": check.line,
        "column": check.column,
        "status": check.status.name(),
        "variable": Some(&check.variable).filter(|name| !name.is_empty()),
        "unit": (check.kind != CheckKind::Error).then_some(&check.unit),
        "lower": check.lower,
        "upper": check.upper,
        "value": check.value,
        "time": check.time,
        "first": check.first.as_ref().map(deviation),
        "largest": check.largest.as_ref().map(deviation),
        "ends": ends,
        "updated": check.updated,
        "message": check.message,
    })
}

/// A message in the same form as from `rustscape check`.
fn message_value(message: &Diagnostic) -> Value {
    let label = |(origin, text): &(Origin, String)| match origin {
        Origin::Source { file, line, column } => {
            json!({ "file": &**file, "line": line, "column": column, "text": text })
        }
        Origin::Generated { .. } => {
            let text = format!("{origin}: {text}");
            json!({ "file": null, "line": null, "column": null, "text": text })
        }
    };
    json!({
        "severity": severity(message),
        "code": message.code.as_deref(),
        "message": message.message,
        "labels": message.labels.iter().map(label).collect::<Vec<_>>(),
        "excerpt": message.excerpt.as_deref(),
        "help": message.help.as_deref(),
    })
}

/// The kind and the text of the first thing that is not as wanted.
fn first_problem(run: &TestRun) -> (String, String) {
    if let Some(check) = run.checks.iter().find(|check| !check.status.is_good()) {
        return (check.kind.name().to_owned(), format!("{}: {}", check.text, check.message));
    }
    let first = run.messages.iter().find(|own| is_error(own));
    let text = first.map_or_else(String::new, |own| own.message.clone());
    (code(&run.messages).to_owned(), text)
}

/// Everything that is not as wanted in a run.
fn problems(path: &str, run: &TestRun) -> String {
    let bad = run.checks.iter().filter(|check| !check.status.is_good());
    let bad = bad.map(|own| format!("{path}:{}: {}\n{}", own.line, own.text, own.message));
    bad.chain(run.messages.iter().map(readable)).collect::<Vec<_>>().join("\n\n")
}

fn junit_case(text: &mut String, path: &str, name: &str, seconds: f64) {
    let (path, name) = (escaped(path), escaped(name));
    let _ =
        write!(text, "    <testcase name=\"{name}\" classname=\"{path}\" time=\"{seconds:.3}\"");
}

fn junit_problem(text: &mut String, tag: &str, kind: &str, first: &str, all: &str) {
    let (kind, first, all) = (escaped(kind), escaped(first), escaped(all));
    let _ = writeln!(
        text,
        ">\n      <{tag} type=\"{kind}\" message=\"{first}\">{all}</{tag}>\n    </testcase>"
    );
}

/// A text for XML, in an attribute or between tags. Characters that XML cannot have
/// are replaced.
fn escaped(text: &str) -> String {
    let mut found = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => found.push_str("&amp;"),
            '<' => found.push_str("&lt;"),
            '>' => found.push_str("&gt;"),
            '"' => found.push_str("&quot;"),
            '\'' => found.push_str("&apos;"),
            '\n' => found.push_str("&#10;"),
            '\r' => found.push_str("&#13;"),
            '\t' => found.push_str("&#9;"),
            '\0'..='\x1f' | '\u{fffe}' | '\u{ffff}' => found.push('\u{fffd}'),
            _ => found.push(letter),
        }
    }
    found
}

/// A text for the message of a command of a workflow.
fn data(text: &str) -> String {
    text.replace('%', "%25").replace('\r', "%0D").replace('\n', "%0A")
}

/// A text for a property of such a command.
fn property(text: &str) -> String {
    data(text).replace(':', "%3A").replace(',', "%2C")
}

/// A path as it is called in a repository.
fn inside(path: &Path, root: &Path) -> String {
    let whole = path.canonicalize().ok().zip(root.canonicalize().ok());
    let own = whole.and_then(|(path, root)| Some(path.strip_prefix(root).ok()?.to_owned()));
    slashes(&own.unwrap_or_else(|| path.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_escaped() {
        assert_eq!(
            escaped("a<b> & \"c\"\n\u{1b}["),
            "a&lt;b&gt; &amp; &quot;c&quot;&#10;\u{fffd}["
        );
        assert_eq!(data("100%\r\n::error::x"), "100%25%0D%0A::error::x");
        assert_eq!(property("a:b,c%0A"), "a%3Ab%2Cc%250A");
    }
}
