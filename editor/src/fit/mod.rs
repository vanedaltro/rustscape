//! Fits of parameters to measurements: tables, what their columns are, the curves of the
//! measurement and of the model together, and the answer.
//!
//! The question belongs to the model and is kept with it, in the form of the file that
//! `rustscape fit` reads. The tables stay in the memory of this window: they are neither
//! kept nor sent anywhere. The fit has an engine of its own, which works in steps.

mod answer;
mod chart;
mod question;
mod rows;
mod side;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{
    AnyWindowHandle, App, AppContext as _, ClickEvent, Context, Entity, EntityId, EventEmitter,
    Focusable as _, SharedString, Subscription, Task, Window,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use serde_json::{Value, json};

use crate::design::Names;
use crate::document::{Document, News, Shape, Shapes, end};
use crate::engine::{Helper, Kind, Message, Model, Plan, Question, read_answer, reason};
use crate::save::Given;
use crate::settings::Settings;
use crate::taking::{Taking, act};
use answer::{Checks, Series, Step, Table};
pub use question::is_meant;
use question::{Problem, Trial, Unknown, Use, Written, WrittenTrial};

/// The name of the question among the settings that are kept with a model.
pub const KEY: &str = "fit";
/// The numbers of questions begin here, so that they differ from those of others.
const FIRST: u64 = 1 << 36;
/// How long nobody may have typed before the question is checked.
const PAUSE: Duration = Duration::from_millis(400);
/// The most bytes of all tables. The engine of a page needs several times as much.
const LARGEST: usize = 16 << 20;
/// The most columns of a table that have fields.
const COLUMNS: usize = 40;
/// The name of a table that somebody has pasted.
const PASTED: &str = "pasted";

/// What the window has to do for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    Say(SharedString),
    /// Begin as soon as the text has the last change: a fit, or only the curves.
    Begin(bool),
    /// The question is another one.
    Changed,
    /// Give somebody the question as a file.
    Save(String),
    /// Give somebody a table that was pasted.
    Table(String, Vec<u8>),
    /// Let somebody choose files.
    Choose,
}

/// Whether a file has a question, or why not, in words.
pub fn is_question(text: &str) -> Result<(), String> {
    Problem::read(text).map(drop)
}

/// Whether a file can have a table.
pub fn is_table(name: &str) -> bool {
    ["csv", "tsv", "txt", "dat", "asc"].contains(&&*end(name))
}

/// Whether two paths can be those of one file, of which one says more about its folders.
/// Browsers say nothing about them.
fn is_same(one: &str, other: &str) -> bool {
    let [one, other] = [one, other].map(|own| format!("/{}", own.replace('\\', "/")));
    one.ends_with(&other) || other.ends_with(&one)
}

/// A field of the question.
struct Field {
    input: Entity<InputState>,
    _heard: Subscription,
}

/// A trial with what is known about its table.
struct Sheet {
    own: Trial<Field>,
    table: Option<Rc<Table>>,
    /// Whether spans, values and texts for gaps are shown.
    more: bool,
}

/// All that an answer depends on.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    plan: Result<Plan, String>,
    /// The uncertain parameters, and the whole question as its file.
    vary: Vec<String>,
    /// How many trials there are.
    trials: usize,
    question: String,
    tables: Shapes,
}

/// The places of trials whose tables are read, and how they are.
type Wanted = (Vec<usize>, String);

/// A fit, or only a comparison.
struct Fit {
    asked: Asked,
    units: Vec<String>,
    series: Rc<Vec<Series>>,
    /// Why there are no curves of the model as it is.
    failed: Option<String>,
    progress: Step,
    /// The last step, when the fit has ended.
    done: Option<Rc<Step>>,
    /// Why there is no answer.
    trouble: Option<SharedString>,
    /// Whether somebody wants it to end with what it has.
    ending: bool,
    /// Whether it looks for parameters.
    finds: bool,
    /// Whether the engine works on it.
    task: Option<Task<()>>,
}

/// The view.
pub struct FitView {
    document: Entity<Document>,
    settings: Entity<Settings>,
    helper: Entity<Helper>,
    window: AnyWindowHandle,
    open: bool,
    vary: Vec<Unknown<Field>>,
    trials: Vec<Sheet>,
    /// The tables, by the names that the trials have for them.
    tables: Shapes,
    /// Where somebody pastes a table.
    paste: Option<Entity<TextareaState>>,
    /// How often somebody has changed the question.
    changes: u64,
    /// The field whose names are proposed.
    picking: Option<EntityId>,
    /// The line whose names are shown, and the one that Enter takes.
    offers: RefCell<Option<(rows::Line, Option<String>)>>,
    /// What the model has, and the text that this is about.
    names: Rc<Names>,
    named: Option<Model>,
    /// The text whose names are known.
    known: Option<Model>,
    /// Why nobody knows the names of the present text, in a whole sentence.
    trouble: Option<SharedString>,
    checks: Checks,
    /// What the last tables were read for.
    read: String,
    asking: Task<()>,
    checking: Task<()>,
    /// What begins as soon as the model and the tables are read: a fit, or only the curves.
    wants: Option<bool>,
    /// Why no fit began.
    refused: Option<SharedString>,
    fit: Option<Fit>,
    /// Whether an answer is gone since something was changed.
    gone: bool,
    taking: Taking,
    _heard: Vec<Subscription>,
}

impl EventEmitter<Wish> for FitView {}

/// The reason in the first message, with what helps.
fn said(messages: &[Message]) -> SharedString {
    let help = messages.first().and_then(|own| own.help.clone());
    let why = reason(messages.to_vec());
    help.map_or(why.clone(), |help| format!("{why}; {help}")).into()
}

/// What a click does to the view.
type Act = Box<dyn Fn(&mut FitView, &mut Window, &mut Context<FitView>)>;

type Heard = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Hears clicks on a button. As one type for all buttons it takes far less room in the
/// page than a listener for each.
fn pressed(cx: &Context<FitView>, act: Act) -> Heard {
    Box::new(cx.listener(move |own, _, window, cx| act(own, window, cx)))
}

/// Reads an answer of the engine, which has what was asked for, or the reasons why not.
fn heard(answer: &str) -> Result<Value, SharedString> {
    let own: Value = serde_json::from_str(answer)
        .map_err(|why| format!("The answer of the engine could not be read: {why}"))?;
    let is_ok = own["ok"].as_bool() == Some(true);
    if is_ok { Ok(own) } else { Err(said(&answer::messages(&own))) }
}

impl FitView {
    pub fn new(
        document: Entity<Document>,
        settings: Entity<Settings>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let heard = vec![
            cx.subscribe(&document, |own, _, news, cx| own.follow(news, cx)),
            cx.observe(&settings, |_, _, cx| cx.notify()),
        ];
        Self {
            document,
            settings,
            helper: cx.new(|_| Helper::of_kind(Kind::Fit, FIRST)),
            window: window.window_handle(),
            open: false,
            vary: Vec::new(),
            trials: Vec::new(),
            tables: Shapes::default(),
            paste: None,
            changes: 0,
            picking: None,
            offers: RefCell::default(),
            names: Rc::default(),
            named: None,
            known: None,
            trouble: None,
            checks: Checks::default(),
            read: String::new(),
            asking: Task::ready(()),
            checking: Task::ready(()),
            wants: None,
            refused: None,
            fit: None,
            gone: false,
            taking: Taking::default(),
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
        if open {
            self.check(cx);
        }
        cx.notify();
    }

    /// Whether a fit goes on.
    pub fn is_fitting(&self) -> bool {
        self.fit.as_ref().is_some_and(|own| own.task.is_some())
    }

    fn follow(&mut self, news: &News, cx: &mut Context<Self>) {
        if let Some(done) = self.taking.hear(news, &self.document, cx) {
            cx.emit(Wish::Say(match done {
                Ok(()) => "The values are in the text. Undo takes them back".into(),
                Err(why) => format!("The values are not in the text. {why}").into(),
            }));
        } else if matches!(news, News::Messages) {
            self.look(cx);
        } else {
            return;
        }
        self.verify(cx);
        cx.notify();
    }

    fn unit(&self, name: &str) -> Option<String> {
        self.names.find(name).map(|own| own.unit.clone())
    }

    /// The question as texts.
    fn written(&self, cx: &gpui::App) -> Written {
        let text = |own: &Field| own.input.read(cx).value().to_string();
        let problem = Problem {
            vary: self.vary.iter().map(|own| own.map(&mut |own| text(own))).collect(),
            trials: self.trials.iter().map(|own| own.own.map(&mut |own| text(own))).collect(),
        };
        problem.written(&|name| self.unit(name))
    }

    /// The question as the file that the command line reads. It is empty if there is no
    /// question.
    pub fn file(&self, cx: &gpui::App) -> String {
        self.written(cx).file()
    }

    /// What tells whether somebody has changed the question.
    pub fn mark(&self) -> u64 {
        self.changes
    }

    /// Takes a question from a file. An empty text is none. Tables that are open stay.
    ///
    /// The error is why it is no question, and then the present one stays.
    pub fn take(
        &mut self,
        file: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let own = if file.is_empty() { Problem::default() } else { Problem::read(file)? };
        let mut make = |text: &String| Self::field(text, window, cx);
        let Problem { vary, trials } = own.map(&mut make);
        self.vary = vary;
        let sheet = |own| Sheet { own, table: None, more: false };
        self.trials = trials.into_iter().map(sheet).collect();
        let open = std::mem::take(&mut self.tables);
        for (name, own) in open.iter() {
            if let Ok(Some(file)) = self.named(name)
                && (file == name || self.tables.get(&file).is_none())
            {
                self.tables.insert(file, own.clone());
            }
        }
        self.read = String::new();
        (self.picking, self.refused) = (None, None);
        self.changed(cx);
        Ok(())
    }

    /// Another model is open. Its question comes with [`Self::take`].
    pub fn forget(&mut self, cx: &mut Context<Self>) {
        self.leave(cx);
        (self.gone, self.paste) = (false, None);
        self.tables = Shapes::default();
        (self.names, self.named, self.trouble) = (Rc::default(), None, None);
        self.known = None;
        self.look(cx);
        cx.notify();
    }

    /// The name that trials have for a table, if there is one. The error is that several
    /// could mean it.
    fn named(&self, name: &str) -> Result<Option<String>, String> {
        let files = || self.trials.iter().map(|own| &own.own.file);
        if files().any(|own| own == name) {
            return Ok(Some(name.to_owned()));
        }
        let mut found: Vec<&String> = files().filter(|own| is_same(own, name)).collect();
        found.dedup();
        match &found[..] {
            [] => Ok(None),
            [one] => Ok(Some((*one).clone())),
            [one, other, ..] => Err(format!(
                "{name} can be {one} and {other}. Open a zip file with their folders and the \
                 question"
            )),
        }
    }

    /// Takes tables that somebody has opened. Those that no trial names become trials. After
    /// an error, everything is as before.
    pub fn take_tables(
        &mut self,
        tables: Given,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut new = Shapes::default();
        for (name, bytes) in tables {
            let file = self.named(&name)?.unwrap_or(name);
            if new.get(&file).is_some() {
                return Err(format!("Two of these files are the table {file}"));
            }
            new.insert(file, Shape::new(bytes));
        }
        // Another table with the same name comes in place of the first one.
        let all = self.tables.with(&new);
        if all.size() > LARGEST {
            let (size, most) = (all.size().div_ceil(1 << 20), LARGEST >> 20);
            return Err(format!(
                "The tables have {size} MB, and the editor takes {most} MB. The command \
                 `rustscape fit MODEL --problem FILE` has no such limit"
            ));
        }
        self.tables = all;
        for (name, _) in new.iter() {
            let mut is_named = false;
            for own in self.trials.iter_mut().filter(|own| own.own.file == name) {
                (own.table, is_named) = (None, true);
            }
            if !is_named {
                let own = Trial::new(name).map(&mut |text: &String| Self::field(text, window, cx));
                self.trials.push(Sheet { own, table: None, more: false });
            }
        }
        self.read = String::new();
        self.changed(cx);
        Ok(())
    }

    /// Takes the text that somebody has pasted as a table.
    fn take_pasted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(own) = &self.paste else { return };
        let text = own.read(cx).value().to_string();
        if text.trim().is_empty() {
            return;
        }
        let names = (1..).map(|own| match own {
            1 => format!("{PASTED}.csv"),
            own => format!("{PASTED}-{own}.csv"),
        });
        let is_free = |own: &String| self.trials.iter().all(|trial| trial.own.file != *own);
        let name = names.into_iter().find(is_free).unwrap_or_default();
        match self.take_tables(vec![(name, text.into_bytes())], window, cx) {
            Ok(()) => self.paste = None,
            Err(why) => cx.emit(Wish::Say(why.into())),
        }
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

    fn add_unknown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let own = Unknown::<String>::default();
        let own = Problem { vary: vec![own], trials: Vec::new() };
        self.vary.extend(own.map(|text| Self::field(text, window, cx)).vary);
        if let Some(own) = self.vary.last() {
            let input = own.name.input.clone();
            input.read(cx).focus_handle(cx).focus(window, cx);
            self.picking = Some(input.entity_id());
        }
        self.changed(cx);
    }

    /// The question was changed.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.changes += 1;
        self.refused = None;
        self.verify(cx);
        cx.emit(Wish::Changed);
        self.check(cx);
        cx.notify();
    }

    /// All that an answer depends on, as it is now.
    fn asked(&self, cx: &gpui::App) -> Asked {
        let model = self.document.read(cx).model();
        // Each run ends with its measurement. Nobody sees these runs.
        let plan = self.settings.read(cx).plan(model, cx).map(|own| Plan {
            stop: "1 s".to_owned(),
            energy: false,
            watch: false,
            pace: None,
            ..own
        });
        let question = self.written(cx);
        Asked {
            plan,
            trials: question.trials.len(),
            question: question.file(),
            vary: question.vary,
            tables: self.tables.clone(),
        }
    }

    /// Forgets the answer if it is not about what is seen now.
    fn verify(&mut self, cx: &mut Context<Self>) {
        if self.fit.as_ref().is_some_and(|own| own.asked != self.asked(cx)) {
            self.gone = self.fit.as_ref().is_some_and(|own| own.trouble.is_none());
            self.leave(cx);
        }
    }

    /// Ends a fit without an answer, and forgets what it has.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.wants = None;
        if self.fit.take().is_some_and(|own| own.task.is_some()) {
            // A step can take long, and the engine hears nothing until its end. It also
            // had other questions, which are asked again.
            self.helper.update(cx, |own, _| own.end());
            (self.asking, self.named, self.read) = (Task::ready(()), None, String::new());
            self.look(cx);
            self.check(cx);
        }
    }

    fn ask(
        &self,
        action: Value,
        shapes: Shapes,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<String> {
        self.helper.update(cx, |own, cx| own.ask(Question::Fit { action, shapes }, cx))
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
        if self.named.as_ref() == Some(&model) {
            return;
        }
        self.named = Some(model.clone());
        let action = json!({"act": "names", "plan": {"text": model.text, "files": model.files}});
        let wanted = self.ask(action, model.shapes.with(&self.tables), cx);
        self.asking = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                let trouble = match answer.map(|own| read_answer::<Names>(&own)) {
                    Some(Ok(names)) if names.ok => {
                        own.names = Rc::new(names);
                        own.known.clone_from(&own.named);
                        None
                    }
                    Some(Ok(names)) => {
                        let why = said(&names.messages);
                        Some(format!("The text has a mistake, so a fit cannot begin. {why}"))
                    }
                    Some(Err(why)) => Some(why),
                    None => {
                        // The next look tries again.
                        own.named = None;
                        let why = own.silent(cx);
                        let why = why.trim_end_matches('.');
                        Some(format!(
                            "Nothing is known about the model. {why}. Close this view and open \
                             it to try again."
                        ))
                    }
                };
                own.trouble = trouble.map(Into::into);
                own.verify(cx);
                own.check(cx);
                own.go_on(cx);
                cx.notify();
            });
        });
    }

    /// Whether the table of a trial is open.
    fn is_there(&self, trial: &Trial<Field>) -> bool {
        self.tables.get(&trial.file).is_some()
    }

    /// Reads the tables, and looks for mistakes in the question, a moment after the last
    /// change.
    fn check(&mut self, cx: &mut Context<Self>) {
        // What was said about a line is not about another one.
        self.checks = Checks::default();
        self.checking = Task::ready(());
        if !self.open || self.trials.is_empty() && self.vary.is_empty() {
            return;
        }
        let window = self.window;
        self.checking = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PAUSE).await;
            let Ok(wanted) = own.update(cx, |own, cx| own.ask_tables(cx)) else { return };
            if let Some((places, wanted)) = wanted {
                let answer = wanted.await.ok();
                let done = cx.update_window(window, |_, window, cx| {
                    own.update(cx, |own, cx| own.shown(places, answer, window, cx))
                });
                if !matches!(done, Ok(Ok(()))) {
                    return;
                }
            }
            let wanted = own.update(cx, |own, cx| {
                own.go_on(cx);
                let model = own.known.clone().filter(|_| own.trouble.is_none())?;
                let plan = own.asked(cx).plan.ok()?;
                let question = json!(own.written(cx)).to_string();
                let action = json!({"act": "check", "plan": plan, "question": question});
                Some(own.ask(action, model.shapes.with(&own.tables), cx))
            });
            let Ok(Some(wanted)) = wanted else { return };
            let Ok(answer) = wanted.await else { return };
            let _ = own.update(cx, |own, cx| {
                own.checks = heard(&answer).map_or_default(|own| Checks::read(&own));
                cx.notify();
            });
        });
    }

    /// Asks how the tables are understood, if they are other ones or are read in another
    /// way. The first result has the trials that it is about.
    fn ask_tables(&self, cx: &mut Context<Self>) -> Option<(Wanted, oneshot::Receiver<String>)> {
        let mut places = Vec::new();
        let mut trials = Vec::new();
        for (place, own) in self.written(cx).trials.into_iter().enumerate() {
            if self.tables.get(&own.file).is_some() {
                places.push(place);
                let WrittenTrial { file, reading, .. } = own;
                trials.push(WrittenTrial { file, reading, ..WrittenTrial::default() });
            }
        }
        let question = json!({"trials": trials}).to_string();
        if trials.is_empty() || question == self.read {
            return None;
        }
        let action = json!({"act": "tables", "question": question});
        // The engine keeps the CAD files of the model.
        let shapes = self.document.read(cx).model().shapes.with(&self.tables);
        Some(((places, question), self.ask(action, shapes, cx)))
    }

    /// Shows how the tables are understood.
    fn shown(
        &mut self,
        (places, question): Wanted,
        answer: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let read = answer.map_or_else(|| Err(self.silent(cx)), |own| heard(&own));
        let trouble = read.as_ref().err().map(ToString::to_string);
        let read = read.unwrap_or_default();
        let mut tables = read["tables"].as_array().into_iter().flatten().map(Table::read);
        // A later change of the question can come before the answer, and asks again.
        self.read = if trouble.is_some() { String::new() } else { question };
        for place in places {
            let table = match &trouble {
                None => tables.next().unwrap_or_default(),
                Some(_) => Table { trouble: trouble.clone(), ..Table::default() },
            };
            let Some(sheet) = self.trials.get_mut(place) else { continue };
            if table.trouble.is_none() {
                Self::find(&mut sheet.own, &table, window, cx);
            }
            sheet.table = Some(Rc::new(table));
        }
    }

    /// Finds the columns that a question names, and makes fields for all of them.
    fn find(own: &mut Trial<Field>, table: &Table, window: &mut Window, cx: &mut Context<Self>) {
        let keys = table.columns.iter().take(COLUMNS).map(|own| &own.key);
        if own.others.is_empty() && own.columns.iter().map(|own| &own.key).eq(keys) {
            return;
        }
        let texts = own.map(&mut |own| own.input.read(cx).value().to_string());
        let mut texts = texts.written(&|_| None).columns;
        let mut columns = Vec::new();
        for column in table.columns.iter().take(COLUMNS) {
            // A name of several columns is none of them.
            let is_one = table.columns.iter().filter(|own| own.title == column.title).count() < 2;
            let title = if is_one { &column.title } else { &column.key };
            let found = (texts.iter().enumerate())
                .find_map(|(number, own)| Some((number, Use::read(own, &column.key, title)?)));
            let own = match found {
                Some((number, own)) => {
                    texts.remove(number);
                    own
                }
                None => Use { key: column.key.clone(), ..Use::default() },
            };
            columns.push(own.map(&mut |text| Self::field(text, window, cx)));
        }
        (own.columns, own.others) = (columns, texts);
    }

    /// Why a fit cannot begin, if this is known before the engine says it.
    fn missing(&self, cx: &gpui::App) -> Option<String> {
        if self.trials.is_empty() {
            return Some("Open a table with measurements first.".to_owned());
        }
        if let Some(own) = self.trials.iter().find(|own| !self.is_there(&own.own)) {
            return Some(format!("The table {} is not open.", own.own.file));
        }
        if self.written(cx).vary.is_empty() {
            return Some("Say first which parameters are uncertain.".to_owned());
        }
        None
    }

    /// Whether the model and all tables are read. Only then the question stays as it is.
    fn is_ready(&self, cx: &gpui::App) -> bool {
        self.known.as_ref() == Some(&self.document.read(cx).model())
            && self.trials.iter().all(|own| own.table.is_some() || !self.is_there(&own.own))
    }

    /// Begins what waited for the model and the tables.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if let Some(finds) = self.wants.take() {
            self.begin(finds, cx);
        }
    }

    /// Begins with the text as it is now: a fit, or only the curves.
    pub fn begin(&mut self, finds: bool, cx: &mut Context<Self>) {
        if self.is_fitting() {
            return;
        }
        (self.wants, self.refused, self.gone) = (None, None, false);
        cx.notify();
        if self.trouble.is_some() {
            return;
        }
        if !self.is_ready(cx) && !self.trials.is_empty() {
            self.wants = Some(finds);
            return;
        }
        let asked = self.asked(cx);
        let plan = match (self.missing(cx), &asked.plan) {
            (Some(why), _) => Err(why),
            (None, own) => own.clone(),
        };
        let plan = match plan {
            Ok(own) => own,
            Err(why) => {
                self.refused = Some(why.into());
                return;
            }
        };
        let shapes = plan.model.shapes.with(&asked.tables);
        let action = json!({"act": "begin", "plan": plan, "question": asked.question});
        let wanted = self.ask(action, shapes.clone(), cx);
        let task = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let Ok(true) = own.update(cx, |own, cx| own.begun(answer, cx)) else { return };
            loop {
                let wanted = own.update(cx, |own, cx| {
                    let fit = own.fit.as_ref()?;
                    let act = match (fit.finds, fit.ending) {
                        (false, _) => "drop",
                        (true, false) => "advance",
                        (true, true) => "finish",
                    };
                    Some(own.ask(json!({"act": act}), shapes.clone(), cx))
                });
                let Ok(Some(wanted)) = wanted else { return };
                let answer = wanted.await.ok();
                if !own.update(cx, |own, cx| own.advanced(answer, cx)).unwrap_or(false) {
                    return;
                }
            }
        });
        self.fit = Some(Fit {
            asked,
            units: Vec::new(),
            series: Rc::default(),
            failed: None,
            progress: Step::default(),
            done: None,
            trouble: None,
            ending: false,
            finds,
            task: Some(task),
        });
    }

    /// Reads the answer to a step. Without one, the fit has ended.
    fn step(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> Option<Step> {
        cx.notify();
        let why = match answer.map(|own| heard(&own)) {
            Some(Ok(own)) => return Some(Step::read(&own)),
            Some(Err(why)) => why,
            None => self.silent(cx),
        };
        if let Some(own) = &mut self.fit {
            own.trouble = Some(why);
            own.task = None;
        }
        None
    }

    fn begun(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> bool {
        let Some(step) = self.step(answer, cx) else { return false };
        if let Some(own) = &mut self.fit {
            (own.units, own.series, own.failed) = (step.units, Rc::new(step.series), step.failed);
        }
        true
    }

    /// Takes the answer to a step, and says whether the fit goes on.
    fn advanced(&mut self, answer: Option<String>, cx: &mut Context<Self>) -> bool {
        let Some(step) = self.step(answer, cx) else { return false };
        let Some(own) = &mut self.fit else { return false };
        if own.finds && !step.done {
            own.progress = step;
            return true;
        }
        own.task = None;
        own.done = own.finds.then(|| Rc::new(step));
        false
    }

    /// Ends the fit with the best parameters so far. If somebody wants that again, the
    /// engine is ended in the middle of a run.
    pub fn halt(&mut self, cx: &mut Context<Self>) {
        let Some(own) = self.fit.as_mut().filter(|own| own.task.is_some()) else { return };
        if own.ending || !own.finds {
            self.leave(cx);
            self.refused = Some("The fit was given up in the middle of a run.".into());
        } else {
            own.ending = true;
        }
        cx.notify();
    }

    /// The last step of a fit that has ended.
    fn answer(&self) -> Option<Rc<Step>> {
        self.fit.as_ref()?.done.clone()
    }

    /// Writes the values into the text, as one step for undo.
    fn write(&mut self, cx: &mut Context<Self>) {
        self.verify(cx);
        cx.notify();
        let Some(answer) = self.answer() else { return };
        let acts = answer.values.iter().map(|own| {
            let unit = Some(&*own.unit).filter(|own| !["", "1"].contains(own));
            act(&own.name, &own.value.to_string(), unit)
        });
        match acts.collect::<Result<Vec<_>, _>>() {
            Ok(acts) => self.taking.begin(acts, &self.document, cx),
            Err(why) => {
                cx.emit(Wish::Say(format!("The values are not in the text. {why}").into()));
            }
        }
    }
}
