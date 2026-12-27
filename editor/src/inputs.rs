//! The inputs of a run that goes on, in a line below the buttons.
//!
//! What somebody writes there changes the run and not the text. The engine
//! notes when it did so, and the results have the list.

use gpui::{Context, Entity, EventEmitter, Render, Subscription, Window, div, prelude::*, px};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};

use crate::engine::Column;
use crate::results::number;

/// Somebody gives an input another value, in its unit.
#[derive(Clone, Debug, PartialEq)]
pub enum Given {
    Value(String, f64),
    /// What was written is no number.
    Wrong(String),
}

struct Line {
    name: String,
    unit: String,
    field: Entity<InputState>,
    /// The text whose value the run has.
    known: String,
    _heard: Subscription,
}

/// The fields. Without a run there are none.
#[derive(Default)]
pub struct Inputs {
    lines: Vec<Line>,
}

impl EventEmitter<Given> for Inputs {}

impl Inputs {
    /// Offers the inputs of a run with their first values.
    pub fn open(&mut self, all: &[Column], window: &mut Window, cx: &mut Context<Self>) {
        let line = |own: &Column, window: &mut Window, cx: &mut Context<Self>| {
            let known = own.last.map_or_default(number);
            let field = cx.new(|cx| InputState::new(window, cx).default_value(known.clone()));
            let name = own.name.clone();
            let heard = cx.subscribe(&field, move |own, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    own.commit(&name, cx);
                }
            });
            Line { name: own.name.clone(), unit: own.unit.clone(), field, known, _heard: heard }
        };
        self.lines = all.iter().map(|own| line(own, window, cx)).collect();
        cx.notify();
    }

    /// The run has ended.
    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.lines.is_empty() {
            self.lines.clear();
            cx.notify();
        }
    }

    pub fn is_open(&self) -> bool {
        !self.lines.is_empty()
    }

    /// Hands over what a field has, unless the run knows it.
    fn commit(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(line) = self.lines.iter_mut().find(|own| own.name == name) else { return };
        let text = line.field.read(cx).value().trim().to_owned();
        if text == line.known {
            return;
        }
        match text.parse::<f64>().ok().filter(|own| own.is_finite()) {
            Some(value) => {
                line.known = text;
                cx.emit(Given::Value(name.to_owned(), value));
            }
            None => cx.emit(Given::Wrong(format!("`{name}` needs a number, not `{text}`"))),
        }
    }

    /// Writes into a field and leaves it.
    #[cfg(test)]
    pub fn write(&mut self, name: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.lines.iter().find(|own| own.name == name).unwrap();
        line.field.update(cx, |own, cx| own.set_value(text.to_owned(), window, cx));
        self.commit(name, cx);
    }
}

impl Render for Inputs {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let soft = theme.muted_foreground;
        let lines = self.lines.iter().map(|own| {
            let unit = if own.unit == "1" { String::new() } else { own.unit.clone() };
            h_flex()
                .gap_2()
                .child(div().text_color(soft).child(own.name.clone()))
                .child(
                    div()
                        .w(px(84.0))
                        .child(Input::new(&own.field).small().aria_label(own.name.clone())),
                )
                .child(div().text_color(soft).child(unit))
        });
        div()
            .id("inputs")
            .flex_none()
            .w_full()
            .max_h(px(96.0))
            .overflow_y_scroll()
            .bg(theme.title_bar)
            .border_b_1()
            .border_color(theme.border)
            .child(
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .px_3()
                    .py_1()
                    .gap_x_4()
                    .gap_y_1()
                    .text_sm()
                    .child(div().child("Inputs"))
                    .children(lines),
            )
    }
}
