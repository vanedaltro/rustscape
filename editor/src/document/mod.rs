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
//! [`Document::change`] asks the engine what some actions mean for the text, and
//! writes that into the text editor as one step of its history. Who asked gets a
//! number and hears [`News::Done`] or [`News::Refused`] with it. Actions name
//! blocks and no places in the text, so they can wait until the diagram has
//! caught up with somebody who types. A change that somebody's typing overtakes
//! is asked for once more.
//!
//! # Several files
//!
//! A model can have own components in files of their own. [`Document::enter`] and
//! [`Document::up`] lead to them and to those of the library, which can only be
//! looked at until [`Document::copy_own`] makes an own one of them.

mod files;
mod help;
mod shapes;
mod span;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AppContext as _, Context, Entity, EventEmitter, Focusable as _,
    SharedString, Subscription, Task, Window,
};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{EditorState, InputEvent, Redo, RopeExt as _, TabSize, Undo};
use lsp_types::{Range as Lines, TextEdit};
use serde_json::Value;

use crate::engine::{
    Changed, Check, Drawing, Edit, Entry, Helper, Message, Model, Own, Place, Question, Sheet,
    Subject, read_answer,
};
use crate::scape;
pub use files::{File, TESTS, is_stored, twice};
use files::{Jumps, Level, Stand, defining, innermost};
pub use shapes::{LARGEST, Shape, Shapes, density, end, is_shape, named, plain};
use span::Step;

/// How long nobody may have typed before the text is looked at.
const PAUSE: Duration = Duration::from_millis(300);
/// Why a file with tests has no diagram.
const UNDRAWN: &str = "This is a file of the tests, which has no diagram";
/// The text of a new model.
pub const EMPTY: &str = "component model\nend\n";

/// What has changed. The document has the news.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    /// The messages, or how far looking for them is.
    Messages,
    /// The diagram, or whether it belongs to the present text.
    Diagram,
    /// The change with this number is in the text and in the diagram. These are
    /// the names of new parts, or the new one of a renamed part.
    Done { number: u64, names: Vec<String> },
    /// The change with this number was not made, for this reason.
    Refused { number: u64, why: SharedString },
    /// Another file or another model is about to be opened. Who has something
    /// that is not in the text yet can still ask for a change.
    Leaving,
    /// Another model is opened now. Its text and its messages come next.
    Opened,
    /// This part is to be selected in the diagram, which is there now.
    Find(String),
    /// Something that somebody wanted was not done, or what was done.
    Said(SharedString),
}

/// Makes an action from the names of new parts.
type Later = Rc<dyn Fn(&[String]) -> Value>;

/// An action of the crate `rustscape-diagram` in JSON.
#[derive(Clone)]
pub enum Act {
    Now(Value),
    /// One that needs the names that the actions before it gave to new parts.
    Later(Later),
}

impl Act {
    pub fn with(make: impl Fn(&[String]) -> Value + 'static) -> Self {
        Self::Later(Rc::new(make))
    }

    /// The action, now that these names are known.
    pub fn action(self, names: &[String]) -> Value {
        match self {
            Self::Now(own) => own,
            Self::Later(make) => make(names),
        }
    }
}

impl From<Value> for Act {
    fn from(own: Value) -> Self {
        Self::Now(own)
    }
}

/// Some actions that are done together or not at all.
struct Change {
    number: u64,
    actions: Vec<Act>,
    /// Whether somebody's typing has already overtaken it.
    again: bool,
    /// The file that it is for, see [`Document::visit`].
    visit: u64,
}

/// Something that waits until no change is on its way.
type Wish = Box<dyn FnOnce(&mut Document, &mut Window, &mut Context<Document>)>;

/// What some actions lead to.
struct Outcome {
    /// The edits of each action, in places of the text that the one before left.
    edits: Vec<Vec<Edit>>,
    names: Vec<String>,
    sheet: Option<Sheet>,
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
    /// All files of the model and of its tests. That of the one in the text editor is `now`.
    files: Vec<File>,
    open: usize,
    levels: Vec<Level>,
    jumps: Jumps,
    /// How often another file was opened.
    visit: u64,
    /// The CAD files that the texts name.
    shapes: Shapes,
    /// The files as they were opened or saved.
    clean: (Vec<File>, Shapes),
    /// The component whose diagram is shown, or nothing for the text itself.
    component: Option<String>,
    /// What is wrong with the text, and the version that it is from.
    messages: Vec<Message>,
    checked: Option<u64>,
    /// What the last run said, and the files that it ran.
    run: Vec<Message>,
    ran: Vec<File>,
    /// The last good diagram of the text.
    own: Option<Drawn>,
    /// The diagram of `component`.
    other: Option<Drawn>,
    /// Why a version of the text has no diagram, if this is so.
    undrawn: Option<(u64, SharedString)>,
    /// Changes through the diagram that wait for the one before.
    changes: VecDeque<Change>,
    /// What comes after them.
    wishes: Vec<Wish>,
    /// A part that is shown as soon as there is a diagram.
    wanted: Option<(usize, String)>,
    /// The number of the last change.
    last: u64,
    window: AnyWindowHandle,
    /// Why there is no help, if this is so.
    trouble: Option<SharedString>,
    /// Whether the last answer about the text left out the CAD files.
    without: bool,
    pausing: Task<()>,
    checking: Task<()>,
    drawing: Task<()>,
    changing: Option<Task<()>>,
    _heard: [Subscription; 2],
}

impl EventEmitter<News> for Document {}

impl Document {
    /// Opens a model. The first file is the one that runs.
    pub fn new(
        files: Vec<File>,
        shapes: Shapes,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let own = cx.weak_entity();
        let editor = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(scape::NAME)
                .line_number(true)
                .soft_wrap(false)
                .folding(false)
                .tab_size(TabSize { tab_size: 4, hard_tabs: false })
                .default_value(files[0].text.clone());
            editor.set_highlighter_factory(scape::factory(), cx);
            help::attach(&mut editor, &own);
            editor
        });
        let heard = cx.subscribe(&editor, |own, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                own.changed(cx);
            }
        });
        // A click on a proposal takes the keyboard to the menu, and the text gets it
        // back only with the word. What is typed at once must not go to the menu.
        let handle = editor.focus_handle(cx);
        let left = cx.on_blur(&handle, window, |own: &mut Self, window, cx| {
            if own.text.read(cx).completion_menu_state().open {
                own.text.update(cx, |own, cx| own.focus(window, cx));
            }
        });
        let now = editor.read(cx).value().to_string();
        let mut own = Self {
            text: editor,
            helper: cx.new(|_| Helper::default()),
            path: files[0].path.clone(),
            now,
            clean: (files.clone(), shapes.clone()),
            shapes,
            files,
            open: 0,
            levels: Vec::new(),
            jumps: Jumps::default(),
            visit: 0,
            version: 0,
            component: None,
            messages: Vec::new(),
            checked: None,
            run: Vec::new(),
            ran: Vec::new(),
            own: None,
            other: None,
            undrawn: None,
            changes: VecDeque::new(),
            wishes: Vec::new(),
            wanted: None,
            last: 0,
            window: window.window_handle(),
            trouble: None,
            without: false,
            pausing: Task::ready(()),
            checking: Task::ready(()),
            drawing: Task::ready(()),
            changing: None,
            _heard: [heard, left],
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

    /// Who asks the engine for everything beside the runs.
    pub fn helper(&self) -> &Entity<Helper> {
        &self.helper
    }

    fn subject(&self) -> Subject {
        let files = self.others_than(self.open);
        Subject {
            text: self.now.clone(),
            path: self.path.clone(),
            files,
            shapes: self.shapes.clone(),
        }
    }

    /// The texts of all files but one, by their paths.
    fn others_than(&self, number: usize) -> BTreeMap<String, String> {
        let all = self.files.iter().enumerate();
        let others = all.filter(|(at, own)| *at != number && own.is_model());
        let text = |at: usize| if at == self.open { &self.now } else { &self.files[at].text };
        others.map(|(at, own)| (own.path.clone(), text(at).clone())).collect()
    }

    /// All files of the model, and those of its tests. The first one runs.
    pub fn files(&self) -> Vec<File> {
        let mut files = self.files.clone();
        files[self.open] = File { path: self.path.clone(), text: self.now.clone() };
        files
    }

    /// The text of a file, if there is one with this path.
    pub fn text_of(&self, path: &str) -> Option<&str> {
        let at = self.files.iter().position(|own| own.path == path)?;
        Some(if at == self.open { &self.now } else { &self.files[at].text })
    }

    /// Whether the files of a kind are still these.
    pub fn has(&self, files: &[File], is_meant: impl Fn(&File) -> bool) -> bool {
        let old = files.iter().filter(|own| is_meant(own));
        let now = self.files.iter().filter(|own| is_meant(own));
        let text = |own: &File| self.text_of(&own.path) == Some(&own.text);
        old.clone().count() == now.clone().count()
            && old.zip(now).all(|(old, now)| old.path == now.path && text(old))
    }

    /// What runs.
    pub fn model(&self) -> Model {
        let text = if self.open == 0 { &self.now } else { &self.files[0].text };
        Model { text: text.clone(), files: self.others_than(0), shapes: self.shapes.clone() }
    }

    /// Whether somebody has changed the model since it was opened or saved.
    pub fn is_changed(&self) -> bool {
        // Stored curves can be long, so nothing is copied for this.
        self.shapes != self.clean.1 || !self.has(&self.clean.0, |_| true)
    }

    /// The CAD files of the model.
    pub fn shapes(&self) -> &Shapes {
        &self.shapes
    }

    /// The model is in a file now, or somewhere else where it is safe.
    pub fn set_clean(&mut self, files: Vec<File>, shapes: Shapes) {
        self.clean = (files, shapes);
    }

    /// The text has perhaps changed. Everything that somebody did to it comes
    /// here, by key, by undo, and through the diagram.
    fn changed(&mut self, cx: &mut Context<Self>) {
        let new = self.text.read(cx).value();
        if self.now == new.as_ref() {
            return;
        }
        // Undo and redo can lead to another file.
        if let Some(stand) = self.jumps.crossed(&self.now, &new) {
            self.adopt(stand, cx);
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
        if let Some(path) = self.files[self.open].path_with(&self.now) {
            // Its name is also that of the level that is shown.
            let old = self.files[self.open].name();
            for own in self.levels.iter_mut().filter(|own| own.component == old) {
                own.component = files::name(&path);
            }
            self.files[self.open].path.clone_from(&path);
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
        if !self.files[self.open].is_model() {
            // The panel with the tests says what is wrong with it.
            self.undrawn = Some((self.version, UNDRAWN.into()));
            self.messages.clear();
            self.checked = Some(self.version);
            self.mark(cx);
            cx.emit(News::Messages);
            cx.emit(News::Diagram);
            self.go_on(cx);
            return;
        }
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
                        own.without = own.helper.read(cx).is_without_shapes();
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
                let window = own.window;
                match own.read::<Drawing>(answer, cx) {
                    Ok(Drawing { sheet: Some(sheet), .. }) => own.set_sheet(sheet),
                    Ok(Drawing { messages, .. }) => {
                        own.undrawn = Some((version, reason(&messages)));
                    }
                    Err(trouble) => own.undrawn = Some((version, trouble)),
                }
                cx.emit(News::Diagram);
                own.go_on(cx);
                if own.wanted.is_some() {
                    let own = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = window.update(cx, |_, window, cx| {
                            let _ = own.update(cx, |own, cx| own.show_wanted(window, cx));
                        });
                    });
                }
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
        self.undrawn.as_ref().map(|(_, why)| why)
    }

    /// The full name of the component whose diagram is shown, or nothing for
    /// what the text defines.
    pub fn shown(&self) -> Option<&str> {
        self.component.as_deref()
    }

    /// The name of the model that runs.
    pub fn name(&self) -> String {
        self.files[0].name()
    }

    /// Whether the diagram shows the model itself, and nothing in it.
    pub fn is_model(&self) -> bool {
        self.levels.is_empty()
    }

    /// The names on the way to what the diagram shows, beginning with the model.
    pub fn way(&self) -> Vec<String> {
        let below = self.levels.iter().map(|own| own.component.clone());
        std::iter::once(self.name()).chain(below).collect()
    }

    /// What stands before the names of the parts that are shown, in the names of
    /// the results. Nothing is known if somebody has chosen a component by its name.
    pub fn prefix(&self) -> Option<String> {
        self.levels.iter().map(|own| Some(format!("{}.", own.part.as_ref()?))).collect()
    }

    /// What the engine has said about an own component in the diagram. The
    /// catalogue does not know those.
    pub fn entry(&self, component: &str) -> Option<&Rc<Entry>> {
        self.sheet()?.own.iter().find(|own| own.name == component)
    }

    /// The names of the own components beside the model.
    pub fn own(&self) -> Vec<String> {
        self.files.iter().skip(1).filter(|own| own.is_model()).map(File::name).collect()
    }

    /// The names of the files with tests, which can be opened in the same way.
    pub fn tests(&self) -> Vec<String> {
        self.files.iter().filter(|own| own.has_tests()).map(File::name).collect()
    }

    /// Whether the text editor has a file of the tests.
    pub fn is_test(&self) -> bool {
        !self.files[self.open].is_model()
    }

    /// The components whose diagrams can be shown besides the own ones: those of
    /// the parts of the text, and those within the one that is shown.
    pub fn others(&self) -> BTreeSet<String> {
        let sheets = [&self.own, &self.other].into_iter().flatten();
        let blocks = sheets.flat_map(|own| own.sheet.blocks.iter().map(|own| &own.component));
        let is_other = |own: &&String| !own.is_empty() && defining(&self.files, own).is_none();
        blocks.chain(&self.component).filter(is_other).cloned().collect()
    }

    /// Shows the model that runs, or another component that it can use.
    pub fn show(&mut self, component: Option<String>, cx: &mut Context<Self>) {
        let Some(component) = component else { return self.up(0, cx) };
        // The way there is known if a part of what is shown has it.
        let block = self.sheet().and_then(|own| {
            let mut blocks = own.blocks.iter();
            blocks.find(|own| own.component == component).map(|own| own.name.clone())
        });
        match block {
            Some(part) => self.enter(&part, cx),
            None => self.travel(vec![Level { component, part: None }], cx),
        }
    }

    /// Shows what is in a part of the diagram.
    pub fn enter(&mut self, part: &str, cx: &mut Context<Self>) {
        let blocks = self.sheet().into_iter().flat_map(|own| &own.blocks);
        let Some(component) = blocks
            .filter(|own| own.name == part && !own.component.is_empty())
            .map(|own| own.component.clone())
            .next()
        else {
            return;
        };
        let mut levels = self.levels.clone();
        levels.push(Level { component, part: Some(part.to_owned()) });
        self.travel(levels, cx);
    }

    /// Goes back until so many levels below the model are left.
    pub fn up(&mut self, count: usize, cx: &mut Context<Self>) {
        self.travel(self.levels.iter().take(count).cloned().collect(), cx);
    }

    /// Selects a part of the model in its diagram, and puts the cursor at its
    /// declaration. A part of an own component is shown in the diagram of that.
    pub fn find(&mut self, part: &str, cx: &mut Context<Self>) {
        self.wanted = Some((0, part.to_owned()));
        self.up(0, cx);
    }

    /// Opens an own file, if there is one with this path, at a place that the
    /// engine has named.
    pub fn open_file(&mut self, place: &Place, cx: &mut Context<Self>) {
        let Some(number) = self.files.iter().position(|own| own.path == place.file) else {
            return;
        };
        if number != self.open {
            let component = self.files[number].name();
            let level = Level { component, part: None };
            self.travel(if number == 0 { Vec::new() } else { vec![level] }, cx);
        }
        let place = place.clone();
        self.soon(cx, move |own, window, cx| {
            if let Some((start, _)) =
                span::word(&own.now, &place).filter(|_| own.path == place.file)
            {
                own.go(start, window, cx);
            }
        });
    }

    /// Does something when no change is on its way any more. If the last one is
    /// refused, it is not done.
    fn soon(
        &mut self,
        cx: &mut Context<Self>,
        wish: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.emit(News::Leaving);
        self.wishes.push(Box::new(wish));
        self.fulfil(cx);
    }

    fn fulfil(&self, cx: &mut Context<Self>) {
        let (own, window) = (cx.weak_entity(), self.window);
        // Who hears the news may ask for a change before.
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| {
                let _ = own.update(cx, |own, cx| {
                    while !own.is_changing() && !own.wishes.is_empty() {
                        own.wishes.remove(0)(own, window, cx);
                    }
                });
            });
        });
    }

    /// Goes to a component on this way from the model.
    fn travel(&mut self, levels: Vec<Level>, cx: &mut Context<Self>) {
        self.soon(cx, move |own, window, cx| {
            let files = own.files();
            let open = innermost(&files, &levels);
            if open == own.open {
                own.look_at(levels, cx);
            } else if let Some(name) = twice(&files) {
                let text = format!("Two files define {name}. Give one of them another name first");
                cx.emit(News::Said(text.into()));
            } else {
                let shapes = own.shapes.clone();
                own.jump(Stand { files, open, levels, shapes }, false, window, cx);
            }
            own.show_wanted(window, cx);
        });
    }

    /// Shows another diagram beside the same text.
    fn look_at(&mut self, levels: Vec<Level>, cx: &mut Context<Self>) {
        if self.levels == levels {
            return;
        }
        self.levels = levels;
        self.component = self.library();
        self.other = None;
        self.undrawn = None;
        if self.is_current() {
            self.drawing = Task::ready(());
        } else {
            self.draw(cx);
        }
        cx.emit(News::Diagram);
    }

    /// The component that is shown, if it is none of the own ones.
    fn library(&self) -> Option<String> {
        let last = &self.levels.last()?.component;
        defining(&self.files, last).is_none().then(|| last.clone())
    }

    /// Goes to another file or another model, as one step for undo.
    /// `leaves` says that it is another model.
    fn jump(&mut self, after: Stand, leaves: bool, window: &mut Window, cx: &mut Context<Self>) {
        let before = Stand {
            files: self.files(),
            open: self.open,
            levels: self.levels.clone(),
            shapes: self.shapes.clone(),
        };
        if before.text() != after.text() {
            self.text.update(cx, |text, cx| {
                text.begin_undo_group();
                text.replace_all(after.text().to_owned(), window, cx);
                text.end_undo_group();
            });
            self.jumps.add(before, after.clone(), leaves);
        }
        self.adopt(after, cx);
    }

    /// Takes over where somebody is by now. The text editor has the text.
    fn adopt(&mut self, stand: Stand, cx: &mut Context<Self>) {
        stand.text().clone_into(&mut self.now);
        self.path.clone_from(&stand.files[stand.open].path);
        Stand { files: self.files, open: self.open, levels: self.levels, shapes: self.shapes } =
            stand;
        self.component = self.library();
        self.version += 1;
        self.visit += 1;
        (self.own, self.other, self.undrawn) = (None, None, None);
        self.messages.clear();
        self.checked = None;
        self.pausing = Task::ready(());
        self.place_run();
        self.mark(cx);
        cx.emit(News::Diagram);
        cx.emit(News::Messages);
        self.look(cx);
    }

    /// Selects the part that somebody wants to see, once there is its diagram.
    fn show_wanted(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let depth = self.levels.len();
        if !self.is_current() || self.wanted.as_ref().is_none_or(|own| own.0 != depth) {
            return;
        }
        let Some((_, wanted)) = self.wanted.take() else { return };
        let found = |name: &str| {
            let block = self.sheet()?.blocks.iter().find(|own| own.name == name)?;
            Some((block.span, block.component.clone()))
        };
        let (name, rest) = wanted.split_once('.').unwrap_or((&wanted, ""));
        let (name, rest) = if found(&wanted).is_some() { (&*wanted, "") } else { (name, rest) };
        let Some((span, component)) = found(name) else { return };
        if !rest.is_empty() && self.files.iter().any(|own| own.name() == component) {
            self.wanted = Some((depth + 1, rest.to_owned()));
            self.enter(name, cx);
            return;
        }
        if let Some((start, _)) = span {
            self.go(start, window, cx);
        }
        cx.emit(News::Find(name.to_owned()));
    }

    /// Makes an own component of the one that is shown, and uses it in the model.
    /// So it does with those on the way there, since a component of the library
    /// goes on using that of the library.
    pub fn copy_own(&mut self, cx: &mut Context<Self>) {
        self.soon(cx, |own, _, cx| {
            let depth = own
                .levels
                .iter()
                .rposition(|own_level| defining(&own.files, &own_level.component).is_some());
            let depth = depth.map_or(0, |own| own + 1);
            let way: Option<Vec<String>> =
                own.levels[depth..].iter().map(|own| own.part.clone()).collect();
            let Some(way) = way.filter(|own| !own.is_empty()) else {
                let text = "Open it from a part of your model, so that the part can use the copy";
                cx.emit(News::Said(text.into()));
                return;
            };
            let question = Question::Own { subject: own.subject(), way };
            let wanted = own.helper.update(cx, |own, cx| own.ask(question, cx));
            let (version, window) = (own.version, own.window);
            // Changes wait for this as for one of them.
            own.changing = Some(cx.spawn(async move |own, cx| {
                let answer = wanted.await.ok();
                let _ = cx.update_window(window, |_, window, cx| {
                    own.update(cx, |own, cx| {
                        own.changing = None;
                        let said = match own.read::<Own>(answer, cx) {
                            _ if own.version != version => {
                                "Not copied, since the text was changed at that time".into()
                            }
                            Ok(Own { files, .. }) if !files.is_empty() => {
                                own.take_copies(depth, files, window, cx)
                            }
                            Ok(Own { messages, .. }) => {
                                format!("Not copied. {}", reason(&messages)).into()
                            }
                            Err(trouble) => trouble,
                        };
                        own.go_on(cx);
                        // Who waits for the last change hears first if that is refused.
                        cx.emit(News::Said(said));
                        own.fulfil(cx);
                    })
                });
            }));
        });
    }

    /// Adds the files of own copies. The first one is that of the text, and the
    /// others are the levels below `depth`. The result is what was done, in words.
    fn take_copies(
        &mut self,
        depth: usize,
        new: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> SharedString {
        let (mut files, mut levels) = (self.files(), self.levels.clone());
        let copies = new.iter().filter(|(path, _)| *path != self.path);
        for (level, (path, _)) in levels[depth..].iter_mut().zip(copies) {
            level.component = files::name(path);
        }
        for (path, text) in new {
            match files.iter_mut().find(|own| own.path == path) {
                Some(own) => own.text = text,
                None => files.push(File { path, text }),
            }
        }
        let open = innermost(&files, &levels);
        let name = files[open].name();
        let shapes = self.shapes.clone();
        self.jump(Stand { files, open, levels, shapes }, false, window, cx);
        format!("{name} is your own component now").into()
    }

    /// Whether the diagram can be changed, at the latest in a moment.
    pub fn is_changeable(&self) -> bool {
        self.unchangeable().is_none()
    }

    /// Does something to the diagram and thereby to the text, as one step for
    /// undo. Each action is done on what the one before has left. If one is not
    /// possible, none is done. Changes wait for each other. The result is the
    /// number of this one.
    pub fn change(&mut self, actions: Vec<Act>, cx: &mut Context<Self>) -> u64 {
        self.last += 1;
        let visit = self.visit;
        self.changes.push_back(Change { number: self.last, actions, again: false, visit });
        self.go_on(cx);
        self.last
    }

    /// Whether changes were asked for that have no answer yet.
    pub fn is_changing(&self) -> bool {
        self.changing.is_some() || !self.changes.is_empty()
    }

    /// Why the diagram cannot be changed, also not a moment later.
    fn unchangeable(&self) -> Option<SharedString> {
        if self.is_test() {
            return Some(format!("{UNDRAWN}. Go back to the model to change it").into());
        }
        if self.component.is_some() {
            return Some(
                "This component is only to look at. Make your own copy to change it".into(),
            );
        }
        if let Some((version, why)) = &self.undrawn
            && *version == self.version
        {
            let text = "The text has a mistake. When it is right, the diagram can be changed again";
            return Some(format!("{text}. {why}").into());
        }
        let known = self.sheet().filter(|_| self.is_current());
        let locked = known.is_some_and(|own| !own.editable);
        locked.then(|| "This diagram cannot be changed".into())
    }

    /// Does the next change if the diagram belongs to the text. If not, it is on
    /// its way, and this is called again when it is there.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if self.changing.is_some() || self.changes.is_empty() {
            return;
        }
        if let Some(why) = self.unchangeable() {
            self.refuse(&why, cx);
            return;
        }
        if !self.is_current() {
            return;
        }
        let Some(change) = self.changes.pop_front() else { return };
        if change.visit != self.visit {
            self.changes.push_front(change);
            self.refuse(&"Another text was opened before".into(), cx);
            return;
        }
        let actions = change.actions.clone();
        let (version, window) = (self.version, self.window);
        let mut subject = self.subject();
        self.changing = Some(cx.spawn(async move |own, cx| {
            let mut done = Outcome { edits: Vec::new(), names: Vec::new(), sheet: None };
            let mut refused = None;
            for action in actions {
                let action = action.action(&done.names);
                let question = Question::Change { subject: subject.clone(), action };
                let helper = own
                    .update(cx, |own, cx| own.helper.update(cx, |own, cx| own.ask(question, cx)));
                let Ok(wanted) = helper else { return };
                let answer = wanted.await.ok();
                let Ok(answer) = own.update(cx, |own, cx| own.read::<Changed>(answer, cx)) else {
                    return;
                };
                match answer {
                    Ok(Changed { sheet: Some(sheet), edits, names, .. }) => {
                        subject.text = edited(&subject.text, &edits);
                        done.edits.push(edits);
                        done.names.extend(names);
                        done.sheet = Some(sheet);
                    }
                    Ok(Changed { messages, .. }) => refused = Some(reason(&messages)),
                    Err(trouble) => refused = Some(trouble),
                }
                if refused.is_some() {
                    break;
                }
            }
            let _ = cx.update_window(window, |_, window, cx| {
                own.update(cx, |own, cx| {
                    own.changing = None;
                    if own.version != version {
                        // Its actions name parts and no places, so they fit the new
                        // text too. Somebody who goes on typing comes first.
                        if !change.again {
                            own.changes.push_front(Change { again: true, ..change });
                            own.go_on(cx);
                            return;
                        }
                        refused = Some("The text was changed at the same time".into());
                    }
                    if let Some(why) = refused {
                        own.changes.push_front(change);
                        own.refuse(&why, cx);
                    } else {
                        own.finish(change.number, done, window, cx);
                    }
                })
            });
        }));
    }

    fn finish(&mut self, number: u64, done: Outcome, window: &mut Window, cx: &mut Context<Self>) {
        self.write(&done.edits, window, cx);
        if let Some(sheet) = done.sheet {
            // The diagram of another component can be shown by now.
            self.own = Some(Drawn { version: self.version, sheet: Rc::new(sheet) });
            cx.emit(News::Diagram);
        }
        cx.emit(News::Done { number, names: done.names });
        self.go_on(cx);
        if !self.wishes.is_empty() {
            self.fulfil(cx);
        }
    }

    /// Gives up the changes that wait, since they build on each other.
    fn refuse(&mut self, why: &SharedString, cx: &mut Context<Self>) {
        for own in self.changes.drain(..) {
            cx.emit(News::Refused { number: own.number, why: why.clone() });
        }
        if !self.wishes.is_empty() {
            self.wishes.clear();
            self.wanted = None;
            cx.emit(News::Said("Not opened, since the last change was refused".into()));
        }
    }

    /// Takes the last step back, whether it was made in the text or in the diagram.
    pub fn undo(own: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let text = own.read(cx).text.focus_handle(cx);
        text.dispatch_action(&Undo, window, cx);
    }

    /// Makes the last step again that was taken back.
    pub fn redo(own: &Entity<Self>, window: &mut Window, cx: &mut App) {
        let text = own.read(cx).text.focus_handle(cx);
        text.dispatch_action(&Redo, window, cx);
    }

    /// Begins a new model. This is one step for undo.
    #[cfg(test)]
    pub fn renew(&mut self, cx: &mut Context<Self>) {
        self.load(vec![File::new(EMPTY)], Shapes::default(), true, cx);
    }

    /// Opens another model, whose first file runs. This is one step for undo.
    /// If it is not `saved`, somebody is asked before it is left again.
    pub fn load(&mut self, files: Vec<File>, shapes: Shapes, saved: bool, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        self.soon(cx, move |own, window, cx| {
            cx.emit(News::Opened);
            own.clean = (if saved { files.clone() } else { Vec::new() }, shapes.clone());
            own.run.clear();
            own.jump(Stand { files, open: 0, levels: Vec::new(), shapes }, true, window, cx);
        });
    }

    /// The number of the first file whose text names this CAD file. The one in
    /// the text editor comes before the others.
    pub fn naming(&self, path: &str) -> Option<usize> {
        let files = self.files();
        let names = |own: &usize| named(&files[*own].text).iter().any(|own| own == path);
        std::iter::once(self.open).chain(0..files.len()).find(names)
    }

    /// Adds CAD files that the texts name already, or takes some away. This is no
    /// step for undo, since no text changes.
    pub fn set_shapes(&mut self, shapes: Shapes, cx: &mut Context<Self>) {
        if self.shapes == shapes {
            return;
        }
        self.jumps.have(&shapes);
        self.shapes = shapes;
        // What was said about the text was without them.
        self.version += 1;
        self.run.clear();
        self.look(cx);
        cx.emit(News::Messages);
    }

    /// Writes a new text into a file, which had the text `old` when somebody
    /// began with it, and takes other CAD files with it. This is one step for undo.
    /// The file can also be a new one, which is `None` then.
    pub fn take(
        &mut self,
        number: Option<usize>,
        old: String,
        new: String,
        shapes: Shapes,
        cx: &mut Context<Self>,
    ) {
        self.soon(cx, move |own, window, cx| {
            let mut files = own.files();
            let number = number.unwrap_or(files.len());
            if number == files.len() {
                files.push(File::new(new.clone()));
                if let Some(name) = twice(&files) {
                    let text = format!("Not added, since the model has a part {name} already");
                    cx.emit(News::Said(text.into()));
                    return;
                }
            } else if files.get(number).is_none_or(|own| own.text != old) {
                let text = "Not done, since the text was changed at the same time";
                cx.emit(News::Said(text.into()));
                return;
            }
            if number == own.open && own.shapes == shapes {
                let edit = Step::between(&old, &new).edit(&new);
                own.write(&[edit.into_iter().collect()], window, cx);
                return;
            }
            files[number].text = new;
            let levels = match number {
                0 => Vec::new(),
                number => vec![Level { component: files[number].name(), part: None }],
            };
            let is_same = own.shapes != shapes && files == own.files();
            own.jump(Stand { files, open: number, levels, shapes }, false, window, cx);
            if is_same {
                let text = "Took the new file. The text stays the same, so undo does not \
                            bring the old file back";
                cx.emit(News::Said(text.into()));
            }
        });
    }

    /// Adds files of tests to the model and opens the first one of them, which is one step
    /// for undo. One takes the place of another with its path.
    pub fn add_tests(&mut self, new: Vec<File>, cx: &mut Context<Self>) {
        self.soon(cx, move |own, window, cx| {
            let mut files = own.files();
            let first = new.iter().find(|own| own.has_tests()).or(new.first());
            let Some(first) = first.map(|own| own.path.clone()) else { return };
            for new in new {
                match files.iter_mut().find(|own| own.path == new.path) {
                    Some(own) => *own = new,
                    None => files.push(new),
                }
            }
            let open = files.iter().position(|own| own.path == first).unwrap_or(0);
            let levels = vec![Level { component: files[open].name(), part: None }];
            let shapes = own.shapes.clone();
            own.jump(Stand { files, open, levels, shapes }, false, window, cx);
        });
    }

    /// Gives a file with stored curves another content, or takes it away. This is no step
    /// for undo unless it is in the text editor, since that text stays the same.
    pub fn put(
        &mut self,
        path: &str,
        text: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.path == path {
            if let Some(text) = text {
                let edit = Step::between(&self.now, text).edit(text);
                self.write(&[edit.into_iter().collect()], window, cx);
            }
            return;
        }
        self.jumps.put(path, text);
        let (files, levels) = (std::mem::take(&mut self.files), Vec::new());
        let mut stand = Stand { files, open: self.open, levels, shapes: Shapes::default() };
        stand.put(path, text);
        (self.files, self.open) = (stand.files, stand.open);
        cx.emit(News::Messages);
    }

    /// Writes edits into the text as one step for undo.
    fn write(&mut self, all: &[Vec<Edit>], window: &mut Window, cx: &mut Context<Self>) {
        if all.iter().all(Vec::is_empty) {
            return;
        }
        self.text.update(cx, |text, cx| {
            text.begin_undo_group();
            for edits in all {
                let place = |at| text.text().offset_to_position(at);
                let lines = |own: &Edit| Lines::new(place(own.start), place(own.end));
                let edit = |own: &Edit| TextEdit::new(lines(own), own.text.clone());
                // From the last to the first, so that the places of the others stay.
                let edits: Vec<TextEdit> = edits.iter().rev().map(edit).collect();
                text.apply_lsp_edits(&edits, window, cx);
            }
            text.end_undo_group();
            // The beginning of the last line that was changed is what somebody
            // wants to see. Setting the cursor takes the focus along.
            let at = text.text().offset_to_position(text.cursor()).line;
            let line = text.text().slice_line(at as usize).to_string();
            let blank = line.len() - line.trim_start().len();
            let focused = window.focused(cx);
            let column = u32::try_from(blank).unwrap_or(0);
            text.set_cursor_position(lsp_types::Position::new(at, column), window, cx);
            if let Some(own) = focused {
                window.focus(&own, cx);
            }
        });
        self.changed(cx);
    }

    /// Takes what a run of the files `ran` said, in place of what the last one did.
    pub fn set_run(&mut self, messages: Vec<Message>, ran: &[File], cx: &mut Context<Self>) {
        self.run = messages;
        self.ran = ran.to_vec();
        self.place_run();
        if self.ran.iter().all(|own| own.path != self.path || own.text != self.now) {
            // What it said about a place was about another text.
            self.run.retain(|own| own.places.first().is_none_or(|own| own.file != self.path));
        }
        self.mark(cx);
        cx.emit(News::Messages);
    }

    /// Finds the places of what the run said, in the file that is open.
    fn place_run(&mut self) {
        let is_open = |own: &&File| own.path == self.path && own.text == self.now;
        let text = self.ran.iter().find(is_open).map(|own| own.text.as_str());
        for own in &mut self.run {
            let place = own.places.first().filter(|own| own.file == self.path);
            own.span = place.zip(text).and_then(|(place, text)| span::word(text, place));
        }
    }

    /// What is wrong with the text, and then what else the last run said.
    pub fn messages(&self) -> Vec<Message> {
        let known = |own: &&Message| self.messages.iter().all(|other| other.text != own.text);
        let mut all: Vec<Message> =
            self.messages.iter().chain(self.run.iter().filter(known)).cloned().collect();
        for own in all.iter_mut().filter(|own| own.span.is_none()) {
            let place = own.places.first().filter(|own| own.file != self.path);
            let is_own = |place: &&Place| self.files.iter().any(|own| own.path == place.file);
            own.elsewhere = place.filter(is_own).cloned();
        }
        all
    }

    /// How the text is, in words.
    pub fn state(&self) -> SharedString {
        if let Some(trouble) = &self.trouble {
            return trouble.clone();
        }
        if self.is_test() {
            return "A file of the tests. The panel Tests says what is wrong with it".into();
        }
        if self.checked.is_none() {
            return "Loading the help for the text".into();
        }
        if self.without {
            return "The help does without the CAD files, which need too much memory".into();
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

    /// Whether [`Self::state`] names errors. What a run said is not in it.
    pub fn has_errors(&self) -> bool {
        self.messages.iter().any(Message::is_error)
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

/// Why something was not done. The first message says it, or it says that the
/// text would get a mistake and the second one names that.
fn reason(messages: &[Message]) -> SharedString {
    let Some(first) = messages.first() else { return "No reason is known".into() };
    let mut parts = vec![first.text.as_str()];
    match messages.get(1) {
        Some(second) => {
            parts.extend([Some(&*second.text), second.help.as_deref()].into_iter().flatten());
        }
        None => parts.extend(first.help.as_deref()),
    }
    parts.join(". ").into()
}

/// A text after edits, which have the order of their places.
fn edited(text: &str, edits: &[Edit]) -> String {
    let mut new = text.to_owned();
    for own in edits.iter().rev() {
        new.replace_range(own.start..own.end, &own.text);
    }
    new
}

#[cfg(test)]
mod tests;
