//! Tests that stand beside models: what is known about their files, and the threads that
//! look for mistakes in them and run them.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use rustscape::analysis::Stop;
use rustscape::session::{
    Channel, FileReport, ModelTest, ModelTests, TestBench, TestFiles, TestReport, TestRun,
    TestStatus, find_tests,
};
use rustscape::{Diagnostic, Origin};
use serde_json::{Value, json};

use crate::project::Project;
use crate::report::Reporter;
use crate::text::Text;

/// The end of the name of every file with tests.
const ENDING: &str = ".test.toml";

/// The most names that a list of proposals has.
const MOST: usize = 500;

/// Whether a path is that of a file with tests.
#[must_use]
pub fn is_test(path: &str) -> bool {
    path.ends_with(ENDING)
}

/// Whether a path is that of stored curves, such as `motor.test/start.csv`.
#[must_use]
pub fn is_stored(path: &str) -> bool {
    let path = Path::new(path);
    let is = |path: &Path, ending: &str| path.extension().is_some_and(|own| own == ending);
    is(path, "csv") && path.parent().is_some_and(|folder| is(folder, "test"))
}

/// A test with its case, if it has some.
type Key = (String, Option<String>);

/// Which tests somebody wants to run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    /// Files or directories with tests.
    pub paths: Vec<PathBuf>,
    /// Only the test with this name.
    pub test: Option<String>,
    /// Only the case with this name.
    pub case: Option<String>,
}

/// Something for a thread.
pub enum Task {
    /// Look for mistakes in the tests of an open file without running them.
    Check { path: String, basis: Basis, files: TestFiles, stop: Stop },
    /// Run tests. The number tells runs apart.
    Run { number: u64, wanted: Wanted, files: TestFiles, stop: Stop },
}

/// What a thread found.
#[derive(Debug)]
pub enum News {
    /// The mistakes in a file, each with the place of the name of its test, and the names
    /// that its tests can use.
    Checked { path: String, basis: Basis, mistakes: Vec<(Origin, Diagnostic)>, names: Vec<Channel> },
    /// A file that a run found, with the mistakes because of which none of its tests runs.
    File { number: u64, path: String, messages: Vec<Diagnostic>, title: Option<Key> },
    /// A test has ended. The numbers say how many have, and how many there are.
    Test { number: u64, path: String, run: Box<TestRun>, count: (usize, usize) },
    /// All tests have ended, or somebody stopped them.
    Ended { number: u64, report: Box<TestReport> },
    /// The engine itself had a mistake.
    Failed { number: Option<u64>, path: String },
}

/// What a result depends on: the number of the last change of a model or a curve, and that
/// of the last change of the file with the tests.
pub type Basis = (u64, u64);

/// The runs of a file: each test with its cases.
fn runs_of(tests: &ModelTests) -> impl Iterator<Item = (usize, Option<usize>)> + '_ {
    tests.tests.iter().enumerate().flat_map(|(number, test)| {
        let cases = (0..test.cases.len()).map(Some);
        cases.chain(test.cases.is_empty().then_some(None)).map(move |case| (number, case))
    })
}

fn origin(path: &str, line: u32, column: u32) -> Origin {
    Origin::Source { file: path.into(), line, column }
}

fn check(path: &str, files: TestFiles, stop: &Stop) -> (Vec<(Origin, Diagnostic)>, Vec<Channel>) {
    let (mut mistakes, mut names) = (Vec::new(), Vec::new());
    // The mistakes of the file itself are known already.
    let Ok(bench) = TestBench::open(path, files) else { return (mistakes, names) };
    let mut components = Vec::new();
    for (number, case) in runs_of(bench.tests()) {
        if stop.is_stopped() {
            break;
        }
        let test = &bench.tests().tests[number];
        let place = origin(path, test.line, test.column);
        mistakes.extend(bench.check(number, case).into_iter().map(|own| (place.clone(), own)));
        let component = test.settings.component.as_ref().map(|own| &own.text);
        if !components.contains(&component) {
            components.push(component);
            names.extend(bench.names(number).unwrap_or_default());
        }
    }
    names.sort_by(|a: &Channel, b| a.name.cmp(&b.name));
    names.dedup_by(|a, b| a.name == b.name);
    (mistakes, names)
}

fn run(number: u64, wanted: &Wanted, files: &TestFiles, stop: &Stop, say: &dyn Fn(News)) {
    let (mut report, mut paths) = (TestReport::default(), Vec::new());
    for path in &wanted.paths {
        for file in find_tests(path).unwrap_or_default() {
            if !paths.contains(&file) {
                paths.push(file);
            }
        }
    }
    let mut jobs = Vec::new();
    let opened: Vec<_> = paths.iter().map(|path| TestBench::open(path, files.clone())).collect();
    for (position, (path, bench)) in paths.iter().zip(&opened).enumerate() {
        let mut own = FileReport::default();
        own.path.clone_from(path);
        match bench {
            Err(error) => own.messages = error.messages().to_vec(),
            Ok(bench) => {
                let is_wanted = |(number, case): &(usize, Option<usize>)| {
                    let test: &ModelTest = &bench.tests().tests[*number];
                    let case = case.map(|case| &test.cases[case].name);
                    wanted.test.as_ref().is_none_or(|own| *own == test.name)
                        && (wanted.case.is_none() || wanted.case.as_ref() == case)
                };
                let some = runs_of(bench.tests()).filter(is_wanted);
                jobs.extend(some.map(|(test, case)| (position, bench, test, case)));
                // A part of the tests says nothing about curves that others use.
                if wanted.test.is_none() {
                    own.unused = bench.unused();
                }
            }
        }
        let title = wanted.test.clone().map(|test| (test, wanted.case.clone()));
        let path = path.to_string_lossy().into_owned();
        say(News::File { number, path, messages: own.messages.clone(), title });
        report.files.push(own);
    }
    for (done, (position, bench, test, case)) in jobs.iter().enumerate() {
        let began = std::time::Instant::now();
        let Some(mut run) = bench.run(*test, *case, stop) else { break };
        run.seconds = began.elapsed().as_secs_f64();
        let path = paths[*position].to_string_lossy().into_owned();
        let count = (done + 1, jobs.len());
        say(News::Test { number, path, run: Box::new(run.clone()), count });
        report.files[*position].runs.push(run);
    }
    report.stopped = stop.is_stopped();
    say(News::Ended { number, report: Box::new(report) });
}

/// Starts a thread that does one task after the other. It ends with the sender.
///
/// # Errors
///
/// Fails if the system has no thread to give.
pub fn start<T: Send + 'static>(
    done: Sender<T>,
    wrap: impl Fn(News) -> T + Send + 'static,
) -> std::io::Result<Sender<Task>> {
    let (tasks, work): (Sender<Task>, Receiver<Task>) = channel();
    std::thread::Builder::new().name("tests".to_owned()).spawn(move || {
        let say = |news| drop(done.send(wrap(news)));
        for task in work {
            // A mistake in the engine must not end the editor's support.
            let (number, path) = match &task {
                Task::Check { path, .. } => (None, path.clone()),
                Task::Run { number, .. } => (Some(*number), String::new()),
            };
            let result = catch_unwind(AssertUnwindSafe(|| match task {
                Task::Check { path, basis, files, stop } => {
                    let (mistakes, names) = check(&path, files, &stop);
                    say(News::Checked { path, basis, mistakes, names });
                }
                Task::Run { number, wanted, files, stop } => {
                    run(number, &wanted, &files, &stop, &say);
                }
            }));
            if result.is_err() {
                say(News::Failed { number, path });
            }
        }
    })?;
    Ok(tasks)
}

/// A file with tests that is open in the editor.
#[derive(Debug)]
struct Open {
    /// What it says, or its mistakes.
    tests: Result<ModelTests, Vec<Diagnostic>>,
    /// The number of its last change.
    revision: u64,
    /// What a check found, and what this was about.
    found: Option<(Basis, Vec<(Origin, Diagnostic)>)>,
    names: Vec<Channel>,
}

/// What the runs of a file found.
#[derive(Debug, Default)]
struct Ended {
    messages: Vec<Diagnostic>,
    runs: BTreeMap<Key, TestRun>,
}

/// What is known about tests.
#[derive(Debug, Default)]
pub struct Benches {
    open: BTreeMap<String, Open>,
    ended: BTreeMap<String, Ended>,
    /// The last change of a model or a curve that this knows of.
    edits: u64,
    changes: u64,
    /// The check that goes on now.
    checking: Option<(String, Basis, Stop)>,
    /// Files whose old messages must not wait for the next check.
    urgent: BTreeSet<String>,
}

impl Benches {
    /// Takes the text of a file that the editor shows. Says whether results went.
    pub fn write(&mut self, path: &str, text: &str) -> bool {
        self.changes += 1;
        let revision = self.changes;
        let tests = ModelTests::from_text(path, text).map_err(|own| own.messages().to_vec());
        let old = self.open.remove(path);
        let (found, names) = old.map_or_default(|own| (own.found, own.names));
        self.open.insert(path.to_owned(), Open { tests, revision, found, names });
        self.forget(path)
    }

    /// The editor does not show a file any more.
    pub fn close(&mut self, path: &str) {
        self.open.remove(path);
    }

    /// The results of a file are old. Says whether there were some.
    pub fn forget(&mut self, path: &str) -> bool {
        let is_old = self.ended.remove(path).is_some();
        if is_old {
            self.urgent.insert(path.to_owned());
        }
        is_old
    }

    /// The results of files below a folder that are not there any more are old. Says whether
    /// there were some.
    pub fn forget_missing(&mut self, folder: &str) -> bool {
        let is_gone =
            |path: &String| Path::new(path).starts_with(folder) && !Path::new(path).is_file();
        let gone: Vec<String> = self.ended.keys().filter(|path| is_gone(path)).cloned().collect();
        gone.iter().filter(|path| self.forget(path)).count() > 0
    }

    /// Follows changes of models and curves, after which every result is old. Says whether
    /// some went, or nothing without a change.
    pub fn follow(&mut self, edits: u64) -> Option<bool> {
        if edits == self.edits {
            return None;
        }
        self.edits = edits;
        let old = std::mem::take(&mut self.ended);
        let is_old = !old.is_empty();
        self.urgent.extend(old.into_keys());
        Some(is_old)
    }

    fn basis(&self, own: &Open) -> Basis {
        (self.edits, own.revision)
    }

    /// The next file to look at, if none is looked at now.
    pub fn next(&mut self, files: impl Fn() -> TestFiles) -> Option<Task> {
        if let Some((path, basis, stop)) = &self.checking {
            if self.open.get(path).is_none_or(|own| self.basis(own) != *basis) {
                stop.stop();
            }
            return None;
        }
        let waits = |(path, own): (&String, &Open)| {
            let basis = self.basis(own);
            let is_known = own.found.as_ref().is_some_and(|(of, _)| *of == basis);
            (own.tests.is_ok() && !is_known).then(|| (path.clone(), basis))
        };
        let (path, basis) = self.open.iter().find_map(waits)?;
        let stop = Stop::default();
        self.checking = Some((path.clone(), basis, stop.clone()));
        Some(Task::Check { path, basis, files: files(), stop })
    }

    /// Takes what a check found.
    pub fn checked(
        &mut self,
        path: &str,
        basis: Basis,
        mistakes: Vec<(Origin, Diagnostic)>,
        names: Vec<Channel>,
    ) {
        let was_stopped = self.checking.take().is_some_and(|(.., stop)| stop.is_stopped());
        if let Some(own) = self.open.get_mut(path).filter(|_| !was_stopped) {
            own.found = Some((basis, mistakes));
            // While a model has a mistake, the names of before still help.
            if !names.is_empty() {
                own.names = names;
            }
        }
    }

    /// A check had a mistake itself, and must not be repeated without a change.
    pub fn failed(&mut self, path: &str) {
        if let Some((_, basis, _)) = self.checking.take()
            && let Some(own) = self.open.get_mut(path)
        {
            own.found = Some((basis, Vec::new()));
        }
    }

    /// A run has reached a file, whose old results go.
    pub fn begin(&mut self, path: &str, messages: Vec<Diagnostic>, title: Option<&Key>) {
        let own = self.ended.entry(path.to_owned()).or_default();
        own.messages = messages;
        own.runs.retain(|(test, case), _| {
            title.is_some_and(|(own, of)| own != test || of.is_some() && of != case)
        });
    }

    /// A test has ended.
    pub fn end(&mut self, path: &str, run: TestRun) {
        let own = self.ended.entry(path.to_owned()).or_default();
        own.runs.insert((run.test.clone(), run.case.clone()), run);
    }

    /// Whether the messages about a file are being looked for.
    #[must_use]
    pub fn is_pending(&self, path: &str) -> bool {
        !self.urgent.contains(path)
            && self.open.get(path).is_some_and(|own| {
                let basis = self.basis(own);
                own.tests.is_ok() && own.found.as_ref().is_none_or(|(of, _)| *of != basis)
            })
    }

    /// All messages by the file in which they are shown.
    pub fn messages(&mut self, project: &Project) -> BTreeMap<String, Vec<Value>> {
        self.urgent.clear();
        let mut reporter = Reporter::new(&project.files);
        for (path, own) in &self.open {
            if let Err(messages) = &own.tests {
                for message in messages {
                    reporter.add(Some(path), message);
                }
                continue;
            }
            let basis = self.basis(own);
            let found = own.found.iter().filter(|(of, _)| *of == basis).flat_map(|(_, all)| all);
            add(&mut reporter, path, found.map(|(place, own)| (place.clone(), own)));
        }
        for (path, own) in &self.ended {
            if !self.open.contains_key(path)
                && let Ok(text) = std::fs::read_to_string(path)
            {
                reporter.know(path, Text::stored(text));
            }
            for message in &own.messages {
                reporter.add(Some(path), message);
            }
            for run in own.runs.values() {
                for check in run.checks.iter().filter(|own| !own.status.is_good()) {
                    let place = origin(path, check.line, check.column);
                    let text = format!("{}\nin the test `{}`", check.message, run.title());
                    let message = Diagnostic::error("failed-test", text).at(&place, "");
                    reporter.add_whole(path, &place, &message);
                }
            }
            let messages = own.runs.values().flat_map(|run| {
                let place = origin(path, run.line, run.column);
                run.messages.iter().map(move |own| (place.clone(), own))
            });
            add(&mut reporter, path, messages);
        }
        reporter.found
    }

    /// The commands that stand above the tests of a file: a line and a column in it, what
    /// the command is called, and the test and the case that it runs.
    #[must_use]
    pub fn commands(&self, path: &str) -> Vec<((u32, u32), String, Option<Key>)> {
        let Some(Ok(tests)) = self.open.get(path).map(|own| &own.tests) else {
            return Vec::new();
        };
        let ended = self.ended.get(path);
        let state = |key: &Key| {
            let run = ended.and_then(|own| own.runs.get(key));
            run.map_or("", |run| match run.status {
                TestStatus::Passed => " (passed)",
                TestStatus::Failed => " (failed)",
                _ => " (could not run)",
            })
        };
        let mut all = Vec::new();
        if tests.tests.len() > 1 {
            all.push(((1, 1), format!("Run all {} tests", tests.tests.len()), None));
        }
        for test in &tests.tests {
            let own = (test.name.clone(), None);
            let place = (test.line, test.column);
            match test.cases.len() {
                0 => all.push((place, format!("Run test{}", state(&own)), Some(own))),
                count => all.push((place, format!("Run all {count} cases"), Some(own))),
            }
            for case in &test.cases {
                let own = (test.name.clone(), Some(case.name.clone()));
                let title = format!("Run `{}`{}", case.name, state(&own));
                all.push(((case.place.line, case.place.column), title, Some(own)));
            }
        }
        all
    }

    /// What can be written at an offset of a file.
    #[must_use]
    pub fn complete(&self, path: &str, text: &Text, offset: usize) -> Value {
        let names = self.open.get(path).map_or(&[][..], |own| &own.names);
        let (items, is_whole) = proposals(names, text, offset);
        json!({ "isIncomplete": !is_whole, "items": items })
    }
}

/// Adds mistakes that keep tests from running, each at its place in the file or at the
/// name of the test. One of the model itself is said only at the first test that it stops.
fn add<'m>(
    reporter: &mut Reporter<'_>,
    path: &str,
    messages: impl Iterator<Item = (Origin, &'m Diagnostic)>,
) {
    let mut known: Vec<&Diagnostic> = Vec::new();
    for (place, message) in messages {
        let is_here = |(origin, _): &(Origin, String)| match origin {
            Origin::Source { file, .. } => **file == *path,
            Origin::Generated { .. } => false,
        };
        if !message.labels.iter().any(is_here) {
            if known.contains(&message) {
                continue;
            }
            known.push(message);
        }
        reporter.add_whole(path, &place, message);
    }
}

/// The key of the value at the end of a text, and whether that is inside of quotes.
fn key_before(before: &str) -> (Option<&str>, bool) {
    let line = before.rsplit('\n').next().unwrap_or_default();
    let mut quote = None;
    for sign in line.chars() {
        match quote {
            None if sign == '#' => return (None, true),
            None if sign == '"' || sign == '\'' => quote = Some(sign),
            Some(own) if own == sign => quote = None,
            _ => {}
        }
    }
    let key = |line: &'_ str| -> Option<usize> {
        let (key, _) = line.split_once('=')?;
        let is_key = |sign: char| sign.is_ascii_alphanumeric() || sign == '-' || sign == '_';
        let key = key.trim();
        (!key.is_empty() && key.chars().all(is_key)).then_some(key.len())
    };
    // A list can have many lines.
    let found = before.rsplit('\n').find_map(|line| Some(&line.trim_start()[..key(line)?]));
    (found, quote.is_some())
}

fn proposals(names: &[Channel], text: &Text, offset: usize) -> (Vec<Value>, bool) {
    let before = &text.source()[..offset];
    let (key, is_text) = key_before(before);
    let is_word = |sign: char| sign.is_alphanumeric() || "._-".contains(sign);
    let written = before.len() - before.trim_end_matches(is_word).len();
    let range = text.range(rustscape::language::syntax::Span::new(offset - written, offset));
    let written = before[offset - written..].to_lowercase();
    let item = |label: &str, kind: u32, detail: &str, new: &str| {
        let edit = json!({ "range": range, "newText": new });
        json!({ "label": label, "kind": kind, "detail": detail, "textEdit": edit })
    };
    if !is_text {
        let line = before.rsplit('\n').next().unwrap_or_default();
        if !line.trim_start().chars().all(is_word) {
            return (Vec::new(), true);
        }
        let is_inside = before.lines().any(|line| line.trim() == "[[test]]");
        let own = if is_inside { ModelTest::KEYS } else { ModelTests::KEYS };
        let keys = own.iter().chain(ModelTest::SETTINGS);
        let mut all: Vec<Value> = keys.map(|key| item(key, 10, "", key)).collect();
        all.push(item("[[test]]", 14, "begins a test", "[[test]]"));
        return (all, true);
    }
    let mut all = Vec::new();
    match key {
        Some("limits") => {
            for (word, detail) in [
                ("max", "the largest value of the run"),
                ("min", "the smallest value of the run"),
                ("mean", "the average over the run"),
                ("integral", "the integral over the run"),
                ("reaches", "when a value comes first, as in reaches(x, 3 m)"),
                ("rises", "when a value comes first from below"),
                ("falls", "when a value comes first from above"),
            ] {
                all.push(item(word, 3, detail, word));
            }
        }
        Some("curves" | "set" | "cases") => {}
        Some("method") => {
            let names = ["bdf", "bdf1", "bdf2", "bdf3", "bdf4", "bdf5"];
            let names = names.iter().chain(&["trapezoidal", "backward-euler"]);
            return (names.map(|own| item(own, 20, "", own)).collect(), true);
        }
        _ => return (all, true),
    }
    let mut fits = names.iter().filter(|own| own.name.to_lowercase().contains(&written));
    let some = fits.by_ref().take(MOST);
    all.extend(some.map(|own| item(&own.name, 6, &own.unit, &own.name)));
    (all, fits.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_curves_are_in_the_folder_of_their_tests() {
        assert!(is_stored("/a/motor.test/x.csv") && is_test("/a/motor.test.toml"));
        assert!(!is_stored("/a/motor/x.csv") && !is_stored("/a/motor.test/x.txt"));
        assert!(!is_test("/a/Cargo.toml"));
    }

    #[test]
    fn a_place_has_its_key() {
        for (text, wanted) in [
            ("limits = [\"max(", (Some("limits"), true)),
            ("limits = [\n  'a <= 3',\n  'b", (Some("limits"), true)),
            ("set = ['a = 3 V', ", (Some("set"), false)),
            ("# 'a", (None, true)),
            ("max-step = '", (Some("max-step"), true)),
            ("", (None, false)),
        ] {
            assert_eq!(key_before(text), wanted, "{text}");
        }
    }
}
