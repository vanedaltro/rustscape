//! The panel with the results of a run: curves, variables and messages.

mod kept;
mod plot;

pub use plot::number;

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, EventEmitter, Hsla, MouseMoveEvent, PathBuilder, Pixels,
    Render, Window, canvas, div, fill, point, prelude::*, px, size, uniform_list,
};
use gpui_component::checkbox::Checkbox;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tab::TabBar;
use gpui_component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};

use kept::{Kept, Values};

use crate::engine::{Message, Results};
use crate::paint::{Place, label};
use crate::theme;

/// The most messages in the list. A text can have a mistake in every line.
const MOST: usize = 100;
/// How many curves a new run shows if none of the wanted ones is there.
const FEW: usize = 2;

/// What the panel asks of the window.
pub enum Asked {
    /// The values of a column, where 0 has the times.
    Column(usize),
    /// To show a place in the text, in bytes.
    Place(usize),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Curves,
    Messages,
}

/// The results of the last run.
pub struct ResultsView {
    kept: Kept,
    /// What is wrong with the text, and what the last run said.
    messages: Vec<Message>,
    page: Page,
    /// The names of the variables with a curve. They stay for the next run.
    shown: Vec<String>,
    /// The time below the mouse.
    moment: Option<f64>,
    bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl EventEmitter<Asked> for ResultsView {}

impl ResultsView {
    /// An empty panel, which will show these variables.
    pub fn new(shown: &[&str]) -> Self {
        Self {
            kept: Kept::default(),
            messages: Vec::new(),
            page: Page::Curves,
            shown: shown.iter().map(|own| (*own).to_owned()).collect(),
            moment: None,
            bounds: Rc::default(),
        }
    }

    /// Shows the results of a run. Its messages come with those of the text.
    pub fn set(&mut self, results: Results, cx: &mut Context<Self>) {
        let there = |name: &String| results.columns.iter().any(|own| own.name == *name);
        self.shown.retain(there);
        if self.shown.is_empty() {
            self.shown = results.columns.iter().take(FEW).map(|own| own.name.clone()).collect();
        }
        self.page = if results.failed { Page::Messages } else { Page::Curves };
        self.kept = Kept::new(results);
        self.moment = None;
        cx.emit(Asked::Column(0));
        for number in self.numbers() {
            cx.emit(Asked::Column(number));
        }
        cx.notify();
    }

    /// The results of the last run, which are empty before the first one.
    #[cfg(not(target_family = "wasm"))]
    pub fn last(&self) -> &Results {
        self.kept.results()
    }

    /// The engine no longer has these results. Curves that are here stay.
    pub fn release(&mut self, cx: &mut Context<Self>) {
        self.kept.release();
        cx.notify();
    }

    /// Takes the messages about the text and the last run.
    pub fn set_messages(&mut self, messages: Vec<Message>, cx: &mut Context<Self>) {
        self.messages = messages;
        cx.notify();
    }

    /// Turns to the messages. The last curves stay.
    pub fn show_messages(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Messages;
        cx.notify();
    }

    /// Takes the values of a column.
    pub fn arrived(&mut self, number: usize, values: Vec<f64>, cx: &mut Context<Self>) {
        self.kept.take(number, values);
        cx.notify();
    }

    /// The numbers of the columns with a curve, in the order in which they were chosen.
    fn numbers(&self) -> Vec<usize> {
        self.shown.iter().filter_map(|name| self.kept.number(name)).collect()
    }

    fn show(&mut self, name: &str, wanted: bool, cx: &mut Context<Self>) {
        self.shown.retain(|own| own != name);
        if wanted {
            self.shown.push(name.to_owned());
            if let Some(number) = self.kept.number(name)
                && self.kept.values(number).is_none()
            {
                cx.emit(Asked::Column(number));
            }
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let moment = self.kept.values(0).and_then(|times| {
            let (from, to) = (*times.first()?, *times.last()?);
            let area = inner(self.bounds.get());
            let part = f64::from((event.position.x - area.left()) / area.size.width);
            (0.0..=1.0).contains(&part).then_some(from + part * (to - from))
        });
        if moment != self.moment {
            self.moment = moment;
            cx.notify();
        }
    }

    /// Curves with the same unit share a chart.
    fn charts(&self, cx: &App) -> Vec<Chart> {
        let mut charts: Vec<Chart> = Vec::new();
        for (order, number) in self.numbers().into_iter().enumerate() {
            let column = &self.kept.columns()[number - 1];
            let Some(values) = self.kept.values(number) else { continue };
            let curve = Curve {
                name: column.name.clone(),
                values: values.clone(),
                ink: theme::series(order, cx),
            };
            match charts.iter_mut().find(|own| own.unit == column.unit) {
                Some(chart) => chart.curves.push(curve),
                None => charts.push(Chart { unit: column.unit.clone(), curves: vec![curve] }),
            }
        }
        charts
    }

    fn curves(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        if self.kept.columns().is_empty() {
            return div()
                .p_4()
                .text_color(theme.muted_foreground)
                .child("Run the model to see its curves.")
                .into_any_element();
        }
        let picture = Picture {
            charts: self.charts(cx),
            times: self.kept.values(0).cloned().unwrap_or_default(),
            moment: self.moment,
            grid: theme.border,
            soft: theme.muted_foreground,
            line: theme.foreground,
        };
        let bounds = self.bounds.clone();
        let drawing = canvas(
            move |own, _, _| bounds.set(own),
            move |own, (), window, cx| picture.paint(own, window, cx),
        )
        .size_full();
        h_flex()
            .size_full()
            .items_start()
            .child(self.variables(cx))
            .child(
                div()
                    .id("curves")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .on_mouse_move(cx.listener(Self::mouse_move))
                    .on_hover(cx.listener(|own, inside, _, cx| {
                        if !inside {
                            own.moment = None;
                            cx.notify();
                        }
                    }))
                    .child(drawing),
            )
            .into_any_element()
    }

    fn variables(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.weak_entity();
        let columns = Rc::new(self.kept.columns().to_vec());
        let offered: Vec<bool> = (1..=columns.len()).map(|own| self.kept.offers(own)).collect();
        let few = offered.contains(&false);
        let shown = self.shown.clone();
        let soft = cx.theme().muted_foreground;
        let list = uniform_list("variables", columns.len(), move |range, _, _| {
            let row = |number: usize| {
                let column = &columns[number];
                let (view, name) = (view.clone(), column.name.clone());
                let last = column.last.map_or_else(|| "none".to_owned(), plot::number);
                h_flex()
                    .w_full()
                    .px_3()
                    .h(px(26.0))
                    .gap_2()
                    .justify_between()
                    .child(
                        Checkbox::new(number)
                            .small()
                            .label(column.name.clone())
                            .checked(shown.contains(&column.name))
                            .disabled(!offered[number])
                            .on_click(move |wanted, _, cx| {
                                let _ = view.update(cx, |own, cx| own.show(&name, *wanted, cx));
                            }),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(soft)
                            .child(format!("{last} {}", unit(&column.unit))),
                    )
            };
            range.map(row).collect()
        });
        v_flex()
            .w(px(270.0))
            .flex_none()
            .h_full()
            .border_r_1()
            .border_color(cx.theme().border)
            .text_sm()
            .when(few, |own| {
                own.child(
                    div()
                        .px_3()
                        .py_1()
                        .text_xs()
                        .text_color(soft)
                        .child("These are from an earlier run. Run the model to see other curves."),
                )
            })
            .child(list.flex_1().min_h_0())
    }

    fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let messages = self.messages.iter().take(MOST).enumerate().map(|(number, own)| {
            let ink = if own.is_error() { theme.danger } else { theme.ring };
            let place = own.range().map(|own| own.start);
            let title = own.title();
            let title = own.places.first().map_or_else(
                || title.to_owned(),
                |place| format!("{title} in {}, line {}", place.file, place.line),
            );
            v_flex()
                .id(number)
                .px_3()
                .py_1()
                .border_l_2()
                .border_color(ink)
                .child(div().text_color(ink).child(title))
                .child(own.text.clone())
                .children(
                    own.help.clone().map(|own| div().text_color(theme.muted_foreground).child(own)),
                )
                .when_some(place, |own, place| {
                    own.cursor_pointer()
                        .hover(|own| own.bg(theme.list_hover))
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(Asked::Place(place))))
                })
        });
        let nothing = self.messages.is_empty();
        let more = self.messages.len().saturating_sub(MOST);
        v_flex()
            .size_full()
            .p_3()
            .gap_2()
            .text_sm()
            .overflow_y_scrollbar()
            .children(messages)
            .when(more > 0, |own| own.child(format!("There are {more} more messages.")))
            .when(nothing, |own| {
                own.child(div().text_color(theme.muted_foreground).child("There are no messages."))
            })
            .into_any_element()
    }
}

/// A unit as it stands after a value.
fn unit(own: &str) -> &str {
    if own == "1" { "" } else { own }
}

impl Render for ResultsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let messages = match self.messages.len() {
            0 => "Messages".to_owned(),
            count => format!("Messages ({count})"),
        };
        let tabs = TabBar::new("results")
            .underline()
            .small()
            .px_2()
            .selected_index(usize::from(self.page == Page::Messages))
            .child("Curves")
            .child(messages)
            .on_click(cx.listener(|own, number, _, cx| {
                own.page = if *number == 0 { Page::Curves } else { Page::Messages };
                cx.notify();
            }));
        let page = match self.page {
            Page::Curves => self.curves(cx),
            Page::Messages => self.list(cx),
        };
        v_flex()
            .size_full()
            .bg(cx.theme().background)
            .child(tabs)
            .child(div().flex_1().min_h_0().w_full().child(page))
    }
}

struct Curve {
    name: String,
    values: Rc<Values>,
    ink: Hsla,
}

struct Chart {
    unit: String,
    curves: Vec<Curve>,
}

struct Picture {
    charts: Vec<Chart>,
    times: Rc<Values>,
    moment: Option<f64>,
    grid: Hsla,
    soft: Hsla,
    line: Hsla,
}

/// Where curves are drawn, without the numbers at the left and below.
fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (left, below, right) = (px(64.0), px(20.0), px(24.0));
    let wide = (bounds.size.width - left - right).max(px(1.0));
    let high = (bounds.size.height - below).max(px(1.0));
    Bounds::new(bounds.origin + point(left, px(0.0)), size(wide, high))
}

#[expect(clippy::cast_possible_truncation, reason = "pixels")]
fn pixels(value: f64) -> Pixels {
    px(value as f32)
}

impl Picture {
    fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let (Some(from), Some(to)) = (self.times.first().copied(), self.times.last().copied())
        else {
            return;
        };
        let area = inner(bounds);
        let wide = f64::from(area.size.width);
        let x = |time: f64| {
            area.left() + pixels((time - from) / (to - from).max(f64::MIN_POSITIVE) * wide)
        };
        for time in plot::ticks(from, to, wide / 110.0) {
            let line = Bounds::new(point(x(time), area.top()), size(px(1.0), area.size.height));
            window.paint_quad(fill(line, self.grid));
            let at = point(x(time), area.bottom() + px(10.0));
            label(
                &format!("{} s", plot::number(time)),
                at,
                Place::Middle,
                11.0,
                self.soft,
                window,
                cx,
            );
        }
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let high = area.size.height / self.charts.len().max(1) as f32;
        let mut top = area.top();
        for chart in &self.charts {
            let own = Bounds::new(point(area.left(), top), size(area.size.width, high));
            self.chart(chart, own, &x, window, cx);
            top += high;
        }
        if let Some(moment) = self.moment {
            let line = Bounds::new(point(x(moment), area.top()), size(px(1.0), area.size.height));
            window.paint_quad(fill(line, self.soft));
        }
    }

    fn chart(
        &self,
        chart: &Chart,
        area: Bounds<Pixels>,
        x: &dyn Fn(f64) -> Pixels,
        window: &mut Window,
        cx: &mut App,
    ) {
        const HEAD: Pixels = px(24.0);
        let row = self.moment.map(|moment| plot::row(&self.times, moment));
        let mut left = area.left();
        for own in &chart.curves {
            let value = row.map_or_else(|| own.values.last(), |row| own.values.get(row));
            let value = value.map_or_else(String::new, |own| plot::number(*own));
            let text = format!("{}  {value} {}", own.name, unit(&chart.unit));
            let mark = Bounds::new(point(left, area.top() + px(11.0)), size(px(14.0), px(3.0)));
            window.paint_quad(fill(mark, own.ink));
            let at = point(left + px(20.0), area.top() + px(12.0));
            left += label(&text, at, Place::Left, 12.0, self.line, window, cx) + px(40.0);
        }
        let area = Bounds::from_corners(point(area.left(), area.top() + HEAD), area.bottom_right());
        let values = chart.curves.iter().flat_map(|own| own.values.ends());
        let Some((low, high)) = plot::range(values) else { return };
        let tall = f64::from(area.size.height);
        if tall < 10.0 {
            return;
        }
        let y = |value: f64| area.bottom() - pixels((value - low) / (high - low) * tall);
        for value in plot::ticks(low, high, tall / 32.0) {
            let line = Bounds::new(point(area.left(), y(value)), size(area.size.width, px(1.0)));
            window.paint_quad(fill(line, self.grid));
            let at = point(area.left() - px(8.0), y(value));
            label(&plot::number(value), at, Place::Right, 11.0, self.soft, window, cx);
        }
        for own in &chart.curves {
            for piece in own.values.pieces(&self.times, f64::from(area.size.width)).iter() {
                let mut path = PathBuilder::stroke(px(1.75));
                for (number, (time, value)) in piece.iter().enumerate() {
                    let at = point(x(*time), y(*value));
                    if number == 0 { path.move_to(at) } else { path.line_to(at) }
                }
                if piece.len() > 1
                    && let Ok(path) = path.build()
                {
                    window.paint_path(path, own.ink);
                }
            }
        }
    }
}
