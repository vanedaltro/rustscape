//! The window with its panels, and what connects them.

use gpui::{
    AnyElement, App, Context, Entity, Render, SharedString, Subscription, Window, actions, div,
    prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Editor, Input};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, Theme, ThemeMode, h_flex,
    h_resizable, resizable_panel, v_flex, v_resizable,
};
use gpui_kit_assets::IconName;

use crate::cad::{self, PartsView};
use crate::catalogue::Catalogue;
use crate::design::{self, DesignView};
use crate::diagram::{Chosen, DiagramView};
use crate::document::{Document, File, News, Shapes};
use crate::engine::{Message, Plan, Wish};
use crate::faults::{Faults, part};
use crate::fit::{self, FitView};
use crate::inputs::{Given, Inputs};
use crate::model_tests::{self, TestsView};
use crate::palette::{Palette, Picked};
use crate::parameters::{Parameters, Wanted};
use crate::radio::{self, RadioView};
use crate::results::{Asked, ResultsView};
use crate::runner::{Gave, Runner, Which};
use crate::save::{Saved, save};
use crate::settings::Settings;
use crate::why;
use crate::work::{Group, Ids, Work};

mod files;

actions!(
    rustscape,
    [
        /// Runs the model.
        Run
    ]
);

/// A run with what the document has to know of it.
struct Side {
    runner: Entity<Runner>,
    /// What it said last.
    messages: Vec<Message>,
}

/// What waits for the last change of the diagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    Run,
    Search,
    Radio,
    /// A fit, or only the curves of the model and of a measurement.
    Fit(bool),
    Tests,
    Save,
    #[cfg(any(test, target_family = "wasm"))]
    Share,
}

impl Wait {
    /// What is not done if the change is refused.
    fn said(self) -> &'static str {
        match self {
            Self::Run | Self::Tests => "run",
            Self::Search => "searched",
            Self::Radio | Self::Fit(_) => "computed",
            Self::Save => "saved",
            #[cfg(any(test, target_family = "wasm"))]
            Self::Share => "linked",
        }
    }
}

/// What the storage of the browser has of the model.
#[derive(Debug, PartialEq, Eq)]
enum Kept {
    Nothing,
    /// The browser cannot keep it, and somebody was told.
    #[cfg(target_family = "wasm")]
    Refused,
    #[cfg_attr(not(target_family = "wasm"), expect(dead_code, reason = "browsers need it"))]
    Text(String),
}

impl Kept {
    /// What is said about it when the window opens.
    fn said(&self, lost: &Ids) -> Option<SharedString> {
        match self {
            Self::Text(_) if !lost.is_empty() => Some(files::missing(lost).into()),
            Self::Text(_) => Some("Your last model is open again".into()),
            Self::Nothing => None,
            #[cfg(target_family = "wasm")]
            Self::Refused => None,
        }
    }
}

/// All of the window.
pub struct Shell {
    document: Entity<Document>,
    settings: Entity<Settings>,
    /// Whether the line with all settings is there.
    open: bool,
    diagram: Entity<DiagramView>,
    palette: Entity<Palette>,
    faults: Entity<Faults>,
    parameters: Entity<Parameters>,
    results: Entity<ResultsView>,
    /// The inputs of a run that goes on.
    inputs: Entity<Inputs>,
    /// The pace that the runs know.
    pace: Option<f64>,
    /// The engines that run models, by [`Which`]. The document has another one
    /// for its questions.
    sides: [Side; 2],
    /// Whether the last run had faults.
    compares: bool,
    /// What to do as soon as the text has the last change.
    waits: Option<Wait>,
    /// What is said instead of how the run goes.
    said: Option<SharedString>,
    /// The files of the last run, which its messages belong to.
    ran: Vec<File>,
    examples: Vec<Group>,
    /// The model that is about to be opened.
    opening: Option<Work>,
    /// Whether the curves of the last run are gone, since the model is another one.
    emptied: bool,
    kept: Kept,
    /// The CAD files that the storage of the browser has.
    #[cfg(target_family = "wasm")]
    stored: std::collections::BTreeSet<String>,
    /// The CAD files of the model that the browser had no longer.
    lost: Ids,
    /// The parts of a CAD file, in place of the diagram while somebody looks at them.
    parts: Entity<PartsView>,
    /// The search for the best design, which can also be in place of the diagram.
    design: Entity<DesignView>,
    /// The question for it that is in a file.
    asked: String,
    /// Radio circuits, which can be in place of the diagram too.
    radio: Entity<RadioView>,
    /// Fits to measurements, in place of the diagram in the same way.
    fit: Entity<FitView>,
    /// The tests beside the models, there too.
    tests: Entity<TestsView>,
    /// What marks the question for it that is in a file.
    measured: u64,
    /// The design whose values the last run had in place of those in the text.
    tries: Option<SharedString>,
    _heard: Vec<Subscription>,
}

impl Shell {
    /// The model that is open.
    #[cfg(any(test, not(target_family = "wasm")))]
    pub fn document(&self) -> &Entity<Document> {
        &self.document
    }

    /// The panels that change the model.
    #[cfg(test)]
    pub fn panels(&self) -> (&Entity<DiagramView>, &Entity<Palette>, &Entity<Parameters>) {
        (&self.diagram, &self.palette, &self.parameters)
    }

    /// The view of CAD files.
    #[cfg(test)]
    pub fn parts(&self) -> &Entity<PartsView> {
        &self.parts
    }

    /// The view of the best design.
    #[cfg(test)]
    pub fn design(&self) -> &Entity<DesignView> {
        &self.design
    }

    /// The view of radio circuits.
    #[cfg(test)]
    pub fn radio(&self) -> &Entity<RadioView> {
        &self.radio
    }

    /// The view of fits to measurements.
    #[cfg(test)]
    pub fn fit(&self) -> &Entity<FitView> {
        &self.fit
    }

    /// The view of the tests.
    #[cfg(test)]
    pub fn tests(&self) -> &Entity<TestsView> {
        &self.tests
    }

    #[cfg(test)]
    pub fn settings(&self) -> &Entity<Settings> {
        &self.settings
    }

    /// What is said in the line of buttons.
    #[cfg(test)]
    pub fn told(&self, cx: &App) -> SharedString {
        self.said(cx)
    }

    /// The text of the last run.
    #[cfg(test)]
    pub fn ran(&self) -> &str {
        self.ran.first().map_or("", |own| &own.text)
    }

    /// The window with its first model.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        #[cfg(target_family = "wasm")]
        let (kept, work) = {
            // The page has loaded the CAD files before the program.
            let text = crate::page::kept();
            let work = text.as_deref().and_then(|own| Work::read(own, crate::page::loaded));
            (work.as_ref().and(text).map_or(Kept::Nothing, Kept::Text), work)
        };
        #[cfg(not(target_family = "wasm"))]
        let (kept, work) = (Kept::Nothing, None);
        let work = work.unwrap_or_else(Work::first);
        let lost = work.lost.clone();
        let document = cx.new(|cx| {
            let mut own = Document::new(work.files, work.shapes, window, cx);
            if !work.saved {
                own.set_clean(Vec::new(), Shapes::default());
            }
            own
        });
        let settings = cx.new(|cx| {
            let mut own = Settings::new("", window, cx);
            own.take(&work.settings, window, cx);
            own
        });
        let results = cx.new(|cx| ResultsView::new(work.show, window, cx));
        Self::find_examples(cx);
        #[cfg(target_family = "wasm")]
        Self::listen(window, cx);
        #[cfg(not(target_family = "wasm"))]
        Self::guard(window, cx);
        let catalogue = cx.new(|cx| Catalogue::new(document.read(cx).helper().clone(), cx));
        let diagram = cx.new(|cx| DiagramView::new(document.clone(), window, cx));
        let palette = cx.new(|cx| Palette::new(catalogue.clone(), window, cx));
        let faults = cx.new(|cx| Faults::new(document.clone(), diagram.clone(), cx));
        let parameters = cx.new(|cx| {
            let (document, diagram) = (document.clone(), diagram.clone());
            Parameters::new(document, diagram, catalogue, faults.clone(), window, cx)
        });
        let parts = cx.new(|cx| PartsView::new(document.clone(), window, cx));
        let views = (document.clone(), settings.clone(), faults.clone());
        let (design, asked, wrong) = Self::designs(&work.settings, views, window, cx);
        let radio = Self::radios(&work.settings, document.clone(), window, cx);
        let (fit, measured, unread) = Self::fits(&work.settings, &document, &settings, window, cx);
        let tests = cx.new(|cx| TestsView::new(document.clone(), cx));
        let sides = Which::BOTH
            .map(|_| Side { runner: cx.new(|_| Runner::default()), messages: Vec::new() });
        let inputs = cx.new(|_| Inputs::default());
        let mut heard = vec![
            Self::hear_inputs(&inputs, cx),
            cx.subscribe_in(&document, window, |own, _, news, window, cx| {
                own.follow(news, window, cx);
            }),
            cx.subscribe(&diagram, |own, _, _: &Chosen, cx| own.selected(cx)),
            cx.subscribe(&parameters, |own, _, Wanted(name), cx| {
                own.diagram.update(cx, |own, cx| own.add(name, cx));
            }),
            cx.subscribe_in(&results, window, |own, _, asked, window, cx| {
                own.asked(asked, window, cx);
            }),
            cx.observe(&faults, |_, _, cx| cx.notify()),
            cx.observe(&settings, |own, _, cx| own.set(cx)),
        ];
        heard.extend(Self::hear_runs(&sides, window, cx));
        heard.extend(Self::hear_views(&parts, &design, window, cx));
        heard.extend(Self::hear_answers(&radio, &results, &fit, window, cx));
        heard.extend(Self::hear_more(&tests, &palette, window, cx));
        Self {
            diagram,
            document,
            settings,
            open: false,
            palette,
            faults,
            parameters,
            results,
            inputs,
            pace: None,
            sides,
            compares: false,
            waits: None,
            said: wrong.or(unread).or_else(|| kept.said(&lost)),
            ran: Vec::new(),
            examples: Vec::new(),
            opening: None,
            emptied: false,
            kept,
            #[cfg(target_family = "wasm")]
            stored: std::collections::BTreeSet::new(),
            lost,
            parts,
            design,
            asked,
            radio,
            fit,
            tests,
            measured,
            tries: None,
            _heard: heard,
        }
    }

    /// Follows a change of the settings.
    fn set(&mut self, cx: &mut Context<Self>) {
        self.keep(cx);
        let pace = self.settings.read(cx).pace();
        if self.pace != pace {
            self.pace = pace;
            self.wish(&Wish::Pace(pace.unwrap_or(0.0)), cx);
        }
        cx.notify();
    }

    /// Does what somebody writes into the inputs of a run.
    fn hear_inputs(inputs: &Entity<Inputs>, cx: &mut Context<Self>) -> Subscription {
        cx.subscribe(inputs, |own, _, given, cx| match given {
            Given::Value(name, value) => {
                own.said = None;
                own.wish(&Wish::Input(name.clone(), *value), cx);
            }
            Given::Wrong(why) => own.tell_somebody(why.clone(), cx),
        })
    }

    /// The view of the best design with the question that belongs to the model, what
    /// the file of the model has of it, and why it cannot be read.
    fn designs(
        own: &crate::work::Settings,
        (document, settings, faults): (Entity<Document>, Entity<Settings>, Entity<Faults>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<DesignView>, String, Option<SharedString>) {
        let design = cx.new(|cx| DesignView::new(document, settings, faults, cx));
        let question = own.get(design::KEY).map_or("", String::as_str);
        let taken = design.update(cx, |own, cx| own.take(question, window, cx));
        let asked = design.read(cx).mark(cx);
        (design, asked, taken.err().map(Into::into))
    }

    /// The view of radio circuits with the question that belongs to the model.
    fn radios(
        settings: &crate::work::Settings,
        document: Entity<Document>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<RadioView> {
        let radio = cx.new(|cx| RadioView::new(document, window, cx));
        if let Some(own) = settings.get(radio::KEY) {
            radio.update(cx, |view, cx| view.take(own, window, cx));
        }
        radio
    }

    /// The view of fits with the question that belongs to the model, what marks it, and
    /// why it cannot be read.
    fn fits(
        settings: &crate::work::Settings,
        document: &Entity<Document>,
        own: &Entity<Settings>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Entity<FitView>, u64, Option<SharedString>) {
        let fit = cx.new(|cx| FitView::new(document.clone(), own.clone(), window, cx));
        let question = settings.get(fit::KEY).map_or("", String::as_str);
        let taken = fit.update(cx, |own, cx| own.take(question, window, cx));
        let mark = fit.read(cx).mark();
        (fit, mark, taken.err().map(Into::into))
    }

    /// Hears the views that can be in place of the diagram.
    fn hear_views(
        parts: &Entity<PartsView>,
        design: &Entity<DesignView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 4] {
        [
            cx.observe(parts, |_, _, cx| cx.notify()),
            cx.subscribe_in(parts, window, |own, _, wish, window, cx| {
                own.wished(wish, window, cx);
            }),
            cx.observe(design, |_, _, cx| cx.notify()),
            cx.subscribe(design, |own, _, wish, cx| own.designed(wish, cx)),
        ]
    }

    /// Hears those that answer questions about the model and its runs.
    fn hear_answers(
        radio: &Entity<RadioView>,
        results: &Entity<ResultsView>,
        fit: &Entity<FitView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 5] {
        let why = results.read(cx).why().clone();
        [
            cx.observe(radio, |_, _, cx| cx.notify()),
            cx.subscribe(radio, |own, _, wish, cx| own.hear_radio(wish, cx)),
            cx.subscribe(&why, |own, _, wish, cx| own.hear_why(wish, cx)),
            cx.observe(fit, |_, _, cx| cx.notify()),
            cx.subscribe_in(fit, window, |own, _, wish, window, cx| {
                own.hear_fit(wish, window, cx);
            }),
        ]
    }

    /// Hears the tests and the list of parts.
    fn hear_more(
        tests: &Entity<TestsView>,
        palette: &Entity<Palette>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
        [
            cx.observe(tests, |_, _, cx| cx.notify()),
            cx.subscribe_in(tests, window, |own, _, wish, window, cx| {
                own.hear_tests(wish, window, cx);
            }),
            cx.subscribe(palette, |own, _, picked, cx| match picked {
                Picked::Look(name) => {
                    own.parameters.update(cx, |own, cx| own.show(name.clone(), cx));
                }
                Picked::Add(name) => own.diagram.update(cx, |own, cx| own.add(name, cx)),
            }),
        ]
    }

    fn hear_runs(
        sides: &[Side; 2],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let mut heard = Vec::new();
        for which in Which::BOTH {
            let runner = &sides[which as usize].runner;
            heard.push(cx.subscribe_in(runner, window, move |own, _, gave, window, cx| {
                own.gave(which, gave, window, cx);
            }));
            heard.push(cx.observe(runner, |_, _, cx| cx.notify()));
        }
        heard
    }

    /// Does what somebody wants who looks at the parts of a CAD file.
    fn wished(&mut self, wish: &cad::Wish, window: &mut Window, cx: &mut Context<Self>) {
        match wish {
            cad::Wish::Say(said) => self.said = Some(said.clone()),
            cad::Wish::Open(work) => self.propose((**work).clone(), window, cx),
        }
        cx.notify();
    }

    /// Does what somebody wants who looks for the best design.
    fn designed(&mut self, wish: &design::Wish, cx: &mut Context<Self>) {
        match wish {
            design::Wish::Say(said) => self.said = Some(said.clone()),
            design::Wish::Changed => self.keep(cx),
            design::Wish::Search => {
                // A value whose field was not left yet belongs to the model too.
                self.commit(cx);
                if self.document.read(cx).is_changing() {
                    self.waits = Some(Wait::Search);
                    self.said = Some("Waiting for the last change".into());
                } else {
                    self.search(cx);
                }
            }
            design::Wish::Save(text) => {
                let name = format!("{}.json", self.document.read(cx).name());
                Self::give(&name, "application/json", text.clone().into_bytes(), cx);
            }
            design::Wish::Curves(..) if !self.is_idle(cx) => {
                self.said = Some("Stop the run first".into());
            }
            design::Wish::Curves(own) => self.start_with(own, cx),
        }
        cx.notify();
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        (self.waits, self.said) = (None, None);
        self.design.update(cx, DesignView::begin);
    }

    /// Does what somebody wants who looks at a radio circuit.
    fn hear_radio(&mut self, wish: &radio::Wish, cx: &mut Context<Self>) {
        match wish {
            radio::Wish::Changed => self.keep(cx),
            radio::Wish::Compute => {
                // A value whose field was not left yet belongs to the model too.
                self.commit(cx);
                if self.document.read(cx).is_changing() {
                    self.waits = Some(Wait::Radio);
                    self.said = Some("Waiting for the last change".into());
                } else {
                    self.compute(cx);
                }
            }
            radio::Wish::Messages(messages, files) => {
                self.document.update(cx, |own, cx| own.set_run(messages.clone(), files, cx));
                if !messages.is_empty() {
                    self.results.update(cx, ResultsView::show_messages);
                }
            }
        }
        cx.notify();
    }

    fn compute(&mut self, cx: &mut Context<Self>) {
        (self.waits, self.said) = (None, None);
        self.radio.update(cx, RadioView::compute);
    }

    /// Does what somebody wants who fits a model to measurements.
    fn hear_fit(&mut self, wish: &fit::Wish, window: &mut Window, cx: &mut Context<Self>) {
        match wish {
            fit::Wish::Say(said) => self.said = Some(said.clone()),
            fit::Wish::Changed => self.keep(cx),
            fit::Wish::Begin(finds) => {
                // A value whose field was not left yet belongs to the model too.
                self.commit(cx);
                if self.document.read(cx).is_changing() {
                    self.waits = Some(Wait::Fit(*finds));
                    self.said = Some("Waiting for the last change".into());
                } else {
                    self.fit_to(*finds, cx);
                }
            }
            fit::Wish::Save(text) => {
                let name = format!("{}-fit.json", self.document.read(cx).name());
                Self::give(&name, "application/json", text.clone().into_bytes(), cx);
            }
            fit::Wish::Table(name, bytes) => Self::give(name, "text/csv", bytes.clone(), cx),
            fit::Wish::Choose => Self::choose_files(window, cx),
        }
        cx.notify();
    }

    /// Does what somebody wants who looks at the tests.
    fn hear_tests(
        &mut self,
        wish: &model_tests::Wish,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match wish {
            model_tests::Wish::Say(said) => self.said = Some(said.clone()),
            model_tests::Wish::Begin => {
                // A value whose field was not left yet belongs to the model too.
                self.commit(cx);
                if self.document.read(cx).is_changing() {
                    self.waits = Some(Wait::Tests);
                    self.said = Some("Waiting for the last change".into());
                } else {
                    self.test(cx);
                }
            }
            model_tests::Wish::Store(path, text) => {
                self.document.update(cx, |own, cx| own.put(path, text.as_deref(), window, cx));
                self.test(cx);
            }
            model_tests::Wish::Save(text) => {
                let name = format!("{}-tests.txt", self.document.read(cx).name());
                Self::give(&name, "text/plain", text.clone().into_bytes(), cx);
            }
        }
        cx.notify();
    }

    fn test(&mut self, cx: &mut Context<Self>) {
        (self.waits, self.said) = (None, None);
        let stop = self.settings.read(cx).stop().read(cx).value().to_string();
        let shown = self.results.read(cx).shown().to_vec();
        self.tests.update(cx, |own, cx| own.begin((stop, shown), cx));
    }

    /// Shows the tests in place of the diagram, or no longer.
    pub(crate) fn look_at_tests(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.show_diagram(cx);
        }
        self.tests.update(cx, |own, cx| own.show(open, cx));
    }

    fn fit_to(&mut self, finds: bool, cx: &mut Context<Self>) {
        (self.waits, self.said) = (None, None);
        self.fit.update(cx, |own, cx| own.begin(finds, cx));
    }

    /// Shows fits to measurements in place of the diagram, or no longer.
    fn look_at_fit(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.show_diagram(cx);
        }
        self.fit.update(cx, |own, cx| own.show(open, cx));
    }

    /// Shows the search for the best design in place of the diagram, or no longer.
    fn look_for_design(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.show_diagram(cx);
        }
        self.design.update(cx, |own, cx| own.show(open, cx));
    }

    /// Shows radio circuits in place of the diagram, or no longer.
    fn look_at_radio(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.show_diagram(cx);
        }
        self.radio.update(cx, |own, cx| own.show(open, cx));
    }

    /// Closes whatever is in place of the diagram.
    fn show_diagram(&mut self, cx: &mut Context<Self>) {
        if self.parts.read(cx).is_open() {
            self.parts.update(cx, PartsView::close);
        }
        if self.design.read(cx).is_open() {
            self.design.update(cx, |own, cx| own.show(false, cx));
        }
        if self.radio.read(cx).is_open() {
            self.radio.update(cx, |own, cx| own.show(false, cx));
        }
        if self.fit.read(cx).is_open() {
            self.fit.update(cx, |own, cx| own.show(false, cx));
        }
        if self.tests.read(cx).is_open() {
            self.tests.update(cx, |own, cx| own.show(false, cx));
        }
    }

    /// Shows the parts of a CAD file of the model.
    fn look_at(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.show_diagram(cx);
        self.parts.update(cx, |own, cx| own.open(path, window, cx));
    }

    /// A way to the parts of the CAD files, if the model has some.
    fn shapes(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let document = self.document.read(cx);
        let all: Vec<String> = document.shapes().parts().map(str::to_owned).collect();
        let looks = self.parts.read(cx).is_open();
        if all.is_empty() && !looks {
            return None;
        }
        let view = cx.weak_entity();
        let button = Button::new("parts")
            .small()
            .icon(IconName::Box)
            .label("Parts")
            .selected(looks)
            .dropdown_caret(true)
            .tooltip("The CAD files of the model, with their parts and joints")
            .dropdown_menu(move |menu, _, _| {
                let menu = all.iter().fold(menu, |menu, own| {
                    let (view, path) = (view.clone(), own.clone());
                    menu.item(PopupMenuItem::new(own.clone()).on_click(move |_, window, cx| {
                        let _ = view.update(cx, |own, cx| own.look_at(&path, window, cx));
                    }))
                });
                let view = view.clone();
                menu.separator().item(PopupMenuItem::new("Show the diagram").on_click(
                    move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| {
                            own.parts.update(cx, PartsView::close);
                        });
                    },
                ))
            });
        Some(button.into_any_element())
    }

    fn follow(&mut self, news: &News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Opened => self.opened(window, cx),
            News::Said(said) => {
                self.tell_somebody(said.clone(), cx);
                // Making an own copy ends with this.
                self.go_on(cx);
            }
            News::Messages => {
                self.keep(cx);
                let messages = self.document.read(cx).messages();
                self.results.update(cx, |own, cx| own.set_messages(messages, cx));
                self.forget_why(cx);
                cx.notify();
            }
            News::Done { .. } => self.go_on(cx),
            News::Refused { .. } => {
                // No other model is opened then, and the present one is kept as before.
                self.opening = None;
                self.keep(cx);
                self.tests.update(cx, |own, _| own.refuse());
                if let Some(own) = self.waits.take() {
                    let text = format!("Not {}, since the last change was refused", own.said());
                    self.tell_somebody(text, cx);
                }
            }
            // The panels hear these themselves.
            News::Diagram | News::Leaving | News::Find(_) => {}
        }
    }

    /// Writes everything into the text that somebody has written elsewhere.
    fn commit(&mut self, cx: &mut Context<Self>) {
        self.parameters.update(cx, Parameters::commit_all);
        self.diagram.update(cx, DiagramView::commit_name);
    }

    /// Does what waits for the last change, if that is in the text now.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if self.document.read(cx).is_changing() {
            return;
        }
        match self.waits {
            Some(Wait::Run) => self.start(cx),
            Some(Wait::Search) => self.search(cx),
            Some(Wait::Radio) => self.compute(cx),
            Some(Wait::Fit(finds)) => self.fit_to(finds, cx),
            Some(Wait::Tests) => self.test(cx),
            Some(Wait::Save) => self.save_model(cx),
            #[cfg(any(test, target_family = "wasm"))]
            Some(Wait::Share) => self.share(cx),
            None => {}
        }
    }

    /// The results offer what belongs to the selection of the diagram.
    fn selected(&mut self, cx: &mut Context<Self>) {
        let document = self.document.read(cx);
        // The parts within a part have its name before their own in the results.
        let is_own = document.is_model();
        let prefix = document.prefix();
        let sheet = document.sheet().filter(|_| is_own);
        let parts =
            sheet.map_or_default(|own| own.blocks.iter().map(|own| own.name.clone()).collect());
        self.mark(cx);
        let names = self.diagram.read(cx).names();
        let about = prefix
            .map_or_default(|before| names.iter().map(|own| format!("{before}{own}")).collect());
        self.results.update(cx, |own, cx| {
            if is_own {
                own.set_parts(parts, cx);
            }
            own.follow(about, cx);
        });
    }

    /// Marks the parts in the diagram that the present answer is about.
    fn mark(&mut self, cx: &mut Context<Self>) {
        let prefix = self.document.read(cx).prefix();
        let all = self.results.read(cx).why().read(cx).marks();
        let own = |name: &String| Some(why::part(name.strip_prefix(prefix.as_ref()?)?).to_owned());
        let marks = all.iter().filter_map(own).collect();
        self.diagram.update(cx, |own, cx| own.mark(marks, cx));
    }

    /// An answer names places in the text, so it goes when the text changes.
    fn forget_why(&mut self, cx: &mut Context<Self>) {
        let why = self.results.read(cx).why().clone();
        let own = why.read(cx);
        if own.is_open() && own.run().plan.model != self.document.read(cx).model() {
            why.update(cx, why::WhyView::close);
        }
    }

    /// Asks why a run did something.
    fn ask_why(
        &mut self,
        which: Which,
        question: &why::Question,
        changes: Option<&String>,
        cx: &mut Context<Self>,
    ) {
        let plan = self.sides[which as usize].runner.read(cx).plan().clone();
        self.said = None;
        if plan.model == self.document.read(cx).model() {
            let files = self.document.read(cx).files().into_iter().map(|own| own.path).collect();
            let run = why::Run { plan, changes: changes.cloned(), files };
            let why = self.results.read(cx).why().clone();
            why.update(cx, |own, cx| own.ask(run, question.clone(), cx));
        } else {
            let text = "The text was changed after this run. Run the model again to ask about it";
            self.said = Some(text.into());
        }
        cx.notify();
    }

    /// Does what somebody wants who reads an answer.
    fn hear_why(&mut self, wish: &why::Wish, cx: &mut Context<Self>) {
        match wish {
            why::Wish::Show(Some(place), _) => {
                self.document.update(cx, |own, cx| own.open_file(place, cx));
            }
            why::Wish::Show(None, part) => {
                self.show_diagram(cx);
                self.show(part, cx);
            }
            why::Wish::Marks => self.mark(cx),
        }
    }

    fn asked(&mut self, asked: &Asked, window: &mut Window, cx: &mut Context<Self>) {
        match asked {
            Asked::Column(which, number) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.column(*number));
            }
            Asked::Scene(which) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.scene());
            }
            Asked::Table(which) => {
                self.sides[*which as usize].runner.update(cx, |own, _| own.table());
            }
            Asked::Changes(which, text) => {
                let end = if *which == Which::Faulty { "-with-faults" } else { "" };
                self.save(&format!("{end}-changes"), text.clone().into_bytes(), cx);
            }
            Asked::Why(which, question, changes) => {
                self.ask_why(*which, question, changes.as_ref(), cx);
            }
            Asked::Show { place, file, part } => {
                if let Some(at) = place {
                    self.document.update(cx, |own, cx| own.go(*at, window, cx));
                }
                if let Some(place) = file {
                    self.document.update(cx, |own, cx| own.open_file(place, cx));
                }
                if let Some(part) = part {
                    self.show(part, cx);
                }
            }
        }
    }

    /// Selects a part of the model in the diagram.
    fn show(&mut self, part: &str, cx: &mut Context<Self>) {
        self.document.update(cx, |own, cx| own.find(part, cx));
    }

    /// Wants something of all runs that go on.
    fn wish(&mut self, wish: &Wish, cx: &mut Context<Self>) {
        for own in &self.sides {
            own.runner.update(cx, |own, cx| own.wish(wish.clone(), cx));
        }
    }

    /// Whether the curves of a run are not of the model that runs now.
    fn is_old(&self, which: Which, cx: &App) -> bool {
        let runs = !self.sides[which as usize].runner.read(cx).is_idle();
        self.compares && runs && !self.results.read(cx).is_live(which)
    }

    fn gave(&mut self, which: Which, gave: &Gave, window: &mut Window, cx: &mut Context<Self>) {
        let other = match which {
            Which::Healthy => Which::Faulty,
            Which::Faulty => Which::Healthy,
        };
        if matches!(gave, Gave::Failed(_) | Gave::Results(_) | Gave::Released) && self.is_idle(cx) {
            self.inputs.update(cx, Inputs::close);
        }
        match gave {
            Gave::Opened(own) => {
                let is_old = self.is_old(other, cx);
                self.results.update(cx, |results, cx| {
                    if is_old {
                        results.forget(other, cx);
                    }
                    results.open(which, (**own).clone(), cx);
                });
                // Two runs would get a change at different times, and nobody
                // could compare them.
                if !self.compares {
                    self.inputs.update(cx, |inputs, cx| inputs.open(&own.inputs, window, cx));
                }
            }
            Gave::News(own) => {
                self.results.update(cx, |results, cx| results.follow_run(which, own, cx));
            }
            Gave::Refused(why) => self.tell_somebody(why.clone(), cx),
            Gave::Failed(messages) => {
                self.tell(which, messages.clone(), cx);
                if self.compares {
                    self.results.update(cx, |own, cx| own.forget(which, cx));
                }
                self.results.update(cx, ResultsView::show_messages);
            }
            Gave::Results(own) => {
                self.tell(which, own.messages.clone(), cx);
                let own = (**own).clone();
                let is_old = self.is_old(other, cx);
                self.results.update(cx, |results, cx| {
                    // Curves of two models do not belong beside each other.
                    if is_old {
                        results.forget(other, cx);
                    }
                    results.set(which, own, cx);
                });
            }
            Gave::Column(index, values) => {
                let values = values.clone();
                self.results.update(cx, |own, cx| own.arrived(which, *index, values, cx));
            }
            Gave::Scene(scene) => {
                let scene = scene.clone();
                self.results.update(cx, |own, cx| own.arrived_scene(which, scene, cx));
            }
            Gave::Table(table) => {
                let end = if which == Which::Faulty { "-with-faults" } else { "" };
                self.save(end, table.clone(), cx);
            }
            Gave::Released => self.results.update(cx, |own, cx| own.release(which, cx)),
        }
    }

    /// Gives somebody a table as a file. Its name is that of the model with `end`.
    fn save(&mut self, end: &str, table: Vec<u8>, cx: &mut Context<Self>) {
        if table.is_empty() {
            self.said = Some("There are no results to save".into());
            cx.notify();
            return;
        }
        let name = format!("{}{end}.csv", self.document.read(cx).name());
        Self::give(&name, "text/csv", table, cx);
    }

    fn give(name: &str, kind: &str, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let saved = save(name, kind, bytes, cx);
        cx.spawn(async move |own, cx| {
            let said = match saved.await {
                Ok(Saved::Not) => return,
                Ok(Saved::As(name)) => format!("Saved {name}"),
                Err(why) => why,
            };
            let _ = own.update(cx, |own, cx| {
                own.said = Some(said.into());
                cx.notify();
            });
        })
        .detach();
    }

    fn is_idle(&self, cx: &App) -> bool {
        self.sides.iter().all(|own| own.runner.read(cx).is_idle())
    }

    fn begin(&mut self, _: &Run, _: &mut Window, cx: &mut Context<Self>) {
        if !self.is_idle(cx) {
            return;
        }
        // A value whose field was not left yet belongs to the model too.
        self.commit(cx);
        if self.document.read(cx).is_changing() {
            self.waits = Some(Wait::Run);
            self.said = Some("Waiting for the last change".into());
            cx.notify();
            return;
        }
        self.start(cx);
    }

    /// Runs the model until this time, for a trial of the program.
    #[cfg(not(target_family = "wasm"))]
    pub fn run_until(&mut self, stop: String, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.settings.read(cx).stop().clone();
        field.update(cx, |own, cx| own.set_value(stop, window, cx));
        self.begin(&Run, window, cx);
    }

    /// How the last run ended and what it gave, unless one is on its way.
    #[cfg(not(target_family = "wasm"))]
    pub fn ended<'c>(&self, cx: &'c App) -> Option<(SharedString, &'c crate::engine::Results)> {
        let idle = self.is_idle(cx) && self.waits.is_none();
        idle.then(|| (self.said(cx), self.results.read(cx).last()))
    }

    /// Runs the model of a search with the values of one of its designs.
    fn start_with(&mut self, own: &design::Trial, cx: &mut Context<Self>) {
        let plan = match self.settings.read(cx).plan(own.model.clone(), cx) {
            Ok(plan) => {
                Plan { parameters: own.parameters.clone(), inputs: own.inputs.clone(), ..plan }
            }
            Err(why) => {
                self.said = Some(why.into());
                self.open = true;
                return;
            }
        };
        self.said = None;
        // The faults that are chosen belong to runs of the text.
        self.compares = false;
        self.tries = Some(own.title.clone());
        self.ran = vec![File::new(plan.model.text.clone())];
        let others = plan.model.files.iter();
        self.ran.extend(others.map(|(path, text)| File { path: path.clone(), text: text.clone() }));
        self.results.update(cx, ResultsView::forget_faulty);
        let [healthy, faulty] = &mut self.sides;
        healthy.messages.clear();
        faulty.messages.clear();
        healthy.runner.update(cx, |own, cx| own.start(plan, cx));
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.waits = None;
        self.tries = None;
        cx.notify();
        let document = self.document.read(cx);
        let (model, files) = (document.model(), document.files());
        let plan = match self.settings.read(cx).plan(model, cx) {
            Ok(plan) => plan,
            Err(why) => {
                self.said = Some(why.into());
                self.open = true;
                return;
            }
        };
        self.said = None;
        let chosen = self.faults.read(cx).texts(cx);
        self.compares = !chosen.is_empty();
        self.ran = files;
        let [healthy, faulty] = &mut self.sides;
        faulty.messages.clear();
        if self.compares {
            let plan = Plan { faults: chosen, ..plan.clone() };
            faulty.runner.update(cx, |own, cx| own.start(plan, cx));
        } else {
            self.results.update(cx, ResultsView::forget_faulty);
        }
        // The same run once more would only take time. Somebody who chooses no
        // fault wants to see that something runs.
        if !self.compares || self.emptied || !healthy.runner.read(cx).has(&plan) {
            self.emptied = false;
            healthy.messages.clear();
            healthy.runner.update(cx, |own, cx| own.start(plan, cx));
        }
    }

    fn halt(&mut self, cx: &mut Context<Self>) {
        for own in &self.sides {
            own.runner.update(cx, Runner::halt);
        }
    }

    /// Hands over what the runs said, each message once.
    fn tell(&mut self, which: Which, messages: Vec<Message>, cx: &mut Context<Self>) {
        self.sides[which as usize].messages = messages;
        let [healthy, faulty] = &self.sides;
        let mut all = healthy.messages.clone();
        for own in &faulty.messages {
            if !all.contains(own) {
                all.push(Message { faulty: true, ..own.clone() });
            }
        }
        let ran = &self.ran;
        self.document.update(cx, |own, cx| own.set_run(all, ran, cx));
        self.radio.update(cx, |own, _| own.forget_messages());
    }

    /// How the last run goes or went, in words.
    fn said(&self, cx: &App) -> SharedString {
        if let Some(own) = &self.said {
            return own.clone();
        }
        let [healthy, faulty] = self.sides.each_ref().map(|own| own.runner.read(cx));
        if let Some(own) = &self.tries {
            return format!("{own}: {}", healthy.said()).into();
        }
        if !self.compares {
            return healthy.said().clone();
        }
        format!("With faults: {}. Healthy: {}", faulty.said(), healthy.said()).into()
    }

    /// The chosen faults, with a way to their parts and back to none.
    fn chosen(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let all = self.faults.read(cx).chosen();
        let label = match &all[..] {
            [] => return None,
            [one] => one.clone(),
            all => format!("{} faults", all.len()),
        };
        let view = cx.weak_entity();
        let button = Button::new("faults")
            .small()
            .icon(IconName::TriangleAlert)
            .label(label)
            .dropdown_caret(true)
            .tooltip("The next run compares the model with these faults")
            .dropdown_menu(move |menu, _, _| {
                let item = |name: &String| {
                    let (view, part) = (view.clone(), part(name).to_owned());
                    PopupMenuItem::new(name.clone()).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.show(&part, cx));
                    })
                };
                let menu = all.iter().fold(menu, |menu, own| menu.item(item(own)));
                let view = view.clone();
                menu.separator().item(PopupMenuItem::new("Choose no faults").on_click(
                    move |_, _, cx| {
                        let _ = view.update(cx, |own, cx| own.faults.update(cx, Faults::clear));
                    },
                ))
            });
        Some(button.into_any_element())
    }

    /// How the text is, below it. A click leads to the messages.
    fn state(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (theme, document) = (cx.theme(), self.document.read(cx));
        let ink = if document.has_errors() && document.is_checked() {
            theme.danger
        } else {
            theme.muted_foreground
        };
        div()
            .id("state")
            .flex_none()
            .h(px(24.0))
            .px_3()
            .border_t_1()
            .border_color(theme.border)
            .text_xs()
            .line_height(px(23.0))
            .text_color(ink)
            .truncate()
            .cursor_pointer()
            .hover(|own| own.bg(theme.list_hover))
            .child(document.state())
            .on_click(cx.listener(|own, _, _, cx| {
                own.results.update(cx, ResultsView::show_messages);
            }))
    }

    /// The buttons of the views that can be in place of the diagram.
    fn views(&self, cx: &mut Context<Self>) -> Vec<Button> {
        let design = self.design.read(cx);
        let (designs, searches) = (design.is_open(), design.is_searching());
        let radios = self.radio.read(cx).is_open();
        let fit = self.fit.read(cx);
        let (fits, fitting) = (fit.is_open(), fit.is_fitting());
        let tests = self.tests.read(cx);
        let (tests, testing) = (tests.is_open(), tests.is_running());
        let button = |id: &'static str, title: &'static str, open: bool| {
            Button::new(id).ghost().small().label(title).selected(open)
        };
        let title = if searches { "Best design (searching)" } else { "Best design" };
        vec![
            button("design", title, designs)
                .tooltip("Searches the values of parameters that are best for a goal")
                .on_click(cx.listener(move |own, _, _, cx| own.look_for_design(!designs, cx))),
            button("radio", "Radio", radios)
                .tooltip("S-parameters on a Smith chart, and spectra of states that repeat")
                .on_click(cx.listener(move |own, _, _, cx| own.look_at_radio(!radios, cx))),
            button("fit", if fitting { "Fitting" } else { "Fit" }, fits)
                .tooltip("Finds the parameters with which the model follows a measurement")
                .on_click(cx.listener(move |own, _, _, cx| own.look_at_fit(!fits, cx))),
            button("model-tests", if testing { "Testing" } else { "Tests" }, tests)
                .tooltip("Runs the tests that stand beside the model")
                .on_click(cx.listener(move |own, _, _, cx| own.look_at_tests(!tests, cx))),
        ]
    }

    fn bar(&self, narrow: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (files, examples) = (Self::file_menu(cx), self.example_menu(cx));
        let idle = self.is_idle(cx);
        let stopping = self.sides.iter().all(|own| {
            let own = own.runner.read(cx);
            own.is_idle() || own.is_stopping()
        });
        let sides = self.sides.each_ref().map(|own| own.runner.read(cx));
        let live = sides.iter().any(|own| own.is_live());
        let paused = sides.iter().any(|own| own.is_live() && own.is_paused());
        let paces = self.settings.update(cx, |own, cx| own.paces(cx).into_any_element());
        let theme = cx.theme();
        let usual = self.settings.read(cx).is_usual(cx);
        let stop = self.settings.read(cx).stop().clone();
        let (dark, quiet) = (theme.is_dark(), theme.muted_foreground);
        let other = if dark { ThemeMode::Light } else { ThemeMode::Dark };
        h_flex()
            .flex_none()
            .h(px(44.0))
            .px_3()
            .gap_2()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(div().mr_3().font_weight(gpui::FontWeight::SEMIBOLD).child("rustscape"))
            .child(files)
            .child(examples)
            .child(
                Button::new("run")
                    .primary()
                    .small()
                    .icon(IconName::Play)
                    .label("Run")
                    .disabled(!idle)
                    .on_click(cx.listener(|own, _, window, cx| own.begin(&Run, window, cx))),
            )
            .child(
                Button::new("halt")
                    .small()
                    .icon(IconName::Square)
                    .label("Stop")
                    .disabled(stopping)
                    .on_click(cx.listener(|own, _, _, cx| own.halt(cx))),
            )
            .child(
                Button::new("pause")
                    .small()
                    .icon(if paused { IconName::Play } else { IconName::Pause })
                    .accessibility_label(if paused {
                        "Go on with the run"
                    } else {
                        "Pause the run"
                    })
                    .tooltip(if paused { "Go on with the run" } else { "Pause the run" })
                    .disabled(!live)
                    .on_click(
                        cx.listener(move |own, _, _, cx| own.wish(&Wish::Paused(!paused), cx)),
                    ),
            )
            .when(!narrow, |own| {
                own.child(div().ml_2().text_sm().text_color(quiet).child("Stop after"))
            })
            .child(
                div()
                    .flex_none()
                    .w(px(if narrow { 66.0 } else { 90.0 }))
                    .child(Input::new(&stop).small()),
            )
            .child(paces)
            .child(
                Button::new("settings")
                    .ghost()
                    .small()
                    .icon(IconName::SlidersHorizontal)
                    .label(if usual { "Settings" } else { "Settings (changed)" })
                    .selected(self.open)
                    .tooltip("Tolerances, method and steps of the run")
                    .on_click(cx.listener(|own, _, _, cx| {
                        own.open = !own.open;
                        cx.notify();
                    })),
            )
            .children(self.shapes(cx))
            .children(self.chosen(cx))
            .children(self.views(cx))
            .child(div().ml_2().flex_1().min_w_0().truncate().text_sm().child(self.said(cx)))
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(if dark { IconName::Sun } else { IconName::Moon })
                    .tooltip(if dark { "Light colours" } else { "Dark colours" })
                    .on_click(move |_, window, cx| Theme::change(other, Some(window), cx)),
            )
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(1080.0);
        let (bar, state) = (self.bar(narrow, cx), self.state(cx));
        let theme = cx.theme();
        let running = !self.is_idle(cx);
        // Both have to end.
        let busy = self.sides.iter().map(|own| own.runner.read(cx)).filter(|own| !own.is_idle());
        let done = busy.map(Runner::done).fold(1.0, f32::min);
        let text = Editor::new(self.document.read(cx).text())
            .appearance(false)
            .bordered(false)
            .aria_label("Text of the model")
            .size_full();
        let text = v_flex()
            .size_full()
            .bg(theme.background)
            .child(div().flex_1().min_h_0().child(text))
            .child(state);
        // The text is at the left, since a menu of proposals opens at the right of
        // the cursor and needs room there. Parts go from the palette to the diagram.
        let left = resizable_panel().size(px(420.0)).size_range(px(220.0)..px(4000.0)).child(text);
        let middle = resizable_panel().size(px(560.0)).size_range(px(220.0)..px(4000.0));
        let upper = if self.parts.read(cx).is_open() {
            h_resizable("upper-parts").child(left).child(middle.child(self.parts.clone()))
        } else if self.design.read(cx).is_open() {
            h_resizable("upper-design").child(left).child(middle.child(self.design.clone()))
        } else if self.radio.read(cx).is_open() {
            h_resizable("upper-radio").child(left).child(middle.child(self.radio.clone()))
        } else if self.fit.read(cx).is_open() {
            h_resizable("upper-fit").child(left).child(middle.child(self.fit.clone()))
        } else if self.tests.read(cx).is_open() {
            h_resizable("upper-tests").child(left).child(middle.child(self.tests.clone()))
        } else {
            h_resizable("upper")
                .child(left)
                .child(
                    resizable_panel()
                        .size(px(220.0))
                        .size_range(px(150.0)..px(420.0))
                        .fixed()
                        .child(self.palette.clone()),
                )
                .child(middle.child(self.diagram.clone()))
                .child(
                    resizable_panel()
                        .size(px(240.0))
                        .size_range(px(170.0)..px(520.0))
                        .fixed()
                        .child(self.parameters.clone()),
                )
        };
        let panels = v_resizable("panels")
            .child(resizable_panel().size(px(520.0)).size_range(px(160.0)..px(4000.0)).child(upper))
            .child(
                resizable_panel()
                    .size(px(300.0))
                    .size_range(px(110.0)..px(4000.0))
                    .child(self.results.clone()),
            );
        let all = v_flex();
        // In a browser, the page hears this.
        #[cfg(not(target_family = "wasm"))]
        let all = all.on_drop(cx.listener(|own, given: &gpui::ExternalPaths, window, cx| {
            own.take_files(crate::save::read(given.paths()), window, cx);
        }));
        all.size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(Self::begin))
            .child(bar)
            .when(self.open, |own| own.child(self.settings.clone()))
            .when(self.inputs.read(cx).is_open(), |own| own.child(self.inputs.clone()))
            .child(
                // It has its height at any time, so that nothing jumps.
                div().flex_none().h(px(2.0)).w_full().when(running, |own| {
                    own.child(div().h_full().w(gpui::relative(done)).bg(theme.ring))
                }),
            )
            .child(div().flex_1().min_h_0().child(panels))
    }
}

#[cfg(test)]
mod tests;
