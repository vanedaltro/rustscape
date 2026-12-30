//! Radio circuits: S-parameters as curves and on a Smith chart, and the spectrum of a
//! state that repeats.
//!
//! The view takes the place of the diagram. Its engine has a file of its own in a
//! browser, which is loaded with the first question here and never before. The
//! command line can do more, such as power, gain, oscillators and files.

mod chart;
mod question;
mod side;
mod smith;
#[cfg(test)]
mod tests;

use std::cell::Cell;
use std::rc::Rc;

use futures::channel::oneshot;
use gpui::{
    AppContext as _, Bounds, Context, Entity, EventEmitter, FocusHandle, Pixels, ScrollStrategy,
    SharedString, Subscription, Task, UniformListScrollHandle, Window,
};
use gpui_component::input::{InputEvent, InputState};
use serde_json::{Value, json};

use crate::document::{Document, File, News};
use crate::engine::{Helper, Kind, Message, Model, Question as Asked, read_answer, reason};
use question::{Known, Line, MOST_WAVES, Names, Network, Page, Question, Spectrum, State, Wave};

/// The name of the question among the settings that are kept with a model.
pub const KEY: &str = "radio";
/// The numbers of questions begin here, so that they differ from those of others.
const FIRST: u64 = 1 << 34;
/// More curves in one picture have no colours of their own.
const MOST: usize = 5;

/// What the window has to do for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// Compute as soon as the text has the last change.
    Compute,
    /// The question is another one.
    Changed,
    /// Show what is wrong, in these files, or that nothing is wrong any more.
    Messages(Vec<Message>, Vec<File>),
}

/// A field of the question.
struct Field {
    input: Entity<InputState>,
    _heard: Subscription,
}

/// The fields of both questions.
struct Fields {
    from: Field,
    to: Field,
    points: Field,
    tones: [Field; 2],
    harmonics: Field,
    order: Field,
    waves: Vec<Wave<Field>>,
}

/// An answer with what it is about.
struct Found<A> {
    model: Model,
    question: Question,
    answer: A,
}

/// The view.
pub struct RadioView {
    document: Entity<Document>,
    helper: Entity<Helper>,
    open: bool,
    /// What is no field, such as the page. The texts of fields are in `fields`.
    chosen: Question,
    fields: Fields,
    /// The inputs of the model, and the text that this is about.
    inputs: Rc<Vec<Known>>,
    asked: Option<Model>,
    asking: Task<()>,
    /// Whether the engine has not said yet which inputs there are.
    listing: bool,
    /// The page whose answer is computed.
    busy: Option<Page>,
    working: Task<()>,
    /// Why there is no answer, for each page.
    trouble: [Option<SharedString>; 2],
    /// Whether the window shows messages that came from here.
    told: bool,
    network: Option<Found<Network>>,
    /// The numbers of the elements that have a curve.
    shown: Vec<usize>,
    /// The row of the marker.
    row: usize,
    state: Option<Found<State>>,
    spectrum: Option<Rc<Spectrum>>,
    /// Whether the engine still has the state, for other variables.
    kept: bool,
    reading: Task<()>,
    search: Entity<InputState>,
    /// The line of the spectrum with the marker.
    line: usize,
    focus: FocusHandle,
    /// How far the lists of the variables and of the lines are scrolled.
    lists: (UniformListScrollHandle, UniformListScrollHandle),
    /// Where the pictures are.
    places: Places,
    _heard: Vec<Subscription>,
}

type Cells = Rc<Cell<Bounds<Pixels>>>;

#[derive(Default)]
struct Places {
    charts: [Cells; 4],
    smith: Cells,
    lines: Cells,
}

impl EventEmitter<Wish> for RadioView {}

impl RadioView {
    pub fn new(document: Entity<Document>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let question = Question::default();
        let fields = Self::fields(&question, window, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search variables"));
        let heard = vec![
            cx.subscribe(&document, |own, _, news, cx| {
                if matches!(news, News::Messages) {
                    own.look(cx);
                    cx.notify();
                }
            }),
            cx.subscribe(&search, |own, _, event, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => {
                    if let Some(first) = own.variables(cx).first().map(|own| own.name.clone()) {
                        own.read(&first, cx);
                    }
                }
                _ => {}
            }),
        ];
        Self {
            document,
            helper: cx.new(|_| Helper::of_kind(Kind::Radio, FIRST)),
            open: false,
            chosen: question,
            fields,
            inputs: Rc::default(),
            asked: None,
            asking: Task::ready(()),
            listing: false,
            busy: None,
            working: Task::ready(()),
            trouble: [None, None],
            told: false,
            network: None,
            shown: Vec::new(),
            row: 0,
            state: None,
            spectrum: None,
            kept: false,
            reading: Task::ready(()),
            search,
            line: 0,
            focus: cx.focus_handle().tab_stop(true),
            lists: <_>::default(),
            places: Places::default(),
            _heard: heard,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn is_busy(&self) -> bool {
        self.busy.is_some()
    }

    /// Shows the view in place of the diagram, or no longer.
    pub fn show(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        self.look(cx);
        cx.notify();
    }

    fn field(text: &str, hint: &str, window: &mut Window, cx: &mut Context<Self>) -> Field {
        let (text, hint) = (text.to_owned(), hint.to_owned());
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text).placeholder(hint));
        let heard = cx.subscribe(&input, |_, _, event, cx| match event {
            InputEvent::Change => Self::changed(cx),
            InputEvent::PressEnter { .. } => cx.emit(Wish::Compute),
            _ => {}
        });
        Field { input, _heard: heard }
    }

    fn wave(own: &Wave, window: &mut Window, cx: &mut Context<Self>) -> Wave<Field> {
        Wave {
            input: own.input.clone(),
            mean: Self::field(&own.mean, "0", window, cx),
            peak: Self::field(&own.peak, "", window, cx),
            frequency: Self::field(&own.frequency, "1 GHz", window, cx),
            phase: Self::field(&own.phase, "0", window, cx),
        }
    }

    fn fields(own: &Question, window: &mut Window, cx: &mut Context<Self>) -> Fields {
        Fields {
            from: Self::field(&own.from, "1 MHz", window, cx),
            to: Self::field(&own.to, "10 GHz", window, cx),
            points: Self::field(&own.points, "50", window, cx),
            tones: [
                Self::field(&own.tones[0], "1 GHz", window, cx),
                Self::field(&own.tones[1], "none", window, cx),
            ],
            harmonics: Self::field(&own.harmonics, "as usual", window, cx),
            order: Self::field(&own.order, "as usual", window, cx),
            waves: own.waves.iter().map(|own| Self::wave(own, window, cx)).collect(),
        }
    }

    /// The question as it is now.
    fn question(&self, cx: &gpui::App) -> Question {
        let text = |own: &Field| own.input.read(cx).value().to_string();
        let own = &self.fields;
        let wave = |own: &Wave<Field>| Wave {
            input: own.input.clone(),
            mean: text(&own.mean),
            peak: text(&own.peak),
            frequency: text(&own.frequency),
            phase: text(&own.phase),
        };
        Question {
            from: text(&own.from),
            to: text(&own.to),
            points: text(&own.points),
            tones: own.tones.each_ref().map(text),
            harmonics: text(&own.harmonics),
            order: text(&own.order),
            waves: own.waves.iter().map(wave).collect(),
            ..self.chosen.clone()
        }
    }

    /// The question as it is kept with the model. The usual one is empty.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn text(&self, cx: &gpui::App) -> String {
        self.question(cx).text()
    }

    /// Another model is open, with the question that was kept with it.
    pub fn take(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.end(cx);
        let question = Question::read(text);
        self.fields = Self::fields(&question, window, cx);
        self.chosen = question;
        self.trouble = [None, None];
        // A name from another model would leave its list empty.
        self.search.update(cx, |own, cx| own.set_value("", window, cx));
        (self.network, self.state, self.spectrum) = (None, None, None);
        (self.inputs, self.asked, self.told) = (Rc::default(), None, false);
        self.look(cx);
        cx.notify();
    }

    fn changed(cx: &mut Context<Self>) {
        cx.emit(Wish::Changed);
        cx.notify();
    }

    fn turn(&mut self, page: Page, cx: &mut Context<Self>) {
        self.chosen.page = page;
        self.look(cx);
        Self::changed(cx);
    }

    /// Adds a wave for an input, first for one of the model itself.
    fn add_wave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fields.waves.len() >= MOST_WAVES {
            return;
        }
        let question = self.question(cx);
        let last = question.waves.last().map(|own| own.input.clone());
        let input = last.or_else(|| self.first_input()).unwrap_or_default();
        // The second one of two waves mostly has the second tone.
        let [first, second] = &question.tones;
        let is_second = !question.waves.is_empty() && !second.trim().is_empty();
        let frequency = if is_second { second } else { first };
        let own = Wave { input, frequency: frequency.clone(), ..Wave::default() };
        let own = Self::wave(&own, window, cx);
        self.fields.waves.push(own);
        self.look(cx);
        Self::changed(cx);
    }

    fn first_input(&self) -> Option<String> {
        let own = self.inputs.iter().find(|own| !own.name.contains('.'));
        own.or(self.inputs.first()).map(|own| own.name.clone())
    }

    fn ask(
        &self,
        action: Value,
        model: &Model,
        cx: &mut Context<Self>,
    ) -> oneshot::Receiver<String> {
        let question = Asked::Radio { action, shapes: model.shapes.clone() };
        self.helper.update(cx, |own, cx| own.ask(question, cx))
    }

    /// Asks for the inputs of the model, if there is a line with a wave.
    fn look(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        let wanted = self.chosen.page == Page::Spectrum && !self.fields.waves.is_empty();
        if !self.open || !wanted || !document.is_checked() {
            return;
        }
        let model = document.model();
        if self.asked.as_ref() == Some(&model) {
            return;
        }
        self.asked = Some(model.clone());
        self.listing = true;
        let action = json!({"act": "names", "text": model.text, "files": model.files});
        let wanted = self.ask(action, &model, cx);
        self.asking = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                own.listing = false;
                cx.notify();
                let names = answer.and_then(|own| read_answer::<Names>(&own).ok());
                let Some(names) = names else {
                    // The next look tries again.
                    own.asked = None;
                    return;
                };
                // A text with a mistake keeps the names from before it.
                if names.ok {
                    own.inputs = Rc::new(names.inputs);
                    let first = own.first_input();
                    for wave in own.fields.waves.iter_mut().filter(|own| own.input.is_empty()) {
                        wave.input = first.clone().unwrap_or_default();
                    }
                }
            });
        });
    }

    /// Computes what the page is about, with the text as it is now.
    pub fn compute(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let page = self.chosen.page;
        let question = self.question(cx);
        let document = self.document.read(cx);
        let (model, files) = (document.model(), document.files());
        let action = match page {
            Page::Ports => question.sweep(&model),
            Page::Spectrum => question.find(&model),
        };
        self.trouble[page as usize] = None;
        self.busy = Some(page);
        let wanted = self.ask(action, &model, cx);
        self.working = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                own.busy = None;
                match page {
                    Page::Ports => own.swept(answer, model, question, files, cx),
                    Page::Spectrum => own.found(answer, model, question, files, cx),
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    /// Gives up what is computed. The engine cannot hear it, so it is ended.
    fn end(&mut self, cx: &mut Context<Self>) {
        if self.busy.is_none() && self.state.is_none() && self.asked.is_none() {
            return;
        }
        self.helper.update(cx, |own, _| own.end());
        self.working = Task::ready(());
        if let Some(page) = self.busy.take() {
            self.trouble[page as usize] = Some("It was given up.".into());
        }
        self.asked = None;
        self.listing = false;
        // The engine had the state too. What is shown of it stays.
        self.kept = false;
        cx.notify();
    }

    /// Says why there is no answer, here and among the messages, which have places.
    fn refuse(
        &mut self,
        page: Page,
        messages: Vec<Message>,
        files: Vec<File>,
        cx: &mut Context<Self>,
    ) {
        self.trouble[page as usize] = Some(reason(messages.clone()).into());
        self.told = true;
        cx.emit(Wish::Messages(messages, files));
    }

    /// Why the engine gave no answer.
    fn silent(&self, cx: &gpui::App) -> SharedString {
        let why = self.helper.read(cx).trouble();
        why.unwrap_or("The engine gave no answer").to_owned().into()
    }

    /// The messages that came from here are gone, as a run has others now.
    pub fn forget_messages(&mut self) {
        self.told = false;
    }

    /// What was wrong before is right now.
    fn forgive(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.told) {
            cx.emit(Wish::Messages(Vec::new(), Vec::new()));
        }
    }

    fn swept(
        &mut self,
        answer: Option<String>,
        model: Model,
        question: Question,
        files: Vec<File>,
        cx: &mut Context<Self>,
    ) {
        let answer = match answer.map(|own| read_answer::<Network>(&own)) {
            Some(Ok(own)) if own.ok => own,
            Some(Ok(own)) => return self.refuse(Page::Ports, own.messages, files, cx),
            Some(Err(why)) => return self.trouble[0] = Some(why.into()),
            None => return self.trouble[0] = Some(self.silent(cx)),
        };
        self.forgive(cx);
        // Curves and the marker stay where they are for another try.
        let same = self.network.as_ref().is_some_and(|own| own.answer.ports == answer.ports);
        let frequency = self.network.as_ref().and_then(|own| {
            let last = own.answer.frequencies.get(self.row).copied();
            last.filter(|_| same && own.answer.frequencies == answer.frequencies)
        });
        if !same {
            // All of a small circuit, and what the first port sends into a large one.
            let all = answer.elements.iter().enumerate();
            let few = answer.ports.len() <= 2;
            let wanted = all.filter(|(_, own)| few || own.from == 1);
            self.shown = wanted.map(|own| own.0).take(MOST).collect();
        }
        if frequency.is_none() {
            self.row = answer.best();
        }
        self.network = Some(Found { model, question, answer });
    }

    fn found(
        &mut self,
        answer: Option<String>,
        model: Model,
        question: Question,
        files: Vec<File>,
        cx: &mut Context<Self>,
    ) {
        // The engine has no longer the state from before.
        (self.state, self.spectrum) = (None, None);
        let answer = match answer.map(|own| read_answer::<State>(&own)) {
            Some(Ok(own)) if own.ok => own,
            Some(Ok(own)) => return self.refuse(Page::Spectrum, own.messages, files, cx),
            Some(Err(why)) => return self.trouble[1] = Some(why.into()),
            None => return self.trouble[1] = Some(self.silent(cx)),
        };
        self.forgive(cx);
        let has = |name: &str| answer.names.iter().any(|own| own.name == name);
        // At first, the voltage of the last port, as somebody mostly looks at an output.
        let port =
            answer.names.iter().rev().find(|own| {
                own.name.strip_suffix(".v").is_some_and(|port| has(&format!("{port}.e")))
            });
        let first = port.or(answer.names.first()).map(|own| own.name.clone());
        let known = Some(self.chosen.variable.clone()).filter(|own| has(own));
        self.chosen.near &= answer.tones.len() > 1;
        self.state = Some(Found { model, question, answer });
        self.kept = true;
        if let Some(name) = known.or(first) {
            if let Some(number) = self.variables(cx).iter().position(|own| own.name == name) {
                self.lists.0.scroll_to_item(number, ScrollStrategy::Center);
            }
            self.read(&name, cx);
        }
    }

    /// Asks for the spectrum of a variable.
    fn read(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(state) = &self.state else { return };
        if !self.kept {
            self.trouble[1] = Some("Compute it again to see another variable.".into());
            cx.notify();
            return;
        }
        let model = state.model.clone();
        if self.chosen.variable != name {
            name.clone_into(&mut self.chosen.variable);
            Self::changed(cx);
        }
        let wanted = self.ask(json!({"act": "spectrum", "name": name}), &model, cx);
        self.reading = cx.spawn(async move |own, cx| {
            let answer = wanted.await.ok();
            let _ = own.update(cx, |own, cx| {
                match answer.map(|own| read_answer::<Spectrum>(&own)) {
                    Some(Ok(mut answer)) if answer.ok => {
                        answer.leave_out();
                        // The marker stays at its frequency for another variable.
                        let last = own.spectrum.as_ref().and_then(|now| now.lines.get(own.line));
                        let same = last.and_then(|last| {
                            let is_same = |own: &Line| (own.0, own.1) == (last.0, last.1);
                            answer.lines.iter().position(is_same)
                        });
                        own.line = same.unwrap_or_else(|| answer.largest());
                        own.lists.1.scroll_to_item(own.line, ScrollStrategy::Nearest);
                        own.trouble[1] = None;
                        own.spectrum = Some(Rc::new(answer));
                    }
                    Some(Ok(answer)) => own.trouble[1] = Some(reason(answer.messages).into()),
                    Some(Err(why)) => own.trouble[1] = Some(why.into()),
                    None => own.trouble[1] = Some(own.silent(cx)),
                }
                cx.notify();
            });
        });
        cx.notify();
    }

    /// The variables that fit to the search.
    fn variables(&self, cx: &gpui::App) -> Vec<Known> {
        let search = self.search.read(cx).value().to_lowercase();
        let fits = |own: &&Known| {
            let name = own.name.to_lowercase();
            search.split_whitespace().all(|word| name.contains(word))
        };
        let all = self.state.iter().flat_map(|own| &own.answer.names);
        all.filter(fits).cloned().collect()
    }

    /// Shows the curve of an element or no longer. The first one goes if there are too
    /// many.
    fn choose(&mut self, number: usize, cx: &mut Context<Self>) {
        if self.shown.contains(&number) {
            self.shown.retain(|own| *own != number);
        } else {
            self.shown.push(number);
            if self.shown.len() > MOST {
                self.shown.remove(0);
            }
        }
        cx.notify();
    }

    /// Moves the marker, by the number of a row or of a line.
    fn mark(&mut self, wanted: impl Fn(usize, usize) -> usize, cx: &mut Context<Self>) {
        match self.chosen.page {
            Page::Ports => {
                let count = self.network.as_ref().map_or(0, |own| own.answer.frequencies.len());
                self.row = wanted(self.row, count).min(count.saturating_sub(1));
            }
            Page::Spectrum => {
                let count = self.spectrum.as_ref().map_or(0, |own| own.lines.len());
                self.line = wanted(self.line, count).min(count.saturating_sub(1));
                self.lists.1.scroll_to_item(self.line, ScrollStrategy::Nearest);
            }
        }
        cx.notify();
    }

    /// Moves the marker with a key, and says whether the key does that.
    fn key(&mut self, key: &str, far: bool, cx: &mut Context<Self>) -> bool {
        let step = if far { 10 } else { 1 };
        match key {
            "left" => self.mark(|own, _| own.saturating_sub(step), cx),
            "right" => self.mark(|own, _| own + step, cx),
            "pageup" => self.mark(|own, _| own.saturating_sub(10), cx),
            "pagedown" => self.mark(|own, _| own + 10, cx),
            "home" => self.mark(|_, _| 0, cx),
            "end" => self.mark(|_, count| count, cx),
            _ => return false,
        }
        true
    }
}
