//! The panel with the results of a run: curves, energy, motion and messages.
//!
//! There can be two runs of the same model: one without faults and one with
//! those that somebody has chosen. Curves show both, and the other pages one of
//! them, see [`Which`].

mod chart;
mod curves;
mod energy;
mod kept;
mod messages;
mod plot;
mod variables;
mod why;

#[cfg(test)]
pub use messages::part_of;
pub use plot::{Span, number, precise as clock, range, thinned, ticks};

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, Context, Entity, EventEmitter, FocusHandle, Pixels, Render, SharedString,
    Subscription, Window, div, prelude::*,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::InputState;
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::tab::TabBar;
use gpui_component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex, v_flex,
};
use gpui_kit_assets::IconName;

use kept::Kept;

use crate::engine::{Message, Opened, Place, Results, Shown as News};
use crate::motion::{MotionView, Moved, Scene};
use crate::runner::Which;
use crate::why::{Question, WhyView};

/// How many curves a new run shows if none of the wanted ones is there.
const FEW: usize = 2;

/// What the panel asks of the window.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    /// The values of a column of a run, where 0 has the times.
    Column(Which, usize),
    /// How the mechanisms of a run move.
    Scene(Which),
    /// All results of a run as a file.
    Table(Which),
    /// How somebody has changed inputs during a run, as a file with this text.
    Changes(Which, String),
    /// To show a place in the text, in bytes, a place in another own file, or a
    /// part in the diagram and in the text.
    Show { place: Option<usize>, file: Option<Place>, part: Option<String> },
    /// Why a run did something, with what somebody changed while it went on.
    Why(Which, Question, Option<String>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Curves,
    Energy,
    Motion,
    Messages,
}

/// The results of the last runs.
pub struct ResultsView {
    healthy: Kept,
    /// The run with faults, if some were chosen.
    faulty: Option<Kept>,
    /// The run that the pages for energy and motion show.
    which: Which,
    /// What is wrong with the text, and what the last run said.
    messages: Vec<Message>,
    /// The names of the parts in the diagram.
    parts: Vec<String>,
    page: Page,
    /// The names of the variables with a curve. They stay for the next run.
    shown: Vec<String>,
    /// The names that the selection of the diagram stands for.
    about: Vec<String>,
    /// Whether the list has all variables in spite of the selection.
    all: bool,
    search: Entity<InputState>,
    /// The part of the time that is shown, if it is not all of it.
    span: Option<Span>,
    /// Where the mouse was pressed: the time, and the place in the window.
    pressed: Option<(f64, Pixels)>,
    /// The time below the mouse.
    moment: Option<f64>,
    /// What somebody has chosen to ask about: the ends of a stretch, or the same time
    /// twice for a moment. The second one moves with the keys.
    pick: Option<Span>,
    why: Entity<WhyView>,
    focus: FocusHandle,
    bounds: Rc<Cell<Bounds<Pixels>>>,
    motion: Entity<MotionView>,
    _heard: [Subscription; 3],
}

impl EventEmitter<Asked> for ResultsView {}

impl ResultsView {
    /// An empty panel, which will show these variables.
    pub fn new(shown: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search variables"));
        let motion = cx.new(MotionView::new);
        let why = cx.new(WhyView::new);
        let heard = [
            cx.observe(&search, |_, _, cx| cx.notify()),
            cx.subscribe(&motion, |_, _, Moved, cx| cx.notify()),
            cx.observe(&why, |_, _, cx| cx.notify()),
        ];
        Self {
            healthy: Kept::default(),
            faulty: None,
            which: Which::Healthy,
            messages: Vec::new(),
            parts: Vec::new(),
            page: Page::Curves,
            shown,
            about: Vec::new(),
            all: false,
            search,
            span: None,
            pressed: None,
            moment: None,
            pick: None,
            why,
            focus: cx.focus_handle().tab_stop(true),
            bounds: Rc::default(),
            motion,
            _heard: heard,
        }
    }

    /// Forgets the runs of another model. The next one shows these variables.
    pub fn begin(&mut self, shown: Vec<String>, cx: &mut Context<Self>) {
        (self.healthy, self.faulty) = (Kept::default(), None);
        self.which = Which::Healthy;
        self.forget_question(cx);
        self.messages.clear();
        self.shown = shown;
        (self.span, self.moment) = (None, None);
        self.page = Page::Curves;
        cx.notify();
    }

    /// The names of the variables that are shown.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn shown(&self) -> &[String] {
        &self.shown
    }

    fn kept(&self, which: Which) -> Option<&Kept> {
        match which {
            Which::Healthy => Some(&self.healthy),
            Which::Faulty => self.faulty.as_ref(),
        }
    }

    fn kept_mut(&mut self, which: Which) -> Option<&mut Kept> {
        match which {
            Which::Healthy => Some(&mut self.healthy),
            Which::Faulty => self.faulty.as_mut(),
        }
    }

    /// The runs that there are, with the one that was asked for at the end.
    fn runs(&self) -> impl Iterator<Item = (Which, &Kept)> {
        let healthy = Some((Which::Healthy, &self.healthy)).filter(|own| !own.1.is_empty());
        healthy.into_iter().chain(self.faulty.as_ref().map(|own| (Which::Faulty, own)))
    }

    /// The run that is shown where only one can be.
    fn main(&self) -> &Kept {
        self.kept(self.which).unwrap_or(&self.healthy)
    }

    /// Shows the results of a run. Its messages come with those of the text.
    pub fn set(&mut self, which: Which, results: Results, cx: &mut Context<Self>) {
        let (failed, moves) = (results.failed, results.moves);
        self.replace(which, Kept::new(results), failed, cx);
        if moves {
            cx.emit(Asked::Scene(which));
        }
    }

    /// Shows a run while it goes on.
    pub fn open(&mut self, which: Which, opened: Opened, cx: &mut Context<Self>) {
        let Opened { columns, moves, bodies, .. } = opened;
        let mut new = Kept::live(Results { columns, moves, ..Results::default() });
        if let Some(bodies) = bodies.filter(|_| moves) {
            new.take_scene(Scene::begin(&bodies).map(Rc::new).map_err(SharedString::from));
        }
        self.span = None;
        self.replace(which, new, false, cx);
    }

    /// Takes what is new of a run that goes on.
    pub fn follow_run(&mut self, which: Which, news: &News, cx: &mut Context<Self>) {
        let is_shown = which == self.which;
        let Some(own) = self.kept_mut(which).filter(|own| own.is_live()) else { return };
        own.append(&news.parts);
        if let (Some(picture), Some(Ok(scene))) = (&news.picture, own.scene()) {
            scene.add(picture.time, &picture.places, &picture.bends);
            if is_shown {
                self.motion.update(cx, MotionView::follow_run);
            }
        }
        cx.notify();
    }

    /// Whether a run is shown while it goes on.
    pub fn is_live(&self, which: Which) -> bool {
        self.kept(which).is_some_and(Kept::is_live)
    }

    fn replace(&mut self, which: Which, new: Kept, failed: bool, cx: &mut Context<Self>) {
        let moves = new.results().moves;
        self.forget_question(cx);
        match which {
            Which::Healthy => self.healthy = new,
            Which::Faulty => self.faulty = Some(new),
        }
        self.which = which;
        let there = |name: &String| self.runs().any(|(_, own)| own.number(name).is_some());
        let mut shown = self.shown.clone();
        shown.retain(there);
        if shown.is_empty() {
            let columns = self.main().columns().iter();
            shown = columns.take(FEW).map(|own| own.name.clone()).collect();
        }
        self.shown = shown;
        if failed {
            self.page = Page::Messages;
        } else if self.page == Page::Messages
            || self.page == Page::Motion && !moves
            || self.page == Page::Energy && self.main().results().energy.is_none()
        {
            self.page = Page::Curves;
        }
        self.moment = None;
        cx.emit(Asked::Column(which, 0));
        for name in &self.shown {
            if let Some(number) = self.main().number(name) {
                cx.emit(Asked::Column(which, number));
            }
        }
        // Either run can end first. The one with faults is what somebody asked for.
        self.choose(if self.faulty.is_some() { Which::Faulty } else { which }, cx);
    }

    /// Chooses the run that the pages for energy and motion show.
    fn choose(&mut self, which: Which, cx: &mut Context<Self>) {
        self.which = which;
        let scene = self.main().scene().cloned();
        self.motion.update(cx, |own, cx| own.set(scene, cx));
        cx.notify();
    }

    /// The next run has no faults, or others.
    pub fn forget_faulty(&mut self, cx: &mut Context<Self>) {
        if self.faulty.take().is_some() {
            self.forget_question(cx);
            self.choose(Which::Healthy, cx);
        }
    }

    /// Takes away what a run gave, since the other run is of another model now.
    pub fn forget(&mut self, which: Which, cx: &mut Context<Self>) {
        match which {
            Which::Healthy => {
                self.healthy = Kept::default();
                self.forget_question(cx);
            }
            Which::Faulty => self.forget_faulty(cx),
        }
        cx.notify();
    }

    /// The results of the last run, which are empty before the first one.
    #[cfg(not(target_family = "wasm"))]
    pub fn last(&self) -> &Results {
        self.healthy.results()
    }

    /// The engine no longer has these results. Curves that are here stay.
    pub fn release(&mut self, which: Which, cx: &mut Context<Self>) {
        if let Some(own) = self.kept_mut(which) {
            own.release();
        }
        self.forget_question(cx);
        self.motion.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// Takes the messages about the text and the last run.
    pub fn set_messages(&mut self, messages: Vec<Message>, cx: &mut Context<Self>) {
        self.messages = messages;
        cx.notify();
    }

    /// Takes the names of the parts in the diagram, which messages can lead to.
    pub fn set_parts(&mut self, parts: Vec<String>, cx: &mut Context<Self>) {
        self.parts = parts;
        cx.notify();
    }

    /// Offers the variables of what is selected in the diagram: names of parts
    /// and of ports.
    pub fn follow(&mut self, about: Vec<String>, cx: &mut Context<Self>) {
        if self.about != about {
            self.about = about;
            self.all = false;
            cx.notify();
        }
    }

    /// Turns to the messages. The last curves stay.
    pub fn show_messages(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Messages;
        cx.notify();
    }

    /// Takes the values of a column.
    pub fn arrived(
        &mut self,
        which: Which,
        number: usize,
        values: Vec<f64>,
        cx: &mut Context<Self>,
    ) {
        if let Some(own) = self.kept_mut(which) {
            own.take(number, values);
        }
        if number == 0
            && self
                .whole()
                .is_none_or(|(from, to)| self.span.is_some_and(|own| own.0 < from || own.1 > to))
        {
            // It was a part of a longer run.
            self.span = None;
        }
        cx.notify();
    }

    /// Takes the motion of the mechanisms, or why there is none.
    pub fn arrived_scene(
        &mut self,
        which: Which,
        scene: Result<String, String>,
        cx: &mut Context<Self>,
    ) {
        let scene = scene.and_then(|own| Scene::read(&own));
        let scene = scene.map(Rc::new).map_err(SharedString::from);
        if let Some(own) = self.kept_mut(which) {
            own.take_scene(scene);
        }
        if which == self.which {
            self.choose(which, cx);
        }
    }

    /// The runs whose results the engine can still write into a file.
    fn saved(&self) -> Vec<Which> {
        self.runs().filter(|(_, own)| own.is_there()).map(|(which, _)| which).collect()
    }

    /// The buttons at the right of the tabs.
    fn tools(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let one = matches!(self.page, Page::Energy | Page::Motion);
        let choice = |which: Which, cx: &mut Context<Self>| {
            Button::new(which.title())
                .ghost()
                .xsmall()
                .label(which.title())
                .selected(self.which == which)
                .on_click(cx.listener(move |own, _, _, cx| own.choose(which, cx)))
        };
        let both = self.runs().count() == 2;
        let saved = self.saved();
        let changes: Vec<(Which, String)> = self
            .runs()
            .filter_map(|(which, own)| Some((which, own.results().steered.clone()?)))
            .collect();
        let save = Button::new("csv")
            .ghost()
            .xsmall()
            .icon(IconName::Download)
            .label("CSV")
            .tooltip("Save all recorded values as a table")
            .disabled(saved.is_empty() && changes.is_empty());
        let save = if let ([which], true) = (&saved[..], changes.is_empty()) {
            let which = *which;
            save.on_click(cx.listener(move |_, _, _, cx| cx.emit(Asked::Table(which))))
                .into_any_element()
        } else {
            let view = cx.weak_entity();
            save.dropdown_menu(move |menu, _, _| {
                let single = saved.len() == 1;
                let menu = saved.iter().fold(menu, |menu, which| {
                    let (view, which) = (view.clone(), *which);
                    let title = if single { "All values" } else { which.title() };
                    menu.item(PopupMenuItem::new(title).on_click(move |_, _, cx| {
                        let _ = view.update(cx, |_, cx| cx.emit(Asked::Table(which)));
                    }))
                });
                changes.iter().fold(menu, |menu, (which, text)| {
                    let (view, which, text) = (view.clone(), *which, text.clone());
                    let item = PopupMenuItem::new("Changes of inputs, to repeat the run");
                    menu.item(item.on_click(move |_, _, cx| {
                        let text = text.clone();
                        let _ = view.update(cx, |_, cx| cx.emit(Asked::Changes(which, text)));
                    }))
                })
            })
            .into_any_element()
        };
        h_flex()
            .gap_1()
            .pr_2()
            .when(one && both, |own| {
                own.child(choice(Which::Healthy, cx)).child(choice(Which::Faulty, cx))
            })
            .child(save)
    }

    /// The pages that there are something to see on.
    fn pages(&self) -> Vec<(Page, String)> {
        let messages = match self.messages.len() {
            0 => "Messages".to_owned(),
            count => format!("Messages ({count})"),
        };
        let results = self.main().results();
        let energy = results.energy.is_some().then(|| (Page::Energy, "Energy".to_owned()));
        let motion = results.moves.then(|| (Page::Motion, "Motion".to_owned()));
        let first = [(Page::Curves, "Curves".to_owned()), (Page::Messages, messages)];
        first.into_iter().chain(energy).chain(motion).collect()
    }
}

/// A curve as times and values, for tests.
#[cfg(test)]
pub struct Shown {
    pub name: String,
    pub main: Vec<(f64, f64)>,
    pub healthy: Option<Vec<(f64, f64)>>,
}

#[cfg(test)]
impl ResultsView {
    /// Takes the keys, as after a click on the curves.
    pub fn focus(&self, window: &mut Window, cx: &mut gpui::App) {
        window.focus(&self.focus, cx);
    }

    /// The questions of the menu, each with the run that it is about.
    pub fn offered(&self) -> Vec<(Which, String)> {
        self.questions().into_iter().map(|own| (own.0, own.1.said())).collect()
    }

    /// Where the curves are in the window.
    pub fn place(&self) -> Bounds<Pixels> {
        chart::inner(self.bounds.get())
    }

    /// The part of the time that is shown, if it is not all of it.
    pub fn span(&self) -> Option<Span> {
        self.span
    }

    /// Whether everything has arrived that the curves need.
    pub fn is_whole(&self) -> bool {
        self.runs().all(|(_, own)| {
            let mut shown = self.shown.iter().filter_map(|name| own.number(name));
            own.times().is_some() && shown.all(|number| own.values(number).is_some())
        })
    }

    /// The curves that are shown.
    pub fn read(&self) -> Vec<Shown> {
        let points = |own: &Kept, name: &str| -> Option<Vec<(f64, f64)>> {
            let values = own.values(own.number(name)?)?;
            Some(own.times()?.iter().copied().zip(values.iter().copied()).collect())
        };
        let shown = |name: &String| {
            let healthy = points(&self.healthy, name);
            let (main, healthy) = match &self.faulty {
                Some(own) => (points(own, name), healthy),
                None => (healthy, None),
            };
            Some(Shown { name: name.clone(), main: main?, healthy })
        };
        self.shown.iter().filter_map(shown).collect()
    }

    pub fn scene(&self) -> Option<Rc<Scene>> {
        self.main().scene()?.as_ref().ok().cloned()
    }
}

impl Render for ResultsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.pass_keys(window, cx);
        let pages = self.pages();
        let kinds: Vec<Page> = pages.iter().map(|own| own.0).collect();
        let tabs = TabBar::new("results")
            .underline()
            .small()
            .px_2()
            .selected_index(kinds.iter().position(|own| *own == self.page).unwrap_or(0))
            .children(pages.into_iter().map(|own| own.1))
            .on_click(cx.listener(move |own, number: &usize, _, cx| {
                own.page = kinds.get(*number).copied().unwrap_or(Page::Curves);
                cx.notify();
            }));
        let page: AnyElement = match self.page {
            Page::Curves => self.curves(curves::is_narrow(window), cx),
            Page::Energy => self.energy(cx),
            Page::Motion => self.moving(cx),
            Page::Messages => self.list(cx),
        };
        let theme = cx.theme();
        let (ground, line) = (theme.background, theme.border);
        v_flex()
            .size_full()
            .bg(ground)
            .child(
                h_flex()
                    .flex_none()
                    .w_full()
                    .border_b_1()
                    .border_color(line)
                    .child(div().flex_1().min_w_0().child(tabs))
                    .child(self.tools(cx)),
            )
            .child(div().flex_1().min_h_0().w_full().child(page))
    }
}

#[cfg(test)]
mod tests;
