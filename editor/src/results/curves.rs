//! The page with curves, and what the mouse does there.

use gpui::{
    AnyElement, App, Context, Div, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Pixels, ScrollDelta, ScrollEvent, Stateful, Window, canvas, div, prelude::*, px,
};
use gpui_component::button::Button;
use gpui_component::{ActiveTheme as _, Sizable as _, h_flex};

use super::chart::{self, Chart, Curve, Inks, Mark, Picture, Trace, inner};
use super::kept::Kept;
use super::plot::{self, Span};
use super::{Page, ResultsView};
use crate::theme;

/// The pixels of a line of the wheel.
const NOTCH: f32 = 20.0;
/// How far the mouse moves before it chooses a span of time.
const LITTLE: Pixels = px(4.0);
/// The width of an answer beside the curves.
const WHY: f32 = 360.0;
/// A window that is not wider has no room for both, so there the answer is alone until
/// somebody closes it.
const NARROW: Pixels = px(800.0);

/// Whether an answer takes the place of the curves.
pub(super) fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width <= NARROW
}

impl ResultsView {
    /// The time of all runs that are shown.
    pub(super) fn whole(&self) -> Option<Span> {
        let ends = self.runs().filter_map(|(_, own)| {
            let times = own.times()?;
            Some((*times.first()?, *times.last()?))
        });
        ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    }

    /// The time below a place in the window, also beside the curves.
    fn time_at(&self, x: Pixels) -> Option<f64> {
        let (from, to) = self.span.or_else(|| self.whole())?;
        let area = inner(self.bounds.get());
        let part = f64::from((x - area.left()) / area.size.width).clamp(0.0, 1.0);
        Some(from + part * (to - from))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        if event.click_count == 2 {
            self.span = None;
            self.pressed = None;
            // The first of the two clicks chose a moment.
            self.pick = None;
            // Another time is below the mouse now.
            self.moment = self.time_at(event.position.x);
        } else {
            self.pressed = self.time_at(event.position.x).map(|own| (own, event.position.x));
            if self.page == Page::Motion {
                self.go(event.position.x, cx);
            }
        }
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            // It was let go outside of the window.
            self.pressed = None;
        } else if self.page == Page::Motion && self.pressed.is_some() {
            self.go(event.position.x, cx);
        }
        let area = inner(self.bounds.get());
        let inside = (area.left()..=area.right()).contains(&event.position.x);
        let moment = self.time_at(event.position.x).filter(|_| inside || self.pressed.is_some());
        if moment != self.moment {
            self.moment = moment;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, cx: &mut Context<Self>) {
        let Some((from, x)) = self.pressed.take() else { return };
        if (event.position.x - x).abs() < LITTLE {
            // The bodies go where somebody has clicked, and so does the question.
            self.go(event.position.x, cx);
            if self.page == Page::Curves {
                self.pick_moment(from);
            }
        } else if let Some(to) = self.time_at(event.position.x)
            && self.page != Page::Motion
            && from != to
        {
            self.span = Some((from.min(to), from.max(to)));
            self.pick = None;
            self.moment = self.time_at(event.position.x);
        }
        cx.notify();
    }

    /// Shows the bodies at the time below the mouse.
    fn go(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if let Some(time) = self.time_at(x) {
            self.motion.update(cx, |own, cx| own.go(time, cx));
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        let Some(whole) = self.whole().filter(|own| own.1 > own.0) else { return };
        let span = self.span.unwrap_or(whole);
        let (x, y) = match event.delta {
            ScrollDelta::Pixels(by) => (by.x.into(), by.y.into()),
            ScrollDelta::Lines(by) => (by.x * NOTCH, by.y * NOTCH),
        };
        let (x, y): (f32, f32) = if event.modifiers.shift && x == 0.0 { (y, 0.0) } else { (x, y) };
        let new = if x.abs() > y.abs() {
            let wide = f64::from(inner(self.bounds.get()).size.width);
            plot::moved(span, whole, -f64::from(x) / wide * (span.1 - span.0))
        } else {
            let at = self.time_at(event.position.x).unwrap_or(span.0);
            plot::zoomed(span, whole, at, f64::from(-y.clamp(-60.0, 60.0) * 0.008).exp())
        };
        self.span = Some(new).filter(|own| *own != whole);
        self.moment = self.time_at(event.position.x);
        cx.stop_propagation();
        cx.notify();
    }

    /// Curves with the same unit share a chart.
    fn charts(&self, cx: &App) -> Vec<Chart> {
        let mut charts: Vec<Chart> = Vec::new();
        let trace = |own: &Kept, name: &str| {
            let values = own.values(own.number(name)?)?.clone();
            Some(Trace { times: own.times()?.clone(), values })
        };
        for (order, name) in self.shown.iter().enumerate() {
            let healthy = trace(&self.healthy, name);
            let (main, healthy) = match &self.faulty {
                Some(own) => (trace(own, name), healthy),
                None => (healthy, None),
            };
            if main.is_none() && healthy.is_none() {
                continue;
            }
            let columns = self.runs().find_map(|(_, own)| own.columns().get(own.number(name)? - 1));
            let unit = columns.map_or_default(|own| own.unit.clone());
            let ink = theme::series(order, cx);
            let curve = Curve { name: name.clone(), main, healthy, ink };
            match charts.iter_mut().find(|own| own.unit == unit) {
                Some(chart) => chart.curves.push(curve),
                None => charts.push(Chart { unit, curves: vec![curve] }),
            }
        }
        charts
    }

    /// When faults began and ended.
    fn marks(&self) -> Vec<Mark> {
        let changes = self.faulty.iter().flat_map(|own| &own.results().changes);
        let mark = |own: &crate::engine::FaultChange| Mark {
            time: own.time,
            text: format!("{} {}", own.fault, if own.began { "begins" } else { "ends" }),
        };
        changes.map(mark).collect()
    }

    /// The drawing with all that the mouse does there.
    fn drawing(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let inks = Inks {
            ground: theme.background,
            grid: theme.border,
            soft: theme.muted_foreground,
            line: theme.foreground,
            mark: theme.danger,
        };
        let span = self.span.or_else(|| self.whole()).unwrap_or_default();
        // The bodies have a time of their own, which the curves show too. While a
        // run goes on, both are at its end.
        let follows = self.page == Page::Motion && !self.main().is_live();
        let rest = follows.then(|| self.motion.read(cx).time());
        let chosen = self.pressed.zip(self.moment).filter(|_| self.page != Page::Motion);
        let picture = Picture {
            charts: self.charts(cx),
            span,
            moment: self.moment.or(rest).or_else(|| Some(self.picked()?.1)),
            chosen: chosen.map(|((from, _), to)| (from, to)).or_else(|| self.picked()),
            marks: self.marks(),
            inks,
        };
        let (is_whole, ring) = (self.span.is_none(), theme.ring);
        let nothing = picture.charts.is_empty();
        let bounds = self.bounds.clone();
        let drawing = canvas(
            move |own, _, _| bounds.set(own),
            move |own, (), window, cx| picture.paint(own, window, cx),
        )
        .size_full();
        div()
            .id("curves")
            .track_focus(&self.focus)
            .border_1()
            .border_color(gpui::transparent_black())
            .focus_visible(|own| own.border_color(ring))
            .on_key_down(cx.listener(|own, event, window, cx| own.key(event, window, cx)))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|own, event, _, cx| own.mouse_down(event, cx)),
            )
            .on_mouse_move(cx.listener(|own, event, _, cx| own.mouse_move(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|own, event, _, cx| own.mouse_up(event, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|own, event, _, cx| own.mouse_up(event, cx)),
            )
            .on_scroll(cx.listener(|own, event, _, cx| own.scroll(event, cx)))
            .on_hover(cx.listener(|own, inside, _, cx| {
                if !inside {
                    own.moment = None;
                    cx.notify();
                }
            }))
            .child(drawing)
            .when(nothing, |own| {
                let text = "Choose variables in the list to see their curves.";
                let text = div().text_sm().text_color(cx.theme().muted_foreground).child(text);
                own.child(div().absolute().top(px(16.0)).left(px(24.0)).child(text))
            })
            .child(
                h_flex()
                    .absolute()
                    .top(px(2.0))
                    .right(px(24.0))
                    .gap_1()
                    .children(self.asks(cx))
                    .when(!is_whole, |own| {
                        own.child(
                            Button::new("whole")
                                .xsmall()
                                .label("Whole time")
                                .tooltip("Show the whole run again (double click)")
                                .on_click(cx.listener(|own, _, _, cx| {
                                    own.span = None;
                                    own.moment = None;
                                    cx.notify();
                                })),
                        )
                    }),
            )
    }

    fn nothing(text: &'static str, cx: &App) -> AnyElement {
        div().p_4().text_color(cx.theme().muted_foreground).child(text).into_any_element()
    }

    /// The page with the list of variables and the curves.
    pub(super) fn curves(&self, is_narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        if self.runs().next().is_none() {
            return Self::nothing("Run the model to see its curves.", cx);
        }
        if is_narrow && self.why.read(cx).is_open() {
            return self.why.clone().into_any_element();
        }
        h_flex()
            .size_full()
            .items_start()
            .child(self.variables(cx))
            .child(self.drawing(cx))
            .when(self.why.read(cx).is_open(), |own| {
                own.child(div().flex_none().w(px(WHY)).h_full().child(self.why.clone()))
            })
            .into_any_element()
    }

    /// The page with the bodies in motion, beside the same curves.
    pub(super) fn moving(&self, cx: &mut Context<Self>) -> AnyElement {
        let line = cx.theme().border;
        h_flex()
            .size_full()
            .items_start()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .border_r_1()
                    .border_color(line)
                    .child(self.motion.clone()),
            )
            .child(self.drawing(cx))
            .into_any_element()
    }
}

/// A value with its unit, for a list.
pub(super) fn written(value: Option<f64>, unit: &str) -> String {
    let value = value.map_or_else(|| "none".to_owned(), plot::number);
    format!("{value} {}", chart::unit(unit)).trim_end().to_owned()
}
