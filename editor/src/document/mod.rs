//! The model that is open.
//!
//! The text is the only source of everything. It stands in the text editor,
//! which also has the one history for undo. What the engine says about it, the
//! messages and the diagram, is looked up after each pause of typing.
//!
//! # Versions
//!
//! Each change of the text gives it a new version. Everything that the engine
//! says belongs to the version that it was asked about, and an answer about an
//! older one is dropped. Until the next answer, messages move along with the
//! text, and the diagram stays as it was.
//!
//! # Changes through the diagram
//!
//! [`Document::change`] asks the engine what an action means for the text, and
//! writes that into the text editor as one step of its history. To take it back,
//! give the action `Undo` to the text editor, as a key in it does.

mod help;
mod span;

use std::collections::{BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Task, Window,
};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{EditorState, InputEvent, RopeExt as _, TabSize};
use lsp_types::{Range as Lines, TextEdit};
use serde_json::Value;

use crate::engine::{
    Changed, Check, Drawing, Edit, Helper, Message, Question, Sheet, Subject, read_answer,
};
use crate::scape;
use span::Step;

/// How long nobody may have typed before the text is looked at.
const PAUSE: Duration = Duration::from_millis(300);
/// The path of a text that does not say what it defines.
const UNNAMED: &str = "model.scape";

/// What has changed. The document has the news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The messages, or how far looking for them is.
    Messages,
    /// The diagram, or whether it belongs to the present text.
    Diagram,
    /// A change through the diagram was not made, for this reason.
    Refused(SharedString),
}

/// A diagram with the version of the text that it belongs to.
#[derive(Clone, Debug)]
struct Drawn {
    version: u64,
    sheet: Rc<Sheet>,
}

/// A text with everything that is known about it.
pub struct Document {
    text: Entity<EditorState>,
    helper: Entity<Helper>,
    /// The text of the present version.
    now: String,
    version: u64,
    path: String,
    /// The component whose diagram is shown, or nothing for the text itself.
    component: Option<String>,
    /// What is wrong with the text, and the version that it is from.
    messages: Vec<Message>,
    checked: Option<u64>,
    /// What the last run said.
    run: Vec<Message>,
    /// The last good diagram of the text.
    own: Option<Drawn>,
    /// The diagram of `component`.
    other: Option<Drawn>,
    /// Why the present text has no diagram, if this is so.
    undrawn: Option<SharedString>,
    /// Changes through the diagram that wait for the one before.
    changes: VecDeque<Value>,
    /// Why there is no help, if this is so.
    trouble: Option<SharedString>,
    pausing: Task<()>,
    checking: Task<()>,
    drawing: Task<()>,
    changing: Option<Task<()>>,
    _heard: Subscription,
}

impl EventEmitter<News> for Document {}

impl Document {
    /// Opens a text.
    pub fn new(text: &str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let own = cx.weak_entity();
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(scape::NAME)
                .line_number(true)
                .soft_wrap(false)
                .folding(false)
                .tab_size(TabSize { tab_size: 4, hard_tabs: false })
                .default_value(text.to_owned());
            editor.set_highlighter_factory(scape::factory(), cx);
            help::attach(&mut editor, &own);
            editor
        });
        let heard = cx.subscribe(&editor, |own, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                own.changed(cx);
            }
        });
        let now = editor.read(cx).value().to_string();
        let mut own = Self {
            text: editor,
            helper: cx.new(|_| Helper::default()),
            path: path_of(&now).unwrap_or_else(|| UNNAMED.to_owned()),
            now,
            version: 0,
            component: None,
            messages: Vec::new(),
            checked: None,
            run: Vec::new(),
            own: None,
            other: None,
            undrawn: None,
            changes: VecDeque::new(),
            trouble: None,
            pausing: Task::ready(()),
            checking: Task::ready(()),
            drawing: Task::ready(()),
            changing: None,
            _heard: heard,
        };
        own.look(cx);
        own
    }

    /// The text editor.
    pub fn text(&self) -> &Entity<EditorState> {
        &self.text
    }

    /// The text of the present version.
    pub fn now(&self) -> &str {
        &self.now
    }

    fn subject(&self) -> Subject {
        Subject { text: self.now.clone(), path: self.path.clone() }
    }

    /// The text has perhaps changed. Everything that somebody did to it comes
    /// here, by key, by undo, and through the diagram.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let new = self.text.read(cx).value();
        if self.now == new.as_ref() {
            return;
        }
        let step = Step::between(&self.now, &new);
        for own in &mut self.messages {
            own.span = own.span.and_then(|span| step.moved(span));
        }
        // What a run said about a place was about the text that was run.
        self.run.retain(|own| own.span.is_none());
        self.now = new.to_string();
        self.version += 1;
        if let Some(path) = path_of(&self.now) {
            self.path = path;
        }
        // Nobody waits any more for answers about the old text.
        self.checking = Task::ready(());
        self.drawing = Task::ready(());
        self.pausing = cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = own.update(cx, Self::look);
        });
        self.mark(cx);
        cx.emit(News::Messages);
    }

    /// Asks what is wrong with the text and what its diagram is.
    fn look(&mut self, cx: &mut Context<Self>) {
        // A change through the diagram has brought the diagram along.
        if !self.is_current() {
            self.draw(cx);
        }
        let version = self.version;
        let question = Question::Messages(self.subject());
        let wanted = self.helper.update(cx, |own, cx| own.ask(question, cx));
        self.checking = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                if own.version != version {
                    return;
                }
                match own.read::<Check>(answer, cx) {
                    Ok(check) => {
                        own.messages = check.messages;
                        own.checked = Some(version);
                        own.trouble = None;
                        own.mark(cx);
                    }
                    Err(trouble) => own.trouble = Some(trouble),
                }
                cx.emit(News::Messages);
            });
        });
    }

    fn draw(&mut self, cx: &mut Context<Self>) {
        let version = self.version;
        let question =
            Question::Sheet { subject: self.subject(), component: self.component.clone() };
        let wanted = self.helper.update(cx, |own, cx| own.ask(question, cx));
        self.drawing = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                if own.version != version {
                    return;
                }
                match own.read::<Drawing>(answer, cx) {
                    Ok(Drawing { sheet: Some(sheet), .. }) => own.set_sheet(sheet),
                    Ok(Drawing { messages, .. }) => own.undrawn = Some(reason(&messages)),
                    Err(trouble) => own.undrawn = Some(trouble),
                }
                cx.emit(News::Diagram);
            });
        });
    }

    /// Reads an answer, or finds words for why there is none.
    fn read<A: serde::de::DeserializeOwned>(
        &self,
        answer: Option<String>,
        cx: &Context<Self>,
    ) -> Result<A, SharedString> {
        let Some(answer) = answer else {
            let trouble = self.helper.read(cx).trouble();
            return Err(trouble.unwrap_or("The engine gave no answer").to_owned().into());
        };
        read_answer(&answer).map_err(Into::into)
    }

    fn set_sheet(&mut self, sheet: Sheet) {
        let drawn = Some(Drawn { version: self.version, sheet: Rc::new(sheet) });
        *(if self.component.is_none() { &mut self.own } else { &mut self.other }) = drawn;
        self.undrawn = None;
    }

    fn drawn(&self) -> Option<&Drawn> {
        if self.component.is_none() { self.own.as_ref() } else { self.other.as_ref() }
    }

    /// The last good diagram of the component that is shown. It can be older
    /// than the text, see [`Self::is_current`].
    pub fn sheet(&self) -> Option<&Rc<Sheet>> {
        self.drawn().map(|own| &own.sheet)
    }

    /// Whether the diagram belongs to the present text, so that its places are
    /// right.
    pub fn is_current(&self) -> bool {
        self.drawn().is_some_and(|own| own.version == self.version)
    }

    /// Why the present text has no diagram, if this is so.
    pub fn undrawn(&self) -> Option<&SharedString> {
        self.undrawn.as_ref()
    }

    /// The full name of the component whose diagram is shown, or nothing for
    /// what the text defines.
    pub fn shown(&self) -> Option<&str> {
        self.component.as_deref()
    }

    /// The name of what the text defines.
    pub fn name(&self) -> &str {
        self.path.strip_suffix(".scape").unwrap_or(&self.path)
    }

    /// The components whose diagrams can be shown besides that of the text:
    /// those of its parts, and those within the one that is shown.
    pub fn others(&self) -> BTreeSet<String> {
        let sheets = [&self.own, &self.other].into_iter().flatten();
        let blocks = sheets.flat_map(|own| own.sheet.blocks.iter().map(|own| &own.component));
        let names = blocks.chain(&self.component).filter(|own| !own.is_empty());
        names.cloned().collect()
    }

    /// Shows the diagram of a component that the text can use, or that of the
    /// text. A file has only one definition, so the others are for reading.
    pub fn show(&mut self, component: Option<String>, cx: &mut Context<Self>) {
        if self.component == component {
            return;
        }
        self.component = component;
        self.other = None;
        self.undrawn = None;
        if self.is_current() {
            self.drawing = Task::ready(());
        } else {
            self.draw(cx);
        }
        cx.emit(News::Diagram);
    }

    /// Whether the diagram can be changed.
    pub fn can_change(&self) -> bool {
        self.component.is_none()
            && self.is_current()
            && self.sheet().is_some_and(|own| own.editable)
    }

    /// Does something to the diagram and thereby to the text. `action` is an
    /// action of the crate `rustscape-diagram` in JSON. Actions are done one
    /// after the other, each on what the one before has left.
    #[cfg_attr(not(test), expect(dead_code, reason = "the diagram can only be read yet"))]
    pub fn change(&mut self, action: Value, window: &mut Window, cx: &mut Context<Self>) {
        self.changes.push_back(action);
        if self.changing.is_none() {
            self.change_next(window, cx);
        }
    }

    fn change_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.changing = None;
        let Some(action) = self.changes.pop_front() else { return };
        if !self.can_change() {
            self.refuse("The diagram can be changed when it follows the text again".into(), cx);
            return;
        }
        let version = self.version;
        let question = Question::Change { subject: self.subject(), action };
        let wanted = self.helper.update(cx, |own, cx| own.ask(question, cx));
        self.changing = Some(cx.spawn_in(window, async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update_in(cx, |own, window, cx| {
                if own.version != version {
                    own.refuse("The text was changed at the same time".into(), cx);
                    return;
                }
                match own.read::<Changed>(answer, cx) {
                    Ok(Changed { sheet: Some(sheet), edits, .. }) => {
                        own.write(&edits, window, cx);
                        // The diagram of another component can be shown by now.
                        own.own = Some(Drawn { version: own.version, sheet: Rc::new(sheet) });
                        cx.emit(News::Diagram);
                        own.change_next(window, cx);
                    }
                    Ok(Changed { messages, .. }) => own.refuse(reason(&messages), cx),
                    Err(trouble) => own.refuse(trouble, cx),
                }
            });
        }));
    }

    /// Gives up the changes that wait, since they build on each other.
    fn refuse(&mut self, why: SharedString, cx: &mut Context<Self>) {
        self.changes.clear();
        self.changing = None;
        cx.emit(News::Refused(why));
    }

    /// Writes edits into the text as one step for undo.
    fn write(&mut self, edits: &[Edit], window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |text, cx| {
            let place = |at| text.text().offset_to_position(at);
            let lines = |own: &Edit| Lines::new(place(own.start), place(own.end));
            // From the last to the first, so that the places of the others stay.
            let edits: Vec<TextEdit> =
                edits.iter().rev().map(|own| TextEdit::new(lines(own), own.text.clone())).collect();
            text.begin_undo_group();
            text.apply_lsp_edits(&edits, window, cx);
            text.end_undo_group();
        });
        self.changed(cx);
    }

    /// Takes what a run of the text `ran` said, in place of what the last one did.
    pub fn set_run(&mut self, messages: Vec<Message>, ran: &str, cx: &mut Context<Self>) {
        self.run = messages;
        for own in &mut self.run {
            own.span = own.place().and_then(|place| span::word(ran, place));
        }
        if self.now != ran {
            self.run.retain(|own| own.span.is_none());
        }
        self.mark(cx);
        cx.emit(News::Messages);
    }

    /// What is wrong with the text, and then what else the last run said.
    pub fn messages(&self) -> Vec<Message> {
        let known = |own: &&Message| self.messages.iter().all(|other| other.text != own.text);
        self.messages.iter().chain(self.run.iter().filter(known)).cloned().collect()
    }

    /// How the text is, in words.
    pub fn state(&self) -> SharedString {
        if let Some(trouble) = &self.trouble {
            return trouble.clone();
        }
        if self.checked.is_none() {
            return "Loading the help for the text".into();
        }
        let errors = self.messages.iter().filter(|own| own.is_error()).count();
        let others = self.messages.len() - errors;
        let count =
            |count: usize, one: &str| format!("{count} {one}{}", if count == 1 { "" } else { "s" });
        match (errors, others) {
            (0, 0) => "No mistakes".into(),
            (_, 0) => count(errors, "error").into(),
            (0, _) => count(others, "warning").into(),
            _ => format!("{}, {}", count(errors, "error"), count(others, "warning")).into(),
        }
    }

    /// Whether [`Self::state`] and the messages are about the present text.
    pub fn is_checked(&self) -> bool {
        self.checked == Some(self.version)
    }

    /// Underlines the places of all messages.
    fn mark(&self, cx: &mut Context<Self>) {
        let mut found: Vec<_> =
            self.messages().into_iter().filter_map(|own| Some((own.range()?, own))).collect();
        found.sort_by_key(|(range, _)| range.start);
        self.text.update(cx, |text, cx| {
            let rope = text.text().clone();
            let Some(marks) = text.diagnostics_mut() else { return };
            marks.reset(&rope);
            for (range, own) in found {
                let range = span::seen(&self.now, range);
                let severity = if own.is_error() {
                    DiagnosticSeverity::Error
                } else {
                    DiagnosticSeverity::Warning
                };
                let place = |at| rope.offset_to_position(at);
                marks.push(
                    Diagnostic::new(place(range.start)..place(range.end), help::marked(&own))
                        .with_severity(severity),
                );
            }
            cx.notify();
        });
    }

    /// Puts the cursor at a place of the text.
    pub fn go(&self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |text, cx| {
            let place = text.text().offset_to_position(at.min(text.text().len()));
            text.set_cursor_position(place, window, cx);
        });
    }
}

/// The path that belongs to the name in a text.
fn path_of(text: &str) -> Option<String> {
    scape::defined(text).map(|name| format!("{name}.scape"))
}

/// The first message, which says why something was not done.
fn reason(messages: &[Message]) -> SharedString {
    messages.first().map_or_else(|| "No reason is known".into(), |own| own.text.clone().into())
}

#[cfg(test)]
mod tests;
