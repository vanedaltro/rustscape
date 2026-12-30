//! The best design: what may change, what it is for and what must hold, and the
//! search for it.
//!
//! The question belongs to the model and is kept with it, in the form of the file
//! that the command line reads. The search has an engine of its own, which starts
//! when somebody first opens the view, so it goes on beside a run. It works in
//! steps, between which the engine hears what somebody wants. That changes no
//! answer: each step computes what the ones before have not.

mod answer;
mod curve;
mod problem;
mod rows;
mod side;
#[cfg(test)]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{
    AppContext as _, Bounds, Context, Entity, EntityId, EventEmitter, Focusable as _, Pixels,
    SharedString, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::document::{Document, News};
use crate::engine::{Helper, Kind, Message, Model, Plan, Question, read_answer, reason};
use crate::faults::Faults;
use crate::settings::Settings;
use answer::{Answer, Checks, Design, Names, Progress, Step, Units};
use problem::{Problem, Written};

/// The name of the question among the settings that are kept with a model.
pub const KEY: &str = "design";
/// The numbers of questions begin here, so that they differ from those of others.
const FIRST: u64 = 1 << 33;
/// How long nobody may have typed before the question is checked.
const PAUSE: Duration = Duration::from_millis(400);
/// Seconds that a step of the search should take. Between two steps, the engine
/// hears that it should end, and the window learns how far it is.
const STEP: f64 = 0.25;

/// A run of the model of a search with the values of a design.
#[derive(Clone, Debug, PartialEq)]
pub struct Trial {
    pub model: Model,
    pub parameters: Vec<(String, String)>,
    /// Names, numbers and units.
    pub inputs: Vec<(String, f64, Option<String>)>,
    pub title: SharedString,
}

/// What the window has to do for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Say(SharedString),
    /// Begin the search as soon as the text has the last change.
    Search,
    /// The question is another one.
    Changed,
    /// Run the model with the values of a design.
    Curves(Box<Trial>),
    /// Give somebody the question as a file.
    Save(String),
}

/// Whether a file has a question, or why not, in words.
pub fn is_question(text: &str) -> Result<(), String> {
    Problem::read(text).map(drop)
}

/// Whether somebody meant a file to have a question, also if it has mistakes.
pub fn is_meant(file: &[u8]) -> bool {
    let all = serde_json::from_slice::<serde_json::Map<String, Value>>(file).unwrap_or_default();
    let text = String::from_utf8_lossy(file);
    all.contains_key("vary")
        || all.contains_key("goals")
        || Problem::read(&text).is_ok_and(|own| !own.is_empty())
}

/// A field of the question.
struct Field {
    input: Entity<InputState>,
    _heard: Subscription,
}

/// How many runs the next step should have.
#[derive(Clone, Debug)]
struct Pace {
    /// How many can go on at the same time.
    least: usize,
    runs: usize,
    /// Seconds for one new run, or more than any if this is not known.
    each: f64,
}

impl Pace {
    fn new(least: usize) -> Self {
        Self { least, runs: least, each: f64::INFINITY }
    }

    /// After a step with so many new runs that took so many seconds.
    fn next(&mut self, new: usize, took: f64) -> usize {
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let new = new.max(1) as f64;
        self.each = self.each.min((took / new).max(1e-6));
        // What was computed before is only gone through again. It may need as long
        // as what is new, but no longer, or a long search would take much longer.
        let again = took - self.each * new;
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "in range")]
        let wanted = (STEP.max(again) / self.each).clamp(1.0, 1e6) as usize;
        self.runs = wanted.clamp(self.least, 2 * self.runs);
        self.runs
    }
}

/// How many designs an engine computes at the same time. A browser has one thread.
fn threads() -> usize {
    if cfg!(target_family = "wasm") {
        return 1;
    }
    std::thread::available_parallelism().map_or(1, usize::from)
}

/// A search with the question that it is about.
struct Search {
    model: Model,
    question: Written,
    /// How the model is run, or why the settings do not say it.
    plan: Result<Plan, String>,
    units: Units,
    progress: Progress,
    /// The answer with its text, when the search has ended.
    answer: Option<(Rc<Answer>, String)>,
    /// Why there is no answer.
    trouble: Option<SharedString>,
    /// Whether somebody wants it to end with what it has.
    ending: bool,
    /// Whether the engine works on it.
    task: Option<Task<()>>,
}

/// The view.
pub struct DesignView {
    document: Entity<Document>,
    settings: Entity<Settings>,
    faults: Entity<Faults>,
    helper: Entity<Helper>,
    open: bool,
    problem: Problem<Field>,
    /// The field whose names are proposed.
    picking: Option<EntityId>,
    /// The line whose names are shown, and the one that Enter takes.
    offers: RefCell<Option<(rows::Line, Option<String>)>>,
    /// What the model has, and the text that this is about.
    names: Rc<Names>,
    asked: Option<Model>,
    /// Why nobody knows the names of the present text, in a whole sentence.
    trouble: Option<SharedString>,
    checks: Checks,
    asking: Task<()>,
    checking: Task<()>,
    /// Why no search began.
    refused: Option<SharedString>,
    search: Option<Search>,
    /// The design that is shown.
    design: usize,
    /// The number of the change that takes a design into the text.
    taking: Option<u64>,
    /// The changes for that while the window goes back to the model from a part of
    /// it.
    waiting: Option<Vec<Value>>,
    /// Where the curve of compromises is.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    _heard: Vec<Subscription>,
}

impl EventEmitter<Wish> for DesignView {}

/// The reason in the first message.
fn said(messages: &[Message]) -> SharedString {
    reason(messages.to_vec()).into()
}

impl DesignView {
    pub fn new(
        document: Entity<Document>,
        settings: Entity<Settings>,
        faults: Entity<Faults>,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = vec![
            cx.subscribe(&document, |own, _, news, cx| own.follow(news, cx)),
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&faults, |_, _, cx| cx.notify()),
        ];
        Self {
            document,
            settings,
            faults,
            helper: cx.new(|_| Helper::of_kind(Kind::Analyses, FIRST)),
            open: false,
            problem: Problem::default(),
            picking: None,
            offers: RefCell::default(),
            names: Rc::default(),
            asked: None,
            trouble: None,
            checks: Checks::default(),
            asking: Task::ready(()),
            checking: Task::ready(()),
            refused: None,
            search: None,
            design: 0,
            taking: None,
            waiting: None,
            bounds: Rc::default(),
            _heard: heard,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Shows the view in place of the diagram, or no longer.
    pub fn show(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        self.look(cx);
        cx.notify();
    }

    /// Whether a search goes on.
    pub fn is_searching(&self) -> bool {
        self.search.as_ref().is_some_and(|own| own.task.is_some())
    }

    fn follow(&mut self, news: &News, cx: &mut Context<Self>) {
        match news {
            // What was wanted of the earlier model is not for this one.
            News::Opened => (self.waiting, self.taking) = (None, None),
            // The window did not go to the model, and nobody expects it later.
            News::Said(why) if self.waiting.take().is_some() => {
                cx.emit(Wish::Say(format!("The design is not in the text. {why}").into()));
            }
            _ => {}
        }
        if self.document.read(cx).is_model()
            && let Some(acts) = self.waiting.take()
        {
            self.change(acts, cx);
        }
        match news {
            News::Messages => self.look(cx),
            News::Done { number, .. } if self.taking == Some(*number) => {
                self.taking = None;
                cx.emit(Wish::Say("The design is in the text. Undo takes it back".into()));
            }
            News::Refused { number, why } if self.taking == Some(*number) => {
                self.taking = None;
                cx.emit(Wish::Say(format!("The design is not in the text. {why}").into()));
            }
            _ => return,
        }
        cx.notify();
    }

    /// The question as texts.
    fn texts(&self, cx: &gpui::App) -> Problem<String> {
        self.problem.map(|own| own.input.read(cx).value().to_string())
    }

    fn unit(&self, name: &str) -> Option<String> {
        self.names.find(name).map(|own| own.unit.clone())
    }

    fn written(&self, cx: &gpui::App) -> Written {
        self.texts(cx).written(&|name| self.unit(name))
    }

    /// The question as the file that the command line reads. It is empty if there
    /// is no question.
    pub fn file(&self, cx: &gpui::App) -> String {
        self.written(cx).file()
    }

    /// What tells two questions apart, whatever is known about the model.
    pub fn mark(&self, cx: &gpui::App) -> String {
        self.texts(cx).written(&|_| None).file()
    }

    /// Takes a question from a file. An empty text is none.
    ///
    /// The error is why it is no question, and then the present one stays.
    pub fn take(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let own = if file.is_empty() { Problem::default() } else { Problem::read(file)? };
        self.problem = own.map(|text| Self::field(text, window, cx));
        self.picking = None;
        self.refused = None;
        self.changed(cx);
        Ok(())
    }

    /// Another model is open. Its question comes with [`Self::take`].
    pub fn forget(&mut self, cx: &mut Context<Self>) {
        self.give_up(cx);
        self.search = None;
        (self.names, self.asked, self.trouble) = (Rc::default(), None, None);
        self.look(cx);
        cx.notify();
    }

    fn field(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Field {
        let text = text.to_owned();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let heard = cx.subscribe_in(&input, window, |own, input, event, window, cx| match event {
            InputEvent::Change => own.changed(cx),
            InputEvent::Focus => {
                own.picking = Some(input.entity_id());
                cx.notify();
            }
            InputEvent::PressEnter { .. } => {
                let first = own.offers.take().and_then(|own| own.1);
                if own.picking.take() == Some(input.entity_id())
                    && let Some(first) = first
                {
                    input.update(cx, |own, cx| own.set_value(first, window, cx));
                    own.changed(cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {}
        });
        Field { input, _heard: heard }
    }

    /// Adds a line, whose first field gets the keyboard.
    fn add(
        &mut self,
        make: impl FnOnce(&mut Problem<Field>, &mut dyn FnMut() -> Field) -> EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut problem = std::mem::take(&mut self.problem);
        let first = make(&mut problem, &mut || Self::field("", window, cx));
        self.problem = problem;
        let mut wanted = None;
        self.problem.map(|own| {
            if own.input.entity_id() == first {
                wanted = Some(own.input.clone());
            }
        });
        if let Some(own) = wanted {
            let focus = own.read(cx).focus_handle(cx);
            focus.focus(window, cx);
            self.picking = Some(first);
        }
        self.changed(cx);
    }

    /// The question was changed.
    fn changed(&mut self, cx: &mut Context<Self>) {
        cx.emit(Wish::Changed);
        self.check(cx);
        cx.notify();
    }

    fn ask(
        &self,
        action: Value,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<String> {
        let question = Question::Design { action, shapes: model.shapes.clone() };
        self.helper.update(cx, |own, cx| own.ask(question, cx))
    }

    /// Why the engine gave no answer.
    fn silent(&self, cx: &gpui::App) -> SharedString {
        let why = self.helper.read(cx).trouble();
        why.unwrap_or("The engine gave no answer").to_owned().into()
    }

    /// Asks what the model has, if somebody looks and the text is another one.
    fn look(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        if !self.open || !document.is_checked() {
            return;
        }
        let model = document.model();
        if self.asked.as_ref() == Some(&model) {
            return;
        }
        self.asked = Some(model.clone());
        let action = json!({"act": "names", "text": model.text, "files": model.files});
        let wanted = self.ask(action, &model, cx);
        self.asking = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                match answer.map(|own| read_answer::<Names>(&own)) {
                    Some(Ok(names)) if names.ok => {
                        own.names = Rc::new(names);
                        own.trouble = None;
                        own.check(cx);
                    }
                    Some(Ok(names)) => {
                        let why = said(&names.messages);
                        let text = "The text has a mistake, so a search cannot begin.";
                        own.trouble = Some(format!("{text} {why}").into());
                    }
                    Some(Err(why)) => own.trouble = Some(why.into()),
                    None => {
                        // The next look tries again.
                        own.asked = None;
                        let why = own.silent(cx);
                        let text = "Nothing is known about the model.";
                        let next = "Close this view and open it to try again.";
                        own.trouble =
                            Some(format!("{text} {}. {next}", why.trim_end_matches('.')).into());
                    }
                }
                cx.notify();
            });
        });
    }

    /// Looks for mistakes in the question, a moment after the last change.
    fn check(&mut self, cx: &mut Context<Self>) {
        // What was said about a line is not about another one, nor what comes later.
        self.checks = Checks::default();
        self.checking = Task::ready(());
        if !self.open || self.trouble.is_some() || self.problem.is_empty() {
            return;
        }
        self.checking = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PAUSE).await;
            let wanted = own.update(cx, |own, cx| {
                let model = own.asked.clone()?;
                let problem = json!(own.written(cx));
                let action = json!({"act": "check", "text": model.text, "files": model.files, "problem": problem});
                Some(own.ask(action, &model, cx))
            });
            let Ok(Some(wanted)) = wanted else { return };
            let Ok(answer) = wanted.await else { return };
            let _ = own.update(cx, |own, cx| {
                own.checks = read_answer(&answer).unwrap_or_default();
                cx.notify();
            });
        });
    }

    /// Why a search cannot begin, if this is known before the engine says it.
    fn missing(&self) -> Option<&'static str> {
        if self.problem.vary.is_empty() {
            return Some("Say first what the search may change.");
        }
        match self.problem.goals.len() {
            0 => Some("Say first what the design is for."),
            1 | 2 => None,
            _ => Some("A design can have one goal or two. Others can be limits."),
        }
    }

    /// How a search runs a model with the present settings.
    fn plan(&self, model: Model, cx: &gpui::App) -> Result<Plan, String> {
        // Nobody sees these runs, and the pace is one of the clock.
        let plan = self.settings.read(cx).plan(model, cx)?;
        Ok(Plan { energy: false, watch: false, pace: None, ..plan })
    }

    /// Begins a search with the text as it is now.
    pub fn begin(&mut self, cx: &mut Context<Self>) {
        if self.is_searching() {
            return;
        }
        self.refused = None;
        cx.notify();
        if let Some(why) = self.missing() {
            self.refused = Some(why.into());
            return;
        }
        let model = self.document.read(cx).model();
        let plan = match self.plan(model.clone(), cx) {
            Ok(own) => own,
            Err(why) => {
                self.refused = Some(why.into());
                return;
            }
        };
        let question = self.written(cx);
        // The answer is the same for any number of threads.
        let action =
            json!({"act": "begin", "plan": plan, "problem": question.file(), "threads": threads()});
        self.design = 0;
        let wanted = self.ask(action, &model, cx);
        let task = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let Ok(true) = own.update(cx, |own, cx| own.begun(answer, cx)) else { return };
            let mut pace = Pace::new(threads());
            let (mut runs, mut before) = (pace.runs, 0);
            loop {
                let begin = cx.background_executor().now();
                let wanted = own.update(cx, |own, cx| {
                    let search = own.search.as_ref()?;
                    let action = json!({"act": "advance", "runs": runs, "finish": search.ending});
                    let model = search.model.clone();
                    Some(own.ask(action, &model, cx))
                });
                let Ok(Some(wanted)) = wanted else { return };
                let answer = wanted.await.ok();
                let took = (cx.background_executor().now() - begin).as_secs_f64();
                let Ok(Some(now)) = own.update(cx, |own, cx| own.advanced(answer, cx)) else {
                    return;
                };
                runs = pace.next(now.saturating_sub(before), took);
                before = now;
            }
        });
        self.search = Some(Search {
            model,
            question,
            plan: Ok(plan),
            units: Units::default(),
            progress: Progress::default(),
            answer: None,
            trouble: None,
            ending: false,
            task: Some(task),
        });
    }

    /// Reads the answer to a step. Without one, the search has ended.
    fn read(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> Option<Step> {
        cx.notify();
        let why = match answer.map(|own| read_answer::<Step>(&own)) {
            Some(Ok(own)) if own.ok => return Some(own),
            // The first one says that all designs failed, and the others say why.
            Some(Ok(own)) if own.messages.len() > 1 => {
                let all = own.messages.iter().take(3).map(|own| &*own.text);
                all.collect::<Vec<_>>().join(". ").into()
            }
            Some(Ok(own)) => said(&own.messages),
            Some(Err(why)) => why.into(),
            None => self.silent(cx),
        };
        if let Some(own) = &mut self.search {
            own.trouble = Some(why);
            own.task = None;
        }
        None
    }

    fn begun(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> bool {
        let Some(step) = self.read(answer, cx) else { return false };
        if let Some(own) = &mut self.search {
            own.units = step.units;
        }
        true
    }

    /// Takes the answer to a step, and says how many runs there were if the search
    /// goes on.
    fn advanced(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> Option<usize> {
        let step = self.read(answer, cx)?;
        let search = self.search.as_mut()?;
        if !step.done {
            let runs = step.progress.runs;
            search.progress = step.progress;
            return Some(runs);
        }
        search.task = None;
        let text = step.answer.unwrap_or_default();
        match read_answer::<Answer>(&text) {
            Ok(own) => search.answer = Some((Rc::new(own), text)),
            Err(why) => search.trouble = Some(why.into()),
        }
        None
    }

    /// Ends the search with the best design so far. If somebody wants that again,
    /// the engine is ended in the middle of a run.
    pub fn halt(&mut self, cx: &mut Context<Self>) {
        let Some(own) = self.search.as_mut().filter(|own| own.task.is_some()) else { return };
        if own.ending {
            self.give_up(cx);
        } else {
            own.ending = true;
        }
        cx.notify();
    }

    fn give_up(&mut self, cx: &mut Context<Self>) {
        if !self.is_searching() {
            return;
        }
        self.helper.update(cx, |own, _| own.end());
        if let Some(own) = &mut self.search {
            own.task = None;
            own.trouble = Some("The search was given up in the middle of a run.".into());
        }
        // The engine also had the question about the model.
        (self.asked, self.checks) = (None, Checks::default());
        self.look(cx);
    }

    fn answer(&self) -> Option<Rc<Answer>> {
        Some(self.search.as_ref()?.answer.as_ref()?.0.clone())
    }

    fn chosen(&self) -> Option<Design> {
        self.answer()?.designs.get(self.design).cloned()
    }

    fn is_input(&self, name: &str) -> bool {
        self.names.inputs.iter().any(|own| own.name == name)
    }

    /// The values of a design as names and texts with units, as after `--set`.
    fn values(&self, design: &Design) -> Vec<(String, String)> {
        let Some(search) = &self.search else { return Vec::new() };
        let all = design.parameters.iter().enumerate().flat_map(|(number, own)| {
            if let Some(part) = &own.part {
                return search.question.part(number, part);
            }
            let (value, unit) = own.exact();
            let text = unit.map_or(value.clone(), |unit| format!("{value} {unit}"));
            vec![(own.name.clone(), text)]
        });
        all.collect()
    }

    /// Runs the model with the values of the design, and of a case if there are
    /// some.
    fn curves(&mut self, case: Option<usize>, cx: &mut Context<Self>) {
        let (Some(search), Some(design)) = (&self.search, self.chosen()) else { return };
        let mut values = self.values(&design);
        let mut title = format!("Design with {}", design.said());
        if let Some(case) = case {
            for (name, text) in search.question.case(case) {
                values.retain(|own| own.0 != name);
                values.push((name, text));
            }
            let name = self.answer().and_then(|own| own.cases.get(case).cloned());
            title = format!("{title}, {}", name.unwrap_or_default());
        }
        let (mut parameters, mut inputs) = (Vec::new(), Vec::new());
        for (name, text) in values {
            let number = problem::split(&text)
                .filter(|_| self.is_input(&name))
                .and_then(|(number, unit)| Some((number.parse::<f64>().ok()?, unit)));
            match number {
                Some((number, unit)) => {
                    let unit = Some(unit.to_owned()).filter(|own| !own.is_empty());
                    inputs.push((name, number, unit));
                }
                None => parameters.push((name, text)),
            }
        }
        let (model, title) = (search.model.clone(), title.into());
        cx.emit(Wish::Curves(Box::new(Trial { model, parameters, inputs, title })));
    }

    /// The changes of the text that make it have the values of the design.
    fn acts(&self, design: &Design) -> Result<Vec<Value>, String> {
        let act = |(name, text): (String, String)| {
            // Only a number with a unit is written with it.
            let (value, unit) = match problem::split(&text) {
                Some((number, unit)) if !unit.is_empty() => (number.to_owned(), Some(unit)),
                _ => (text.clone(), None),
            };
            if self.is_input(&name) {
                return Err(format!(
                    "{name} is an input, whose value comes from outside and not from the text"
                ));
            }
            match name.split_once('.') {
                None if !name.contains('(') => {
                    Ok(json!({"act": "value", "parameter": name, "value": value, "unit": unit}))
                }
                Some((block, parameter)) if !name.contains('(') && !parameter.contains('.') => {
                    Ok(json!({"act": "set", "block": block, "parameter": parameter,
                        "value": value, "unit": unit}))
                }
                _ => Err(format!("{name} is not in this text, but in that of a part inside of it")),
            }
        };
        self.values(design).into_iter().map(act).collect()
    }

    /// Writes the values of the design into the text, as one step for undo.
    fn write(&mut self, cx: &mut Context<Self>) {
        let Some(design) = self.chosen() else { return };
        match self.acts(&design) {
            // The design is about the model, also if a part of it is open.
            Ok(acts) if !self.document.read(cx).is_model() => {
                self.waiting = Some(acts);
                self.document.update(cx, |own, cx| own.up(0, cx));
            }
            Ok(acts) => self.change(acts, cx),
            Err(why) => {
                cx.emit(Wish::Say(format!("The design is not in the text. {why}").into()));
            }
        }
        cx.notify();
    }

    fn change(&mut self, acts: Vec<Value>, cx: &mut Context<Self>) {
        let acts = acts.into_iter().map(Into::into).collect();
        self.taking = Some(self.document.update(cx, |own, cx| own.change(acts, cx)));
    }
}
