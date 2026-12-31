//! The tests that stand beside the models of a project: all of them with how they ended,
//! the report of one, and the curve that it is about.
//!
//! The engine for them is in the file of that for "Why?", in a worker of its own. It gets
//! all files of the project once and then runs one test after the other, so the panel
//! shows how far they are, and a run ends with the engine. The lines of the report come
//! from there too, so they are those of `rustscape test`.
//!
//! # What a result belongs to
//!
//! Each result keeps the files that it came from. When a model, its file with tests or
//! its stored curve is another one, it is shown as old until the test runs again. When
//! its test is gone, it goes too.

mod answer;
mod chart;
mod view;

use std::collections::{BTreeMap, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use futures::channel::oneshot::Receiver;
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, SharedString, Subscription, Task,
    UniformListScrollHandle, prelude::*,
};
use serde_json::{Value, json};

use crate::document::{Document, File, News, Shapes, TESTS};
use crate::engine::{Helper, Kind, Message, Place, Question, reason};
use answer::{Answer, Curve, Listed, Spot, Status, Test};

/// The numbers of questions begin here, so that they differ from those of others.
const FIRST: u64 = 1 << 37;
/// How long nobody may have typed before the files are read again.
const PAUSE: Duration = Duration::from_millis(300);

/// How the reason begins why there is no list.
const UNREAD: &str = "The tests could not be read";

/// What the window has to do for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// To put everything into the text that somebody has written elsewhere, and then to
    /// call [`TestsView::begin`].
    Begin,
    /// To give a file with stored curves this content, or to take it away, and then to run
    /// the tests that wait.
    Store(String, Option<String>),
    /// To save the report.
    Save(String),
    /// Something was done, in words.
    Say(SharedString),
}

/// Which tests to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Which {
    All,
    /// Those of a file.
    File(String),
    /// Those that did not pass, or whose result is old.
    Open,
    One(Key),
    /// None. The engine writes the first test of the model.
    First,
}

/// The path of a file and the title of a test in it.
pub type Key = (String, String);

/// The files of a project at a moment.
#[derive(Debug, Default)]
struct Basis {
    files: Vec<File>,
    shapes: Shapes,
}

/// How a test ended.
struct Ended {
    answer: Answer,
    basis: Rc<Basis>,
    old: bool,
}

impl Ended {
    /// A line for the report below a result that is old.
    fn mark(&self) -> &'static str {
        if self.old { "      this result is old, since a file changed after it\n" } else { "" }
    }
}

/// Something that the engine has to do.
#[derive(Clone, Debug, PartialEq)]
enum Step {
    /// To take the files. This comes before everything else if it has not these.
    Open,
    Choose(Which),
    Run(usize),
    Update(usize),
    Curve(usize, Spot),
    First,
}

/// What is chosen in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Chosen {
    File(String),
    Test(Key),
}

/// The curve of a check, or why there is none.
struct Seen {
    key: Key,
    spot: Spot,
    /// Nothing as long as it is on its way.
    curve: Option<Result<Rc<Curve>, SharedString>>,
}

/// The view.
#[expect(clippy::struct_excessive_bools, reason = "they do not depend on each other")]
pub struct TestsView {
    document: Entity<Document>,
    helper: Entity<Helper>,
    open: bool,
    /// What the list was read from.
    basis: Rc<Basis>,
    /// Whether the engine has these files. It has none after its end.
    ready: bool,
    listed: Vec<Listed>,
    /// Their tests, one after the other.
    tests: Vec<Test>,
    ended: BTreeMap<Key, Ended>,
    /// What the present job is about, and what is left of it.
    wanted: Rc<Basis>,
    todo: VecDeque<Step>,
    task: Option<Task<()>>,
    /// Whether a question is on its way to the engine.
    busy: bool,
    /// The test that runs now, and how many there are with how many are done.
    runs: Option<usize>,
    count: (usize, usize),
    /// What waits for the last change of the diagram.
    asked: Option<Which>,
    /// When a run ends and what it shows, for the first test of the model.
    about: (String, Vec<String>),
    /// Whether that test is to run as soon as it is in the list.
    then: bool,
    pausing: Task<()>,
    trouble: Option<SharedString>,
    chosen: Option<Chosen>,
    seen: Option<Seen>,
    /// The contents of files with stored curves before and after the last change.
    replaced: BTreeMap<String, (Option<String>, String)>,
    focus: FocusHandle,
    list: UniformListScrollHandle,
    _heard: Subscription,
}

impl EventEmitter<Wish> for TestsView {}

impl TestsView {
    pub fn new(document: Entity<Document>, cx: &mut Context<Self>) -> Self {
        let heard = cx.subscribe(&document, |own, _, news, cx| own.follow(news, cx));
        Self {
            document,
            helper: cx.new(|_| Helper::of_kind(Kind::Tests, FIRST)),
            open: false,
            basis: Rc::default(),
            ready: false,
            listed: Vec::new(),
            tests: Vec::new(),
            ended: BTreeMap::new(),
            wanted: Rc::default(),
            todo: VecDeque::new(),
            task: None,
            busy: false,
            runs: None,
            count: (0, 0),
            asked: None,
            about: Default::default(),
            then: false,
            pausing: Task::ready(()),
            trouble: None,
            chosen: None,
            seen: None,
            replaced: BTreeMap::new(),
            focus: cx.focus_handle().tab_stop(true),
            list: UniformListScrollHandle::new(),
            _heard: heard,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether tests run.
    pub fn is_running(&self) -> bool {
        self.count.0 > 0 && self.task.is_some()
    }

    /// Shows the view in place of the diagram, or no longer. Tests go on.
    pub fn show(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        if open {
            self.look(cx);
        }
        cx.notify();
    }

    /// Forgets everything, for another model.
    fn forget(&mut self, cx: &mut Context<Self>) {
        self.halt(cx);
        self.ready = false;
        self.basis = Rc::default();
        self.listed.clear();
        self.tests.clear();
        self.ended.clear();
        self.replaced.clear();
        (self.asked, self.trouble, self.chosen, self.seen) = (None, None, None, None);
    }

    fn follow(&mut self, news: &News, cx: &mut Context<Self>) {
        match news {
            News::Opened => self.forget(cx),
            News::Messages => {
                self.verify(cx);
                if self.open {
                    self.look(cx);
                }
            }
            _ => return,
        }
        cx.notify();
    }

    /// Whether the project still has all of these files.
    fn is_now(&self, basis: &Basis, cx: &App) -> bool {
        let document = self.document.read(cx);
        *document.shapes() == basis.shapes && document.has(&basis.files, |_| true)
    }

    /// Finds the results that are old, and ends what works with old files.
    fn verify(&mut self, cx: &mut Context<Self>) {
        if self.task.is_some() && !self.is_now(&self.wanted, cx) {
            let (was, then) = (self.is_running(), self.then);
            self.halt(cx);
            self.then = then;
            if was {
                self.trouble = Some("The tests were stopped, since a file was changed.".into());
            }
        }
        let document = self.document.read(cx);
        // Many results are from the same files.
        let mut last: Option<(*const Basis, bool)> = None;
        for ((path, title), own) in &mut self.ended {
            let (basis, at) = (&own.basis, Rc::as_ptr(&own.basis));
            let models = match last {
                Some((last, same)) if last == at => same,
                _ => {
                    *document.shapes() == basis.shapes && document.has(&basis.files, File::is_model)
                }
            };
            last = Some((at, models));
            let test = self.tests.iter().find(|own| own.path == *path && own.title == *title);
            let stored = test.and_then(|own| own.stored.as_ref());
            let is_its = |own: &File| own.path == *path || Some(&own.path) == stored;
            own.old = !(models && document.has(&basis.files, is_its));
        }
    }

    /// Reads the files again when nobody has typed for a moment, if they are others.
    fn look(&mut self, cx: &mut Context<Self>) {
        if self.document.read(cx).tests().is_empty() {
            // There is nothing to load an engine for.
            if !self.listed.is_empty() {
                self.forget(cx);
            }
            return;
        }
        if self.task.is_some() || self.ready && self.is_now(&self.basis, cx) {
            return;
        }
        self.pausing = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = own.update(cx, |own, cx| {
                if own.task.is_none() {
                    own.work([], cx);
                }
            });
        });
    }

    /// Asks the window to put everything into the text before tests run.
    fn want(&mut self, which: Which, cx: &mut Context<Self>) {
        self.asked = Some(which);
        cx.emit(Wish::Begin);
    }

    /// Runs what waits for that. `about` is when a run of the model ends, and what it shows.
    pub fn begin(&mut self, about: (String, Vec<String>), cx: &mut Context<Self>) {
        let Some(which) = self.asked.take() else { return };
        (self.about, self.trouble) = (about, None);
        self.halt(cx);
        let step = if which == Which::First { Step::First } else { Step::Choose(which) };
        self.work([step], cx);
    }

    /// Takes back what waits, since the last change was refused.
    pub fn refuse(&mut self) {
        self.asked = None;
    }

    /// Ends the engine in the middle of its work. It cannot hear that somebody wants
    /// something else.
    pub fn halt(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            self.helper.update(cx, |own, _| own.end());
            (self.ready, self.busy) = (false, false);
        }
        self.task = None;
        self.todo.clear();
        (self.runs, self.count, self.then) = (None, (0, 0), false);
        if self.seen.as_ref().is_some_and(|own| own.curve.is_none()) {
            self.seen = None;
        }
    }

    /// Does some steps with the files as they are now, after those that are left.
    fn work(&mut self, steps: impl IntoIterator<Item = Step>, cx: &mut Context<Self>) {
        cx.notify();
        self.todo.extend(steps);
        if self.task.is_some() {
            return;
        }
        self.pausing = Task::ready(());
        if !self.is_now(&self.wanted, cx) {
            let document = self.document.read(cx);
            let (files, shapes) = (document.files(), document.shapes().clone());
            self.wanted = Rc::new(Basis { files, shapes });
        }
        self.task = Some(cx.spawn(async move |own, cx| {
            loop {
                let next = own.update(cx, |own, cx| {
                    let next = own.next(cx);
                    if next.is_none() {
                        own.task = None;
                        (own.runs, own.count) = (None, (0, 0));
                        cx.notify();
                    }
                    next
                });
                let Ok(Some((step, wanted))) = next else { return };
                let answer = wanted.await.ok();
                if own.update(cx, |own, cx| own.hear(&step, answer, cx)).is_err() {
                    return;
                }
            }
        }));
    }

    /// Asks the engine for the next step.
    fn next(&mut self, cx: &mut Context<Self>) -> Option<(Step, Receiver<String>)> {
        cx.notify();
        let step = loop {
            // The first test is for a project that has none, and needs no list.
            let is_first = self.todo.front() == Some(&Step::First);
            if !(is_first || self.ready && Rc::ptr_eq(&self.basis, &self.wanted)) {
                break Step::Open;
            }
            match self.todo.pop_front()? {
                Step::Choose(which) => self.choose(&which),
                own => break own,
            }
        };
        self.runs = None;
        let of = |act: &str, number: usize| {
            let own = &self.tests[number];
            json!({"act": act, "path": own.path, "test": own.number, "case": own.case})
        };
        let files = || -> BTreeMap<&str, &str> {
            self.wanted.files.iter().map(|own| (&*own.path, &*own.text)).collect()
        };
        let action = match &step {
            Step::Open | Step::Choose(_) => json!({"act": "open", "files": files()}),
            Step::Run(number) => {
                self.runs = Some(*number);
                of("run", *number)
            }
            Step::Update(number) => {
                self.runs = Some(*number);
                of("update", *number)
            }
            Step::Curve(number, spot) => {
                let mut own = of("curve", *number);
                own["place"] = json!(spot);
                own
            }
            Step::First => {
                let name = self.document.read(cx).name();
                let (end, names) = &self.about;
                json!({"act": "first", "files": files(), "component": name, "stop": end,
                    "names": names})
            }
        };
        self.busy = true;
        let question = Question::Tests { action, shapes: self.wanted.shapes.clone() };
        Some((step, self.helper.update(cx, |own, cx| own.ask(question, cx))))
    }

    /// Puts the tests that somebody wants into the list of steps.
    fn choose(&mut self, which: &Which) {
        let is_open = |own: &Test| {
            self.ended
                .get(&key(own))
                .is_none_or(|own| own.old || own.answer.status != Status::Passed)
        };
        let is_wanted = |own: &Test| match which {
            Which::All => true,
            Which::File(path) => own.path == *path,
            Which::Open => is_open(own),
            Which::One((path, title)) => own.path == *path && own.title == *title,
            Which::First => false,
        };
        let all = self.tests.iter().enumerate().filter(|own| is_wanted(own.1));
        let steps: Vec<Step> = all.map(|own| Step::Run(own.0)).collect();
        self.count = (steps.len(), 0);
        self.todo.extend(steps);
    }

    /// Takes the answer to a step.
    fn hear(&mut self, step: &Step, answer: Option<String>, cx: &mut Context<Self>) {
        cx.notify();
        self.busy = false;
        let answer: Result<Value, String> = match answer.map(|own| serde_json::from_str(&own)) {
            Some(Ok(own)) => Ok(own),
            Some(Err(problem)) => Err(format!("the answer could not be read: {problem}")),
            None => {
                // The next step begins with a new engine.
                self.ready = false;
                let why = self.helper.read(cx).trouble().unwrap_or("The engine gave no answer");
                Err(why.to_owned())
            }
        };
        let answer = answer.and_then(|own| {
            if own["ok"] == true { Ok(own) } else { Err(said(&answer::messages(&own))) }
        });
        match (step, answer) {
            (Step::Open | Step::Choose(_), Ok(own)) => self.take(answer::files(&own), cx),
            (Step::Run(number), Ok(own)) => self.end(*number, Answer::read(&own)),
            (Step::Update(number), Ok(own)) => self.stored(*number, &own, cx),
            (Step::Run(number) | Step::Update(number), Err(why)) => {
                let own = Answer::broken(&self.tests[*number], &why);
                self.end(*number, own);
            }
            (Step::Curve(number, spot), answer) => {
                let key = key(&self.tests[*number]);
                let curve = answer.map(|own| Rc::new(Curve::read(&own)));
                let curve = curve.map_err(|why| format!("There is no curve: {why}").into());
                if let Some(own) = &mut self.seen
                    && (&own.key, own.spot) == (&key, *spot)
                {
                    own.curve = Some(curve);
                }
            }
            (Step::First, Ok(own)) => {
                let name = self.document.read(cx).name();
                let path = format!("{}{TESTS}", name.rsplit('.').next().unwrap_or("model"));
                let text = own["text"].as_str().unwrap_or_default().to_owned();
                self.then = true;
                self.document.update(cx, |own, cx| own.add_tests(vec![File { path, text }], cx));
            }
            (Step::First, Err(why)) => {
                self.todo.clear();
                let text = format!("The model has to run before it can have a test: {why}");
                self.trouble = Some(text.into());
            }
            (Step::Open | Step::Choose(_), Err(why)) => {
                // Without the files nothing else is possible.
                self.todo.clear();
                self.trouble = Some(format!("{UNREAD}: {why}").into());
            }
        }
    }

    /// Takes the list of tests.
    fn take(&mut self, listed: Vec<Listed>, cx: &App) {
        self.basis = self.wanted.clone();
        self.ready = true;
        // Why a run ended stays until the next one.
        self.trouble = self.trouble.take().filter(|own| !own.starts_with(UNREAD));
        let tests = listed.iter().flat_map(|own| own.tests.clone()).collect();
        let old = std::mem::replace(&mut self.tests, tests);
        self.listed = listed;
        // What was asked for in the old list has another number now, or is gone.
        let todo = std::mem::take(&mut self.todo);
        self.todo = todo.into_iter().filter_map(|own| self.renumbered(own, &old)).collect();
        let tests = &self.tests;
        let is_there =
            |(path, title): &Key| tests.iter().any(|own| own.path == *path && own.title == *title);
        self.ended.retain(|key, _| is_there(key));
        let is_there = match &self.chosen {
            None => true,
            Some(Chosen::File(path)) => self.listed.iter().any(|own| own.path == *path),
            Some(Chosen::Test(key)) => is_there(key),
        };
        if !is_there {
            self.chosen = None;
        }
        if self.seen.as_ref().is_some_and(|own| !self.ended.contains_key(&own.key)) {
            self.seen = None;
        }
        let document = self.document.read(cx);
        self.replaced.retain(|path, (_, new)| document.text_of(path) == Some(new));
        if std::mem::take(&mut self.then) {
            self.todo.push_back(Step::Choose(Which::All));
        }
    }

    /// A step for the present list that was meant for an old one.
    fn renumbered(&self, step: Step, old: &[Test]) -> Option<Step> {
        let new = |number: usize| self.number(&key(old.get(number)?));
        Some(match step {
            Step::Run(own) => Step::Run(new(own)?),
            Step::Update(own) => Step::Update(new(own)?),
            Step::Curve(own, spot) => Step::Curve(new(own)?, spot),
            own => own,
        })
    }

    fn end(&mut self, number: usize, answer: Answer) {
        let key = key(&self.tests[number]);
        self.count.1 += 1;
        if self.seen.as_ref().is_some_and(|own| own.key == key) {
            self.seen = None;
        }
        let shows = self.chosen == Some(Chosen::Test(key.clone()));
        self.ended.insert(key, Ended { answer, basis: self.basis.clone(), old: false });
        if shows {
            self.see_failure();
        }
    }

    /// Hands over new stored curves.
    fn stored(&mut self, number: usize, own: &Value, cx: &mut Context<Self>) {
        let (Some(path), Some(content)) = (own["path"].as_str(), own["content"].as_str()) else {
            let answer = Answer::read(own);
            if answer.status != Status::Passed {
                let text = "The curves were not stored, since the test needs a run without a \
                            mistake first";
                cx.emit(Wish::Say(text.into()));
            }
            self.end(number, answer);
            return;
        };
        let old = self.document.read(cx).text_of(path).map(str::to_owned);
        self.replaced.insert(path.to_owned(), (old, content.to_owned()));
        self.asked = Some(Which::One(key(&self.tests[number])));
        cx.emit(Wish::Store(path.to_owned(), Some(content.to_owned())));
    }

    /// Runs a test and stores its curves.
    fn update(&mut self, key: &Key, cx: &mut Context<Self>) {
        if let Some(number) = self.number(key).filter(|_| self.task.is_none()) {
            (self.count, self.trouble) = ((1, 0), None);
            self.work([Step::Update(number)], cx);
        }
    }

    /// Brings the stored curves back that were there before the last change.
    fn put_back(&mut self, path: &str, key: Key, cx: &mut Context<Self>) {
        if let Some((old, _)) = self.replaced.remove(path) {
            self.asked = Some(Which::One(key));
            cx.emit(Wish::Store(path.to_owned(), old));
        }
    }

    fn number(&self, key: &Key) -> Option<usize> {
        self.tests.iter().position(|own| own.path == key.0 && own.title == key.1)
    }

    /// Chooses something in the list. A failed test shows its curve.
    fn select(&mut self, chosen: Option<Chosen>, cx: &mut Context<Self>) {
        if self.chosen != chosen {
            self.chosen = chosen;
            self.seen = None;
            self.see_failure();
            self.go_on(cx);
        }
        cx.notify();
    }

    /// Wants the curve of the first check that failed in the chosen test.
    fn see_failure(&mut self) {
        let Some(Chosen::Test(key)) = self.chosen.clone() else { return };
        let Some(own) = self.ended.get(&key).filter(|own| !own.old) else { return };
        let failed = own.answer.checks.iter().find(|own| !own.is_good && own.has_curve);
        if let Some(spot) = failed.map(|own| own.spot) {
            self.see(key, spot);
        }
    }

    /// Wants the curve of a check, before the other tests run.
    fn see(&mut self, key: Key, spot: Spot) {
        let Some(number) = self.number(&key) else { return };
        self.todo.retain(|own| !matches!(own, Step::Curve(..)));
        self.todo.push_front(Step::Curve(number, spot));
        self.seen = Some(Seen { key, spot, curve: None });
    }

    fn go_on(&mut self, cx: &mut Context<Self>) {
        if !self.todo.is_empty() {
            self.work([], cx);
        }
    }

    /// Opens a place in the text.
    fn go(&self, place: &Place, cx: &mut Context<Self>) {
        self.document.update(cx, |own, cx| own.open_file(place, cx));
    }

    /// The report of a file, as `rustscape test` gives it.
    fn report_of(&self, file: &Listed) -> String {
        let ended = file.tests.iter().filter_map(|own| self.ended.get(&key(own)));
        let lines = |own: &Ended| [own.answer.text.clone(), own.mark().to_owned()].concat();
        ended.map(lines).chain([file.text.clone()]).collect()
    }

    /// How many tests passed, failed, could not run, and did not run yet.
    fn counts(&self) -> [usize; 4] {
        let mut counts =
            [0, 0, self.listed.iter().filter(|own| !own.messages.is_empty()).count(), 0];
        for own in &self.tests {
            let status = self.ended.get(&key(own)).map(|own| own.answer.status);
            counts[status.map_or(3, |own| own as usize)] += 1;
        }
        counts
    }

    /// The last line of the report.
    fn summary(&self) -> String {
        let [passed, failed, broken, rest] = self.counts();
        let all = passed + failed + broken;
        let mut text = vec![format!("{all} test{}", if all == 1 { "" } else { "s" })];
        text.push(format!(": {passed} passed, {failed} failed"));
        if broken > 0 {
            text.push(format!(", {broken} could not run"));
        }
        let old = self.ended.values().filter(|own| own.old).count();
        let more = [(rest, "did not run yet"), (old, "old")];
        let more =
            more.iter().filter(|own| own.0 > 0).map(|(count, word)| format!("{count} {word}"));
        let more: Vec<String> = more.collect();
        if !more.is_empty() {
            text.push(format!(" ({})", more.join(", ")));
        }
        text.concat()
    }

    /// The whole report.
    pub fn report(&self) -> String {
        let files: String = self.listed.iter().map(|own| self.report_of(own)).collect();
        format!("{files}\n{}\n", self.summary())
    }
}

fn key(own: &Test) -> Key {
    (own.path.clone(), own.title.clone())
}

/// What some messages say, with what helps.
fn said(messages: &[Message]) -> String {
    let help = messages.first().and_then(|own| own.help.as_ref());
    let help = help.map_or_else(String::new, |own| format!("; {own}"));
    format!("{}{help}", reason(messages.to_vec()))
}

#[cfg(test)]
mod tests;
