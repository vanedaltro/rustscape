//! What the conversation says about tests of models.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use rustscape::analysis::Stop;
use rustscape::language::syntax::Span;
use rustscape::session::{TestFiles, TestReport, TestStatus};
use serde_json::{Value, json};

use super::{Event, PATIENCE, Server, invalid, uri};
use crate::bench::{self, Benches, News, Task, Wanted, is_test};
use crate::rpc::{self, Refusal};
use crate::text::Text;

/// The command that runs tests: all of the project, those of a file, one test or one case,
/// as `[URI, TEST, CASE]` says.
pub const RUN: &str = "rustscape.runTests";

/// Why a run has no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Cancelled,
    Changed,
}

/// A run that somebody asked for.
#[derive(Debug)]
pub struct Running {
    number: u64,
    /// The request, which gets its answer at the end.
    pub request: Value,
    /// The name of its progress.
    pub token: Option<Value>,
    stop: Stop,
    why: Option<Why>,
    has_begun: bool,
    /// How much of it was shown, in percent.
    shown: usize,
}

/// The tests of the project, with the threads for them.
#[derive(Debug)]
pub struct Tests {
    pub benches: Benches,
    /// One thread looks for mistakes and the other runs tests, so that a long run holds up
    /// nothing else.
    checks: Sender<Task>,
    runs: Sender<Task>,
    /// The runs in the order in which they were asked for.
    waiting: VecDeque<Running>,
    count: u64,
}

impl Tests {
    pub fn new(events: &Sender<Event>) -> io::Result<Self> {
        let start = || bench::start(events.clone(), Event::Tests);
        let (checks, runs) = (start()?, start()?);
        let (benches, waiting) = (Benches::default(), VecDeque::new());
        Ok(Self { benches, checks, runs, waiting, count: 0 })
    }

    /// Gives up some runs. Their threads say when they have ended.
    pub fn cancel(&mut self, which: impl Fn(&Running) -> bool) {
        self.end(which, Why::Cancelled);
    }

    fn end(&mut self, which: impl Fn(&Running) -> bool, why: Why) {
        for own in self.waiting.iter_mut().filter(|own| own.why.is_none() && which(own)) {
            own.why = Some(why);
            own.stop.stop();
        }
    }
}

impl Server<'_> {
    /// All files as the editor has them.
    fn test_files(&self) -> TestFiles {
        let mut files = TestFiles::on_disk();
        for (path, text) in self.project.open_texts() {
            files.insert(path, text.source());
        }
        files
    }

    /// Takes the text that the editor shows.
    pub(super) fn write(&mut self, path: &str, text: Text) {
        if is_test(path) {
            // A file is opened with the text that it has on the disk, unless it was changed.
            let old = self.project.text(path).map(|own| own.source().to_owned());
            let old = old.or_else(|| std::fs::read_to_string(path).ok());
            if old.as_deref() != Some(text.source()) {
                self.tests.end(|_| true, Why::Changed);
                self.tests.benches.forget(path);
            }
            self.tests.benches.write(path, text.source());
        }
        self.project.write(path, text);
    }

    pub(super) fn close(&mut self, path: &str) {
        if is_test(path) {
            let old = self.project.text(path).map(|own| own.source().to_owned());
            if std::fs::read_to_string(path).ok() != old {
                self.tests.benches.forget(path);
            }
            self.tests.benches.close(path);
        }
        self.project.close(path);
    }

    /// Looks again at a file that changed outside of the editor.
    pub(super) fn reread(&mut self, path: &str) {
        // A folder that is gone says nothing about what was in it.
        let went = self.tests.benches.forget_missing(path);
        if went || is_test(path) && !self.documents.contains_key(path) {
            self.tests.end(|_| true, Why::Changed);
            self.tests.benches.forget(path);
        }
        self.project.reread(path);
    }

    /// Results of tests go with the models that they were about.
    pub(super) fn follow_tests(&mut self) -> io::Result<()> {
        let Some(went) = self.tests.benches.follow(self.project.edits) else { return Ok(()) };
        self.tests.end(|_| true, Why::Changed);
        if went {
            self.show()?;
            self.refresh()?;
        }
        Ok(())
    }

    /// Looks for mistakes in tests that are open.
    pub(super) fn check_tests(&mut self) {
        let mut benches = std::mem::take(&mut self.tests.benches);
        if let Some(task) = benches.next(|| self.test_files()) {
            drop(self.tests.checks.send(task));
        }
        self.tests.benches = benches;
    }

    /// Asks the editor to look at the commands above the tests once more.
    fn refresh(&mut self) -> io::Result<()> {
        if !self.abilities.lenses {
            return Ok(());
        }
        self.ask("workspace/codeLens/refresh", &Value::Null)
    }

    /// Sends a request whose answer does not matter.
    fn ask(&mut self, method: &str, params: &Value) -> io::Result<()> {
        self.requests += 1;
        let mut message = json!({ "jsonrpc": "2.0", "id": self.requests, "method": method });
        if !params.is_null() {
            message["params"] = params.clone();
        }
        self.send(&message)
    }

    /// The commands above the tests of a file.
    pub(super) fn lenses(&self, path: &str, params: &Value) -> Value {
        let Some(text) = self.project.text(path).filter(|_| is_test(path)) else {
            return json!([]);
        };
        let uri = &params["textDocument"]["uri"];
        let all = self.tests.benches.commands(path).into_iter();
        all.map(|((line, column), title, key)| {
            let at = text.at(line, column);
            let mut arguments = vec![uri.clone()];
            if let Some((test, case)) = key {
                arguments.push(test.into());
                arguments.extend(case.map(Value::from));
            }
            let command = json!({ "title": title, "command": RUN, "arguments": arguments });
            json!({ "range": text.range(Span::new(at, at)), "command": command })
        })
        .collect()
    }

    /// Begins to run tests. The answer comes when they have ended.
    pub(super) fn execute(&mut self, id: &Value, params: &Value) -> Result<(), Refusal> {
        if params["command"] != RUN {
            return Err(invalid("this command is not known"));
        }
        let argument = |number: usize| -> Result<Option<String>, Refusal> {
            match &params["arguments"][number] {
                Value::Null => Ok(None),
                Value::String(own) => Ok(Some(own.clone())),
                _ => Err(invalid("the arguments are a URI and the names of a test and a case")),
            }
        };
        let (uri, test, case) = (argument(0)?, argument(1)?, argument(2)?);
        let paths = match uri {
            Some(uri) => {
                let path = uri::to_path(&uri).filter(|path| Path::new(path).is_absolute());
                vec![PathBuf::from(path.ok_or_else(|| invalid("only files can have tests"))?)]
            }
            None => self.project.roots().to_vec(),
        };
        let wanted = Wanted { paths, test, case };
        self.tests.count += 1;
        let (number, stop) = (self.tests.count, Stop::default());
        let given = &params["workDoneToken"];
        let token = if !given.is_null() {
            Some(given.clone())
        } else if self.abilities.progress {
            Some(format!("rustscape-tests-{number}").into())
        } else {
            None
        };
        let failed = |problem: io::Error| Refusal::new(Refusal::INTERNAL, problem.to_string());
        if given.is_null()
            && let Some(token) = &token
        {
            let params = json!({ "token": token });
            self.ask("window/workDoneProgress/create", &params).map_err(failed)?;
        }
        let task = Task::Run { number, wanted, files: self.test_files(), stop: stop.clone() };
        self.tests.waiting.push_back(Running {
            number,
            request: id.clone(),
            token,
            stop,
            why: None,
            has_begun: false,
            shown: 0,
        });
        if self.tests.runs.send(task).is_err() {
            self.tests.waiting.pop_back();
            return Err(Refusal::new(Refusal::INTERNAL, "tests cannot run any more"));
        }
        Ok(())
    }

    fn progress(&mut self, token: Option<&Value>, value: &Value) -> io::Result<()> {
        let Some(token) = token else { return Ok(()) };
        self.notify("$/progress", &json!({ "token": token, "value": value }))
    }

    /// Takes what a thread found.
    pub(super) fn news(&mut self, news: News) -> io::Result<()> {
        // Nothing about a run counts after somebody ended it.
        let is_live = |own: &Self, number: u64| {
            own.tests.waiting.iter().any(|own| own.number == number && own.why.is_none())
        };
        match news {
            News::Checked { path, basis, mistakes, names } => {
                self.tests.benches.checked(&path, basis, mistakes, names);
                self.show()
            }
            News::File { number, path, messages, title } => {
                if is_live(self, number) {
                    self.tests.benches.begin(&path, messages, title.as_ref());
                    self.begin(number)?;
                }
                Ok(())
            }
            News::Test { number, path, run, count: (done, all) } => {
                if !is_live(self, number) {
                    return Ok(());
                }
                self.tests.benches.end(&path, *run);
                self.report(number, done, all)?;
                if self.last_shown.elapsed() > PATIENCE { self.show() } else { Ok(()) }
            }
            News::Ended { number, report } => self.ended(number, Some(&report)),
            News::Failed { number: Some(number), .. } => {
                self.ended(number, None)?;
                self.log("running tests failed; please report this")
            }
            News::Failed { path, .. } => {
                self.tests.benches.failed(&path);
                self.log(&format!("the tests of `{path}` cannot be checked; please report this"))
            }
        }
    }

    fn begin(&mut self, number: u64) -> io::Result<()> {
        let mut all = self.tests.waiting.iter_mut();
        let Some(own) = all.find(|own| own.number == number && !own.has_begun) else {
            return Ok(());
        };
        own.has_begun = true;
        let token = own.token.clone();
        let title = "Tests of models";
        let value =
            json!({ "kind": "begin", "title": title, "cancellable": true, "percentage": 0 });
        self.progress(token.as_ref(), &value)
    }

    fn report(&mut self, number: u64, done: usize, all: usize) -> io::Result<()> {
        let part = done * 100 / all.max(1);
        let mut running = self.tests.waiting.iter_mut();
        let Some(own) = running.find(|own| own.number == number && own.shown < part) else {
            return Ok(());
        };
        own.shown = part;
        let token = own.token.clone();
        let message = format!("{done} of {all}");
        let value = json!({ "kind": "report", "message": message, "percentage": part });
        self.progress(token.as_ref(), &value)
    }

    /// Answers the request for a run.
    fn ended(&mut self, number: u64, report: Option<&TestReport>) -> io::Result<()> {
        let place = self.tests.waiting.iter().position(|own| own.number == number);
        let Some(own) = place.and_then(|place| self.tests.waiting.remove(place)) else {
            return Ok(());
        };
        let refuse = |code, text: &str| Err(Refusal::new(code, text));
        let answer = match (own.why, report) {
            (Some(Why::Cancelled), _) => refuse(Refusal::CANCELLED, "the tests were stopped"),
            (Some(Why::Changed), _) => {
                refuse(Refusal::CHANGED, "the tests were stopped, since a file was changed")
            }
            (None, None) => refuse(Refusal::INTERNAL, "running tests failed; please report this"),
            (None, Some(report)) => {
                let mut value: Value = serde_json::from_str(&report.to_json()).unwrap_or_default();
                value["text"] = report.to_text().into();
                Ok(value)
            }
        };
        let said = match (&answer, report) {
            (Ok(_), Some(report)) => {
                let is_nothing = report.runs().next().is_none()
                    && report.files.iter().all(|own| own.messages.is_empty());
                if report.files.is_empty() {
                    "There are no files with tests, such as motor.test.toml".to_owned()
                } else if is_nothing {
                    "There is no such test any more".to_owned()
                } else {
                    report.to_text().lines().last().unwrap_or_default().to_owned()
                }
            }
            (Err(refusal), _) => refusal.message.clone(),
            _ => String::new(),
        };
        self.show()?;
        self.refresh()?;
        if own.has_begun {
            self.progress(own.token.as_ref(), &json!({ "kind": "end", "message": said }))?;
        }
        if let (Ok(_), Some(report)) = (&answer, report) {
            // Information, or a warning.
            let kind = if report.status() == TestStatus::Passed { 3 } else { 2 };
            self.notify("window/showMessage", &json!({ "type": kind, "message": said }))?;
        }
        self.send(&rpc::answer(&own.request, answer))
    }
}
