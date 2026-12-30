//! Why a run did what it did: the answer to one question about a curve, beside the
//! curves.
//!
//! The engine for it has a file of its own, which a browser loads with the first
//! question here. It makes the run again from its plan and says each line of the
//! answer as it is shown, so there is little to do here. An answer goes with its run:
//! [`WhyView::close`] is called for everything that takes the run away.

use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement, KeyDownEvent,
    Render, SharedString, Task, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit_assets::IconName;
use serde::Deserialize;
use serde_json::json;

use crate::engine::{Helper, Kind, Message, Place, Plan, Question as Asked, read_answer, reason};
use crate::results::{Span, number};

/// The numbers of questions begin here, so that they differ from those of others.
const FIRST: u64 = 1 << 35;
/// About how many seconds the engine works before it says how far it is.
const PART: f64 = 0.1;
/// How many steps of the solver the first part has.
const STEPS: f64 = 200.0;

/// A run that was asked about, as its engine got it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub plan: Plan,
    /// What somebody changed while it went on.
    pub changes: Option<String>,
    /// The paths of its own files. The first one is that of the model.
    pub files: Vec<String>,
}

/// What somebody wants to know. A moment is a span whose ends are equal.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// The variable, or nothing for what made the span slow.
    pub name: Option<String>,
    pub span: Span,
}

impl Question {
    /// The question in words.
    pub fn said(&self) -> String {
        let (from, to) = self.span;
        let when = if from == to {
            format!("at {} s", number(from))
        } else {
            format!("from {} s to {} s", number(from), number(to))
        };
        match &self.name {
            Some(name) if from == to => format!("Why {name} {when}?"),
            Some(name) => format!("What changes {name} {when}?"),
            None => format!("What takes the steps {when}?"),
        }
    }
}

/// What the window has to do for the view.
#[derive(Clone, Debug, PartialEq)]
pub enum Wish {
    /// To show a place in the text, or else a part in the diagram.
    Show(Option<Place>, String),
    /// Other parts are marked in the diagram.
    Marks,
}

/// The answer to one step of the question.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Answer {
    ok: bool,
    done: bool,
    /// Where the run is, as long as there is no answer.
    time: Option<f64>,
    messages: Vec<Message>,
    title: String,
    note: String,
    lines: Vec<Line>,
}

/// A line of an answer.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Line {
    kind: String,
    level: u8,
    amount: String,
    text: String,
    component: String,
    place: Option<Place>,
    /// Variables to ask about next.
    next: Vec<String>,
}

/// A question with its answer, if there is one.
struct Step {
    question: Question,
    answer: Option<Rc<Answer>>,
}

/// The view.
pub struct WhyView {
    helper: Entity<Helper>,
    run: Run,
    /// The questions up to the present one, each about a cause in the last.
    trail: Vec<Step>,
    /// There as long as the engine works.
    task: Option<Task<()>>,
    /// The part of the run that was made again, from 0 to 1.
    done: f64,
    trouble: Option<SharedString>,
    focus: FocusHandle,
}

impl EventEmitter<Wish> for WhyView {}

impl WhyView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            helper: cx.new(|_| Helper::of_kind(Kind::Why, FIRST)),
            run: Run::default(),
            trail: Vec::new(),
            task: None,
            done: 0.0,
            trouble: None,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    pub fn is_open(&self) -> bool {
        !self.trail.is_empty()
    }

    /// What has the keys if the answer has them.
    pub fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    /// The run that the answers are about.
    pub fn run(&self) -> &Run {
        &self.run
    }

    fn answer(&self) -> Option<&Rc<Answer>> {
        self.trail.last()?.answer.as_ref()
    }

    /// The answer with its lines, or why there is none, unless the engine works.
    #[cfg(test)]
    pub fn read(&self) -> Option<Vec<String>> {
        if let Some(own) = &self.trouble {
            return Some(vec![own.to_string()]);
        }
        let own = self.answer().filter(|_| self.task.is_none())?;
        let lines = own.lines.iter().map(|own| format!("{} {}", own.amount, own.text));
        Some([own.title.clone(), own.note.clone()].into_iter().chain(lines).collect())
    }

    /// Where the lines of the answer lead to, as their buttons say it.
    #[cfg(test)]
    pub fn ways(&self) -> Vec<(String, Wish)> {
        self.answer()
            .into_iter()
            .flat_map(|own| &own.lines)
            .filter_map(|own| self.way(own))
            .collect()
    }

    /// The names of the parts that the answer is about.
    pub fn marks(&self) -> BTreeSet<String> {
        let lines = self.answer().into_iter().flat_map(|own| &own.lines);
        lines.map(|own| own.component.clone()).filter(|own| !own.is_empty()).collect()
    }

    /// Asks about a run. What was asked before is forgotten.
    pub fn ask(&mut self, run: Run, question: Question, cx: &mut Context<Self>) {
        self.halt(cx);
        self.trail.clear();
        self.run = run;
        self.next(question, cx);
    }

    /// Asks about the same run, so that somebody can go back to the last question.
    pub fn next(&mut self, question: Question, cx: &mut Context<Self>) {
        self.halt(cx);
        self.trail.push(Step { question, answer: None });
        self.begin(cx);
    }

    /// Goes back to the last question.
    pub fn back(&mut self, cx: &mut Context<Self>) {
        self.halt(cx);
        self.trail.pop();
        self.changed(cx);
        // Somebody may have gone on before that one had its answer.
        if self.is_open() && self.answer().is_none() {
            self.begin(cx);
        }
    }

    /// Forgets everything, also a question that has no answer yet.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_open() {
            self.halt(cx);
            self.trail.clear();
            self.run = Run::default();
            self.changed(cx);
        }
    }

    fn changed(&mut self, cx: &mut Context<Self>) {
        self.trouble = None;
        cx.emit(Wish::Marks);
        cx.notify();
    }

    /// Ends the engine in the middle of its work. It cannot hear that somebody wants
    /// something else.
    fn halt(&mut self, cx: &mut Context<Self>) {
        if self.task.take().is_some() {
            self.helper.update(cx, |own, _| own.end());
        }
    }

    fn begin(&mut self, cx: &mut Context<Self>) {
        let Some(Step { question, .. }) = self.trail.last() else { return };
        let (Run { plan, changes, .. }, (from, to)) = (&self.run, question.span);
        let action = json!({"act": "ask", "plan": plan, "changes": changes,
            "name": question.name, "from": from, "to": to});
        self.changed(cx);
        self.done = 0.0;
        self.task = Some(cx.spawn(async move |own, cx| {
            let (mut action, mut steps, mut begin) = (action, STEPS, None);
            loop {
                let Ok(wanted) = own.update(cx, |own, cx| {
                    let shapes = own.run.plan.model.shapes.clone();
                    let question = Asked::Why { action, shapes };
                    own.helper.update(cx, |own, cx| own.ask(question, cx))
                }) else {
                    return;
                };
                let answer = wanted.await.ok();
                let Ok(true) = own.update(cx, |own, cx| own.hear(answer, to, cx)) else { return };
                // The first answer comes after the compiler and says nothing about steps.
                let now = cx.background_executor().now();
                if let Some(begin) = begin.replace(now) {
                    let took = (now - begin).as_secs_f64().max(0.001);
                    steps = (steps * (PART / took).clamp(0.2, 4.0)).clamp(1.0, 1e9);
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "1 to 1e9"
                )]
                let whole = steps as u32;
                action = json!({"act": "advance", "steps": whole});
            }
        }));
    }

    /// Takes an answer of the engine, and says whether there is more to do.
    fn hear(&mut self, answer: Option<String>, to: f64, cx: &mut Context<Self>) -> bool {
        cx.notify();
        match answer.map(|own| read_answer::<Answer>(&own)) {
            Some(Ok(own)) if own.ok && !own.done => {
                self.done = (own.time.unwrap_or(0.0) / to).clamp(0.0, 1.0);
                return true;
            }
            Some(Ok(own)) if own.ok => {
                if let Some(step) = self.trail.last_mut() {
                    step.answer = Some(Rc::new(own));
                }
                self.changed(cx);
            }
            Some(Ok(own)) => {
                let help = own.messages.first().and_then(|own| own.help.clone());
                let help = help.map_or_else(String::new, |own| format!("; {own}"));
                let why = format!("There is no answer: {}{help}", reason(own.messages));
                self.trouble = Some(why.into());
            }
            Some(Err(why)) => self.trouble = Some(format!("There is no answer. {why}").into()),
            None => {
                let why = self.helper.read(cx).trouble().unwrap_or("The engine gave no answer");
                self.trouble = Some(format!("There is no answer. {why}").into());
            }
        }
        self.task = None;
        false
    }
}

/// The part of the model that a component is, or is in.
pub fn part(component: &str) -> &str {
    component.split('.').next().unwrap_or(component)
}

impl WhyView {
    /// Where a line leads to, with what the button for it says.
    fn way(&self, own: &Line) -> Option<(String, Wish)> {
        let files = &self.run.files;
        let is_own = |place: &&Place| files.contains(&place.file);
        if let Some(place) = own.place.as_ref().filter(is_own) {
            let file = if place.file == files[0] { "" } else { &*place.file };
            let said = format!("{file} line {}", place.line);
            return Some((said.trim().to_owned(), Wish::Show(Some(place.clone()), String::new())));
        }
        // What stands in the library helps less than the part that has it.
        let part = part(&own.component);
        let model = files.first().and_then(|own| own.strip_suffix(".scape"));
        (!part.is_empty() && Some(part) != model)
            .then(|| (format!("Show {part}"), Wish::Show(None, part.to_owned())))
    }

    fn line(&self, number: usize, own: &Line, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let is_soft = matches!(&*own.kind, "condition" | "rest" | "more" | "note" | "group");
        let ink = if is_soft { theme.muted_foreground } else { theme.foreground };
        let small = |id: &'static str, at: usize, label: String| {
            Button::new((id, 100 * number + at)).ghost().xsmall().label(label)
        };
        let span = self.trail.last().map_or((0.0, 0.0), |own| own.question.span);
        let mut ways: Vec<Button> = Vec::new();
        for (at, name) in own.next.iter().enumerate() {
            let question = Question { name: Some(name.clone()), span };
            let follow = cx.listener(move |own, _, window, cx| {
                window.focus(&own.focus, cx);
                own.next(question.clone(), cx);
            });
            ways.push(small("why-next", at, format!("Why {name}?")).on_click(follow));
        }
        if let Some((said, wish)) = self.way(own) {
            let show = cx.listener(move |_, _, _, cx| cx.emit(wish.clone()));
            ways.push(small("why-place", 0, said).on_click(show));
        }
        v_flex()
            .pl(px(14.0 * f32::from(own.level)))
            .text_color(ink)
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .when(!own.amount.is_empty(), |line| {
                        let amount = own.amount.clone();
                        line.child(div().font_weight(FontWeight::SEMIBOLD).child(amount))
                    })
                    .child(div().flex_1().min_w(px(120.0)).child(own.text.replace('`', ""))),
            )
            .child(h_flex().flex_wrap().children(ways))
            .into_any_element()
    }

    fn top(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let title = self.trail.last().map_or_default(|own| own.question.said());
        h_flex()
            .items_start()
            .gap_1()
            .when(self.trail.len() > 1, |own| {
                own.child(
                    Button::new("why-back")
                        .ghost()
                        .xsmall()
                        .icon(IconName::ChevronLeft)
                        .accessibility_label("Back to the last question")
                        .tooltip("Back to the last question (Backspace)")
                        .on_click(cx.listener(|own, _, window, cx| {
                            window.focus(&own.focus, cx);
                            own.back(cx);
                        })),
                )
            })
            .child(div().flex_1().min_w_0().font_weight(FontWeight::SEMIBOLD).child(title))
            .child(Button::new("why-close").ghost().xsmall().label("Close").on_click(cx.listener(
                |own, _, window, cx| {
                    window.focus(&own.focus, cx);
                    own.close(cx);
                },
            )))
    }

    fn give_up(&mut self, cx: &mut Context<Self>) {
        self.halt(cx);
        self.trouble = Some("There is no answer. It was given up.".into());
        cx.notify();
    }
}

impl Render for WhyView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut all: Vec<AnyElement> = Vec::new();
        if self.task.is_some() {
            let said = if self.done > 0.0 {
                format!("Making the run again: {:.0} %", 100.0 * self.done)
            } else {
                "Loading the engine and compiling".to_owned()
            };
            let stop = Button::new("why-stop").small().icon(IconName::Square).label("Give up");
            let stop = stop.on_click(cx.listener(|own, _, _, cx| own.give_up(cx)));
            all.push(h_flex().gap_2().child(stop).child(said).into_any_element());
        }
        if let Some(why) = &self.trouble {
            all.push(div().text_color(cx.theme().danger).child(why.clone()).into_any_element());
        }
        if let Some(own) = self.answer().cloned() {
            all.push(div().child(own.title.replace('`', "")).into_any_element());
            if !own.note.is_empty() {
                let soft = cx.theme().muted_foreground;
                all.push(div().text_color(soft).child(own.note.clone()).into_any_element());
            }
            let lines = own.lines.iter().enumerate();
            all.extend(lines.map(|(number, own)| self.line(number, own, cx)));
        }
        let (line, ring) = (cx.theme().border, cx.theme().ring);
        v_flex()
            .id("why")
            .track_focus(&self.focus)
            .size_full()
            .text_sm()
            .border_1()
            .border_color(line)
            .focus_visible(|own| own.border_color(ring))
            .on_key_down(cx.listener(|own, event: &KeyDownEvent, window, cx| {
                match &*event.keystroke.key {
                    "escape" => {
                        window.focus(&own.focus, cx);
                        own.close(cx);
                    }
                    "backspace" if own.trail.len() > 1 => own.back(cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(div().flex_none().w_full().px_3().py_1().child(self.top(cx)))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scrollbar()
                    .child(v_flex().w_full().px_3().pb_3().pr(px(20.0)).gap(px(6.0)).children(all)),
            )
    }
}
