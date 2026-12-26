//! The window with its panels, and what connects them.

use std::time::Duration;

use futures::StreamExt as _;
use gpui::{
    Context, Entity, Render, SharedString, Subscription, Task, Window, actions, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::highlighter::{Diagnostic, DiagnosticSeverity};
use gpui_component::input::{
    Editor, EditorState, Input, InputEvent, InputState, Position, TabSize,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Theme, ThemeMode, h_flex, h_resizable,
    resizable_panel, v_flex, v_resizable,
};
use gpui_kit_assets::IconName;

use crate::diagram::{self, DiagramView};
use crate::engine::{self, Engine, Event, Message, Place, Plan, Results};
use crate::palette::Palette;
use crate::results::{Asked, ResultsView, number};
use crate::scape;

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
    text: Entity<EditorState>,
    stop: Entity<InputState>,
    diagram: Entity<DiagramView>,
    palette: Entity<Palette>,
    results: Entity<ResultsView>,
    /// Starts with the first run and again after it had to be ended.
    engine: Option<Box<dyn Engine>>,
    listening: Task<()>,
    state: State,
    /// Whether the next run needs a new engine.
    heavy: bool,
    /// Counts the runs, so that an old wish to stop does not end a new one.
    run: usize,
    said: SharedString,
    /// The text of the last run, which its messages belong to.
    ran: String,
    /// How much of the run is done, from 0 to 1.
    done: f32,
    _heard: [Subscription; 2],
}

impl Shell {
    /// The window with its first model.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            let mut text = EditorState::new(window, cx)
                .language(scape::NAME)
                .line_number(true)
                .soft_wrap(false)
                .folding(false)
                .tab_size(TabSize { tab_size: 4, hard_tabs: false })
                .default_value(FIRST);
            text.set_highlighter_factory(scape::factory(), cx);
            text
        });
        let stop = cx.new(|cx| InputState::new(window, cx).default_value(STOP));
        let results = cx.new(|_| ResultsView::new(&SHOWN));
        let heard = [
            cx.subscribe(&text, |_, text, event, cx| {
                // Marks belong to the text that was run.
                if matches!(event, InputEvent::Change) {
                    text.update(cx, |text, _| {
                        if let Some(marks) = text.diagnostics_mut() {
                            marks.clear();
                        }
                    });
                }
            }),
            cx.subscribe_in(&results, window, |own, _, asked, window, cx| match asked {
                Asked::Column(number) => {
                    if let Some(engine) = &mut own.engine {
                        engine.column(*number);
                    }
                }
                Asked::Place(place) => own.go(place, window, cx),
            }),
        ];
        Self {
            text,
            stop,
            diagram: cx.new(|cx| DiagramView::new(diagram::motor(), cx)),
            palette: cx.new(|cx| Palette::new(window, cx)),
            results,
            engine: None,
            listening: Task::ready(()),
            state: State::Idle,
            heavy: false,
            run: 0,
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
        let plan = Plan {
            text: self.text.read(cx).value().to_string(),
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
                self.mark(&messages, cx);
                self.results.update(cx, |own, cx| own.set_messages(messages, cx));
            }
            Event::Results(results) => {
                self.state = State::Idle;
                self.said = ending(&results).into();
                self.heavy = results.is_heavy();
                self.mark(&results.messages, cx);
                self.results.update(cx, |own, cx| own.set(results, cx));
            }
            Event::Column { index, values } => {
                self.results.update(cx, |own, cx| own.arrived(index, values, cx));
            }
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

    /// Underlines the places of messages in the text.
    fn mark(&mut self, messages: &[Message], cx: &mut Context<Self>) {
        let ran = &self.ran;
        self.text.update(cx, |text, cx| {
            let own = text.text().clone();
            let Some(marks) = text.diagnostics_mut() else { return };
            marks.reset(&own);
            for (start, end, message) in places(&own.to_string(), ran, messages) {
                let severity = if message.is_error() {
                    DiagnosticSeverity::Error
                } else {
                    DiagnosticSeverity::Warning
                };
                marks.push(
                    Diagnostic::new(start..end, message.text.clone()).with_severity(severity),
                );
            }
            cx.notify();
        });
    }

    fn go(&mut self, place: &Place, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |text, cx| text.set_cursor_position(position(place), window, cx));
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

/// Where messages about the text `ran` stand in `text`, in its order, as the
/// editor needs them. Lines of a text that was changed since may be others.
fn places<'m>(
    text: &str,
    ran: &str,
    messages: &'m [Message],
) -> Vec<(Position, Position, &'m Message)> {
    if text != ran {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    let place = |message: &'m Message| {
        let start = position(message.place()?);
        let line = lines.get(usize::try_from(start.line).ok()?)?;
        let end = Position::new(start.line, start.character + word(line, start.character));
        Some((start, end, message))
    };
    let mut found: Vec<_> = messages.iter().filter_map(place).collect();
    found.sort_by_key(|(start, ..)| *start);
    found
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

/// A place of the compiler, which counts from one, for the text editor.
fn position(place: &Place) -> Position {
    Position::new(place.line.saturating_sub(1), place.column.saturating_sub(1))
}

/// The length of the word at a column, or of one letter where there is none.
fn word(line: &str, column: u32) -> u32 {
    let letters = line.chars().skip(usize::try_from(column).unwrap_or(usize::MAX));
    let count = letters.take_while(|own| own.is_alphanumeric() || *own == '_').count();
    u32::try_from(count).unwrap_or(u32::MAX).max(1)
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = self.bar(cx);
        let theme = cx.theme();
        let running = self.state != State::Idle;
        let text = Editor::new(&self.text).appearance(false).bordered(false).size_full();
        let upper = h_resizable("upper")
            .child(
                resizable_panel()
                    .size(px(220.0))
                    .size_range(px(150.0)..px(420.0))
                    .fixed()
                    .child(self.palette.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(640.0))
                    .size_range(px(220.0)..px(4000.0))
                    .child(self.diagram.clone()),
            )
            .child(
                resizable_panel()
                    .size(px(520.0))
                    .size_range(px(220.0)..px(4000.0))
                    .child(div().size_full().bg(theme.background).child(text)),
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
    fn marks_cover_a_word() {
        assert_eq!(word("  x_1 == 2", 2), 3);
        assert_eq!(word("  x_1 == 2", 6), 1);
        assert_eq!(word("é", 9), 1);
        let place = Place { file: "a.scape".to_owned(), line: 3, column: 1 };
        assert_eq!(position(&place), Position::new(2, 0));
    }

    #[test]
    fn messages_are_marked_only_in_the_text_that_ran() {
        let message = |file: &str, line, column| Message {
            severity: "error".to_owned(),
            text: String::new(),
            help: None,
            places: vec![Place { file: file.to_owned(), line, column }],
        };
        let all = [
            message("a.scape", 2, 1),
            message("battery/cell.scape", 1, 1),
            message("a.scape", 9, 1),
            message("a.scape", 1, 3),
        ];
        let text = "a bc\ndef";
        let found: Vec<_> = places(text, text, &all).iter().map(|own| (own.0, own.1)).collect();
        let at = Position::new;
        assert_eq!(found, [(at(0, 2), at(0, 4)), (at(1, 0), at(1, 3))]);
        assert_eq!(places("new\na bc\ndef", text, &all).len(), 0);
    }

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
