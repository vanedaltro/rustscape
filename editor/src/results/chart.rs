//! The drawing of curves over time.

use std::rc::Rc;

use gpui::{App, Bounds, Hsla, PathBuilder, Pixels, Window, fill, point, px, size};

use super::kept::Values;
use super::plot::{self, Span};
use crate::paint::{self, Place, label};

/// The height of the line with the names of the curves.
const HEAD: Pixels = px(24.0);
/// How much of its colour a curve has if it is only there for comparison.
const PALE: f32 = 0.45;

/// The values of a variable in one run.
pub struct Trace {
    pub times: Rc<Values>,
    pub values: Rc<Values>,
}

/// A variable with a colour.
pub struct Curve {
    pub name: String,
    /// The run that it is about.
    pub main: Option<Trace>,
    /// The run without faults, if the other one has some.
    pub healthy: Option<Trace>,
    pub ink: Hsla,
}

/// Curves with the same unit.
pub struct Chart {
    pub unit: String,
    pub curves: Vec<Curve>,
}

/// A line at a time with what happens there.
pub struct Mark {
    pub time: f64,
    pub text: String,
}

/// Charts below each other with the same time.
pub struct Picture {
    pub charts: Vec<Chart>,
    pub span: Span,
    /// The time whose values are written, if it is not the last one.
    pub moment: Option<f64>,
    /// Times between which the mouse is pressed, or that somebody has chosen.
    pub chosen: Option<Span>,
    pub marks: Vec<Mark>,
    pub inks: Inks,
}

/// The colours beside those of the curves.
#[derive(Clone, Copy)]
pub struct Inks {
    pub ground: Hsla,
    pub grid: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
    pub mark: Hsla,
}

/// A unit as it stands after a value.
pub fn unit(own: &str) -> &str {
    if own == "1" { "" } else { own }
}

/// Where curves are drawn, without the numbers at the left and below.
pub fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (left, below, right) = (px(64.0), px(20.0), px(24.0));
    let wide = (bounds.size.width - left - right).max(px(1.0));
    let high = (bounds.size.height - below).max(px(1.0));
    Bounds::new(bounds.origin + point(left, px(0.0)), size(wide, high))
}

#[expect(clippy::cast_possible_truncation, reason = "pixels")]
fn pixels(value: f64) -> Pixels {
    px(value as f32)
}

impl Trace {
    fn at(&self, moment: Option<f64>) -> Option<f64> {
        match moment {
            Some(moment) => plot::value(&self.times, &self.values, moment),
            None => self.values.last().copied(),
        }
    }
}

impl Curve {
    /// The name with the values at a time, or the last ones.
    fn title(&self, moment: Option<f64>, own: &str) -> String {
        let text = |trace: &Option<Trace>| {
            let value = trace.as_ref()?.at(moment);
            Some(value.map_or_else(|| "none".to_owned(), plot::number))
        };
        let main = text(&self.main).unwrap_or_default();
        let healthy =
            text(&self.healthy).map_or_else(String::new, |own| format!(", healthy {own}"));
        format!("{}  {main} {}{healthy}", self.name, unit(own)).trim_end().to_owned()
    }
}

impl Picture {
    fn x(&self, area: Bounds<Pixels>, time: f64) -> Pixels {
        let (from, to) = self.span;
        let part = (time - from) / (to - from).max(f64::MIN_POSITIVE);
        area.left() + pixels(part * f64::from(area.size.width))
    }

    /// Draws everything.
    pub fn paint(&self, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let area = inner(bounds);
        let (from, to) = self.span;
        let upright = |at: Pixels, wide: f32| {
            Bounds::new(point(at, area.top()), size(px(wide), area.size.height))
        };
        let low = area.bottom() + px(10.0);
        for time in plot::ticks(from, to, f64::from(area.size.width) / 110.0) {
            let at = self.x(area, time);
            window.paint_quad(fill(upright(at, 1.0), self.inks.grid));
            // The time below the mouse stands there.
            if self.moment.is_some_and(|own| (self.x(area, own) - at).abs() < px(64.0)) {
                continue;
            }
            // Many digits are needed to tell the times of a short span apart.
            let text = format!("{} s", plot::precise(time, to - from));
            label(&text, point(at, low), Place::Middle, 11.0, self.inks.soft, window, cx);
        }
        if let Some((from, to)) = self.chosen {
            let (from, to) = (self.x(area, from.min(to)), self.x(area, from.max(to)));
            // A moment is a line.
            let end = to.max(from + px(2.0));
            let own = Bounds::from_corners(point(from, area.top()), point(end, area.bottom()));
            let part = if from == to { 0.7 } else { 0.2 };
            window.paint_quad(fill(own, self.inks.soft.opacity(part)));
        }
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let high = area.size.height / self.charts.len().max(1) as f32;
        let mut top = area.top();
        for chart in &self.charts {
            let own = Bounds::new(point(area.left(), top), size(area.size.width, high));
            self.chart(chart, own, window, cx);
            top += high;
        }
        let mut line = area.top() + HEAD + px(8.0);
        for own in self.marks.iter().filter(|own| from <= own.time && own.time <= to) {
            let at = self.x(area, own.time);
            window.paint_quad(fill(upright(at, 1.5), self.inks.mark));
            // The text is at the side with more room.
            let is_left = at > area.center().x;
            let (place, by) = if is_left { (Place::Right, -6.0) } else { (Place::Left, 6.0) };
            let wide = paint::width(&own.text, 11.0, window);
            let left = at + px(by) - if is_left { wide } else { px(0.0) };
            // Curves behind the words would make them hard to read.
            let back = Bounds::new(point(left, line - px(7.0)), size(wide, px(14.0)));
            window.paint_quad(fill(back, self.inks.ground.opacity(0.85)));
            label(&own.text, point(at + px(by), line), place, 11.0, self.inks.mark, window, cx);
            line += px(14.0);
        }
        if let Some(moment) = self.moment.filter(|own| (from..=to).contains(own)) {
            let at = self.x(area, moment);
            window.paint_quad(fill(upright(at, 1.0), self.inks.soft));
            let text = format!("{} s", plot::precise(moment, to - from));
            // It stands on the numbers of the grid.
            let back = Bounds::new(point(at - px(40.0), low - px(9.0)), size(px(80.0), px(18.0)));
            window.paint_quad(fill(back, self.inks.ground));
            label(&text, point(at, low), Place::Middle, 11.0, self.inks.line, window, cx);
        }
    }

    /// The names of the curves with their values, as far as there is room.
    fn head(&self, chart: &Chart, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let mut left = area.left();
        for (number, own) in chart.curves.iter().enumerate() {
            if left > area.right() - px(120.0) && number > 0 {
                let text = format!("and {} more", chart.curves.len() - number);
                let at = point(left, area.top() + px(12.0));
                label(&text, at, Place::Left, 12.0, self.inks.soft, window, cx);
                return;
            }
            let mark = Bounds::new(point(left, area.top() + px(11.0)), size(px(14.0), px(3.0)));
            window.paint_quad(fill(mark, own.ink));
            let at = point(left + px(20.0), area.top() + px(12.0));
            let text = own.title(self.moment, &chart.unit);
            left += label(&text, at, Place::Left, 12.0, self.inks.line, window, cx) + px(40.0);
        }
    }

    fn chart(&self, chart: &Chart, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        self.head(chart, area, window, cx);
        let wide = f64::from(area.size.width);
        let pieces = |own: &Trace| own.values.pieces(&own.times, self.span, wide);
        // Those for comparison are below the others.
        let healthy = chart.curves.iter().map(|own| (&own.healthy, own.ink.opacity(PALE)));
        let traces = healthy.chain(chart.curves.iter().map(|own| (&own.main, own.ink)));
        let drawn: Vec<_> =
            traces.filter_map(|(own, ink)| Some((pieces(own.as_ref()?), ink))).collect();
        let values = drawn.iter().flat_map(|(own, _)| own.iter().flatten().map(|own| &own.1));
        let Some((low, high)) = plot::range(values) else { return };
        let area = Bounds::from_corners(point(area.left(), area.top() + HEAD), area.bottom_right());
        let tall = f64::from(area.size.height);
        if tall < 10.0 {
            return;
        }
        let y = |value: f64| area.bottom() - pixels((value - low) / (high - low) * tall);
        for value in plot::ticks(low, high, tall / 32.0) {
            let line = Bounds::new(point(area.left(), y(value)), size(area.size.width, px(1.0)));
            window.paint_quad(fill(line, self.inks.grid));
            let at = point(area.left() - px(8.0), y(value));
            let text = plot::precise(value, high - low);
            label(&text, at, Place::Right, 11.0, self.inks.soft, window, cx);
        }
        for (pieces, ink) in &drawn {
            for piece in pieces.iter().filter(|own| own.len() > 1) {
                let mut path = PathBuilder::stroke(px(1.75));
                for (number, (time, value)) in piece.iter().enumerate() {
                    let at = point(self.x(area, *time), y(*value));
                    if number == 0 { path.move_to(at) } else { path.line_to(at) }
                }
                if let Ok(path) = path.build() {
                    window.paint_path(path, *ink);
                }
            }
        }
        // Dots show which places the values are from.
        let Some(moment) = self.moment else { return };
        for own in &chart.curves {
            for (trace, ink) in [(&own.healthy, own.ink.opacity(PALE)), (&own.main, own.ink)] {
                let value = trace.as_ref().and_then(|own| own.at(Some(moment)));
                if let Some(value) = value.filter(|own| (low..=high).contains(own)) {
                    let at = point(self.x(area, moment) - px(3.5), y(value) - px(3.5));
                    let dot = fill(Bounds::new(at, size(px(7.0), px(7.0))), ink);
                    window.paint_quad(dot.corner_radii(px(3.5)));
                }
            }
        }
    }
}
