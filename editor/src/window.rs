//! The window with its panels, and what connects them.

use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    Context, Entity, Render, SharedString, Subscription, Task, Window, actions, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{Editor, Input, InputState};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Theme, ThemeMode, h_flex, h_resizable,
    resizable_panel, v_flex, v_resizable,
};
use gpui_kit_assets::IconName;

use crate::catalogue::Catalogue;
use crate::diagram::DiagramView;
use crate::document::{Document, News};
use crate::engine::{self, Engine, Event, Message, Plan, Results};
use crate::palette::{Palette, Picked};
use crate::parameters::{Parameters, Wanted};
use crate::results::{Asked, ResultsView, number};

actions!(
    rustscape,
    [
        /// Runs the model.
        Run
    ]
);

/// The model that a visitor sees first, how long it runs and what it shows.
pub const FIRST: &str = include_str!("../../docs/examples/motor.scape");
pub const STOP: &str = "0.5 s";
pub const SHOWN: [&str; 2] = ["rotor.w", "winding.i"];

/// How long a run may need to end by itself after it was stopped.
const PATIENCE: Duration = Duration::from_secs(3);

/// What the engine is doing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    /// It is loaded and compiles the model.
    Beginning,
    Running,
    Stopping,
}

/// All of the window.
pub struct Shell {
    document: Entity<Document>,
    stop: Entity<InputState>,
    diagram: Entity<DiagramView>,
    palette: Entity<Palette>,
    parameters: Entity<Parameters>,
    results: Entity<ResultsView>,
    /// Runs models. It starts with the first run and again after it had to be
    /// ended. The document has another engine for its questions.
    engine: Option<Box<dyn Engine>>,
    listening: Task<()>,
    state: State,
    /// Whether the next run needs a new engine.
    heavy: bool,
    /// Counts the runs, so that an old wish to stop does not end a new one.
    run: usize,
    /// Whether to run as soon as the text has the last change.
    waits: bool,
    said: SharedString,
    /// The text of the last run, which its messages belong to.
    ran: String,
    /// How much of the run is done, from 0 to 1.
    done: f32,
    _heard: [Subscription; 4],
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

    /// The text of the last run.
    #[cfg(test)]
    pub fn ran(&self) -> &str {
        &self.ran
    }

    /// The window with its first model.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let document = cx.new(|cx| Document::new(FIRST, window, cx));
        let stop = cx.new(|cx| InputState::new(window, cx).default_value(STOP));
        let results = cx.new(|_| ResultsView::new(&SHOWN));
        let catalogue = cx.new(|cx| Catalogue::new(document.read(cx).helper().clone(), cx));
        let diagram = cx.new(|cx| DiagramView::new(document.clone(), window, cx));
        let palette = cx.new(|cx| Palette::new(catalogue.clone(), window, cx));
        let parameters =
            cx.new(|cx| Parameters::new(document.clone(), diagram.clone(), catalogue, window, cx));
        let heard = [
            cx.subscribe(&document, |own, document, news, cx| match news {
                News::Messages => {
                    let messages = document.read(cx).messages();
                    own.results.update(cx, |own, cx| own.set_messages(messages, cx));
                    cx.notify();
                }
                News::Done { .. } if own.waits && !document.read(cx).is_changing() => own.start(cx),
                News::Refused { .. } if own.waits => {
                    own.waits = false;
                    own.said = "Not run, since the last change was refused".into();
                    cx.notify();
                }
                // The panels hear these themselves.
                News::Diagram | News::Done { .. } | News::Refused { .. } => {}
            }),
            cx.subscribe(&palette, |own, _, picked, cx| match picked {
                Picked::Look(name) => {
                    own.parameters.update(cx, |own, cx| own.show(name.clone(), cx));
                }
                Picked::Add(name) => own.diagram.update(cx, |own, cx| own.add(name, cx)),
            }),
            cx.subscribe(&parameters, |own, _, Wanted(name), cx| {
                own.diagram.update(cx, |own, cx| own.add(name, cx));
            }),
            cx.subscribe_in(&results, window, |own, _, asked, window, cx| match asked {
                Asked::Column(number) => {
                    if let Some(engine) = &mut own.engine {
                        engine.column(*number);
                    }
                }
                Asked::Place(at) => {
                    own.document.update(cx, |own, cx| own.go(*at, window, cx));
                }
            }),
        ];
        Self {
            diagram,
            document,
            stop,
            palette,
            parameters,
            results,
            engine: None,
            listening: Task::ready(()),
            state: State::Idle,
            heavy: false,
            run: 0,
            waits: false,
            said: "Ready".into(),
            ran: String::new(),
            done: 0.0,
            _heard: heard,
        }
    }

    fn begin(&mut self, _: &Run, _: &mut Window, cx: &mut Context<Self>) {
        if self.state != State::Idle {
            return;
        }
        // A value whose field was not left yet belongs to the model too.
        self.parameters.update(cx, Parameters::commit_all);
        if self.document.read(cx).is_changing() {
            self.waits = true;
            self.said = "Waiting for the last change".into();
            cx.notify();
            return;
        }
        self.start(cx);
    }

    /// Runs the model until this time, for a trial of the program.
    #[cfg(not(target_family = "wasm"))]
    pub fn run_until(&mut self, stop: String, window: &mut Window, cx: &mut Context<Self>) {
        self.stop.update(cx, |own, cx| own.set_value(stop, window, cx));
        self.begin(&Run, window, cx);
    }

    /// How the last run ended and what it gave, unless one is on its way.
    #[cfg(not(target_family = "wasm"))]
    pub fn ended<'c>(&self, cx: &'c gpui::App) -> Option<(&str, &'c Results)> {
        let idle = self.state == State::Idle && !self.waits;
        idle.then(|| (self.said.as_ref(), self.results.read(cx).last()))
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.waits = false;
        let plan = Plan {
            text: self.document.read(cx).now().to_owned(),
            stop: self.stop.read(cx).value().trim().to_owned(),
        };
        if std::mem::take(&mut self.heavy) {
            self.engine = None;
        }
        if self.engine.is_none() {
            let (engine, mut events) = engine::start();
            self.engine = Some(engine);
            self.listening = cx.spawn(async move |own, cx| {
                while let Some(event) = events.next().await {
                    if own.update(cx, |own, cx| own.hear(event, cx)).is_err() {
                        return;
                    }
                }
            });
            self.said = "Loading the engine".into();
        } else {
            self.said = "Compiling".into();
        }
        self.ran.clone_from(&plan.text);
        self.results.update(cx, ResultsView::release);
        self.run += 1;
        self.done = 0.0;
        self.state = State::Beginning;
        if let Some(engine) = &mut self.engine {
            engine.run(plan);
        }
        cx.notify();
    }

    fn halt(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = &mut self.engine else { return };
        engine.stop();
        self.state = State::Stopping;
        self.said = "Stopping".into();
        let run = self.run;
        // A compiler that takes long does not hear the wish.
        cx.spawn(async move |own, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = own.update(cx, |own, cx| {
                if own.state == State::Stopping && own.run == run {
                    own.end("Ended before there were results".into(), cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Gives the engine up. The next run starts a new one.
    fn end(&mut self, said: SharedString, cx: &mut Context<Self>) {
        self.engine = None;
        self.results.update(cx, ResultsView::release);
        self.listening = Task::ready(());
        self.state = State::Idle;
        self.said = said;
        cx.notify();
    }

    fn hear(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Begun => {
                if self.state == State::Beginning {
                    self.said = "Compiling".into();
                }
            }
            Event::Progress { time, stop } => {
                if self.state != State::Stopping {
                    self.state = State::Running;
                    self.said = format!("{} of {} s", number(time), number(stop)).into();
                }
                #[expect(clippy::cast_possible_truncation, reason = "a part for the eye")]
                let done = (time / stop) as f32;
                self.done = done.clamp(0.0, 1.0);
            }
            Event::Failed { messages } => {
                self.state = State::Idle;
                // A mistake outside of the text, such as in the time, has no place.
                self.said = if messages.iter().all(|own| own.places.is_empty()) {
                    "The model did not run".into()
                } else {
                    "The model has a mistake".into()
                };
                self.tell(messages, cx);
                self.results.update(cx, ResultsView::show_messages);
            }
            Event::Results(results) => {
                self.state = State::Idle;
                self.said = ending(&results).into();
                self.heavy = results.is_heavy();
                self.tell(results.messages.clone(), cx);
                self.results.update(cx, |own, cx| own.set(results, cx));
            }
            Event::Column { index, values } => {
                self.results.update(cx, |own, cx| own.arrived(index, values, cx));
            }
            // Nobody asks this engine.
            Event::Answer { .. } => return,
            Event::Broken(trouble) => {
                let ended = trouble.ended;
                self.state = State::Idle;
                self.said = trouble.said().into();
                if ended {
                    self.end(self.said.clone(), cx);
                }
            }
        }
        cx.notify();
    }

    /// Hands over what the run said.
    fn tell(&mut self, messages: Vec<Message>, cx: &mut Context<Self>) {
        let ran = &self.ran;
        self.document.update(cx, |own, cx| own.set_run(messages, ran, cx));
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

    fn bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let idle = self.state == State::Idle;
        let dark = theme.is_dark();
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
            .child(
                Button::new("new")
                    .ghost()
                    .small()
                    .icon(IconName::FilePlus)
                    .label("New")
                    .tooltip("Begin an empty model. Undo brings the old one back.")
                    .on_click(cx.listener(|own, _, window, cx| {
                        own.document.update(cx, |own, cx| own.renew(window, cx));
                    })),
            )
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
                    .disabled(idle || self.state == State::Stopping)
                    .on_click(cx.listener(|own, _, _, cx| own.halt(cx))),
            )
            .child(div().ml_2().text_sm().text_color(theme.muted_foreground).child("Stop after"))
            .child(div().w(px(90.0)).child(Input::new(&self.stop).small()))
            .child(div().ml_2().flex_1().min_w_0().truncate().text_sm().child(self.said.clone()))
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

/// How a run ended, in words.
fn ending(results: &Results) -> String {
    let time = number(results.time);
    match results.why.as_deref() {
        _ if results.failed => format!("The solver gave up at {time} s"),
        Some("memory") => format!("Ended at {time} s, since the memory was used up"),
        Some(_) => format!("Stopped at {time} s"),
        None => format!(
            "Ended at {time} s with {} rows, after {} s",
            results.rows,
            number(results.took)
        ),
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (bar, state) = (self.bar(cx), self.state(cx));
        let theme = cx.theme();
        let running = self.state != State::Idle;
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
        let upper = h_resizable("upper")
            .child(resizable_panel().size(px(420.0)).size_range(px(220.0)..px(4000.0)).child(text))
            .child(
                resizable_panel()
                    .size(px(220.0))
                    .size_range(px(150.0)..px(420.0))
                    .fixed()
                    .child(self.palette.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(560.0))
                    .size_range(px(220.0)..px(4000.0))
                    .child(self.diagram.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(240.0))
                    .size_range(px(170.0)..px(520.0))
                    .fixed()
                    .child(self.parameters.clone()),
            );
        let panels = v_resizable("panels")
            .child(resizable_panel().size(px(520.0)).size_range(px(160.0)..px(4000.0)).child(upper))
            .child(
                resizable_panel()
                    .size(px(300.0))
                    .size_range(px(110.0)..px(4000.0))
                    .child(self.results.clone()),
            );
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .on_action(cx.listener(Self::begin))
            .child(bar)
            .child(
                // It has its height at any time, so that nothing jumps.
                div().flex_none().h(px(2.0)).w_full().when(running, |own| {
                    own.child(div().h_full().w(gpui::relative(self.done)).bg(theme.ring))
                }),
            )
            .child(div().flex_1().min_h_0().child(panels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endings_say_why() {
        let own = Results { rows: 3, time: 0.5, took: 0.012, ..Results::default() };
        assert_eq!(ending(&own), "Ended at 0.5 s with 3 rows, after 0.012 s");
        assert_eq!(
            ending(&Results { why: Some("asked".into()), ..own.clone() }),
            "Stopped at 0.5 s"
        );
        assert_eq!(ending(&Results { failed: true, ..own }), "The solver gave up at 0.5 s");
    }
}
