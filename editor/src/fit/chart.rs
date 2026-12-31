//! Measured values as points, with what the model computes as lines, and what is left
//! between both.

use std::rc::Rc;

use gpui::{
    App, Bounds, Hsla, IntoElement, Pixels, Window, canvas, fill, point, prelude::*, px, size,
};
use gpui_component::ActiveTheme as _;

use super::answer::{Series, Step};
use crate::design::title;
use crate::paint::{self, Place, label};
use crate::results::{clock as precise, range, thinned, ticks};

/// The heights of both kinds of charts.
pub const HIGH: f32 = 190.0;
pub const LOW: f32 = 110.0;

/// What a chart shows of a series.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Values,
    /// The measured values without the computed ones.
    Rest,
}

/// Values where a run did not come so far are none.
fn known(own: &[Option<f64>]) -> Vec<f64> {
    own.iter().map(|own| own.unwrap_or(f64::NAN)).collect()
}

/// The values of a series with a letter for their use, and none in place of others.
fn of(series: &Series, values: &[f64], wanted: char) -> Vec<f64> {
    let all = values.iter().zip(series.used.chars());
    all.map(|(own, used)| if used == wanted { *own } else { f64::NAN }).collect()
}

/// The points that a picture needs: where many are at one place, only some of them.
fn points(times: &[f64], values: &[f64], span: (f64, f64), wide: f64) -> Vec<(f64, f64)> {
    let all: (Vec<f64>, Vec<f64>) =
        times.iter().zip(values).filter(|own| own.1.is_finite()).unzip();
    thinned(&all.0, &all.1, span, wide / 2.0).into_iter().flatten().collect()
}

/// Where values are drawn, without the names above and the numbers beside them.
fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (left, above, below) = (px(52.0), px(22.0), px(18.0));
    let wide = (bounds.size.width - left - px(20.0)).max(px(1.0));
    let high = (bounds.size.height - below - above).max(px(1.0));
    Bounds::new(bounds.origin + point(left, above), size(wide, high))
}

/// A mark with its meaning above the chart. The result is where the next one begins.
fn meaning(
    (text, at): (&str, gpui::Point<Pixels>),
    ink: Hsla,
    draw: impl FnOnce(gpui::Point<Pixels>, &mut Window),
    window: &mut Window,
    cx: &mut App,
) -> gpui::Point<Pixels> {
    draw(at + point(px(6.0), px(0.0)), window);
    let wide = label(text, at + point(px(16.0), px(0.0)), Place::Left, 11.0, ink, window, cx);
    at + point(wide + px(28.0), px(0.0))
}

/// A chart of the series with a number. Before the fit there is no `end`.
pub fn chart(
    kind: Kind,
    (series, number): (Rc<Vec<Series>>, usize),
    end: Option<Rc<Step>>,
    cx: &App,
) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (grid, soft, ink) = (theme.border, theme.muted_foreground, theme.foreground);
    let (ground, line) = (theme.background, crate::theme::series(0, cx));
    let draw = move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let Some(own) = series.get(number) else { return };
        let after = end.as_ref().and_then(|end| end.after.get(number)?.as_deref().map(known));
        let before = own.before.as_deref().map(known);
        let (values, lines) = match (kind, &after) {
            (Kind::Values, _) => {
                let all = [(before, soft, "before"), (after, line, "after")];
                let all = all.into_iter().filter_map(|own| Some((own.0?, own.1, own.2)));
                (own.measured.clone(), all.collect::<Vec<_>>())
            }
            (Kind::Rest, Some(after)) => {
                let all = own.measured.iter().zip(after);
                (all.map(|(own, after)| own - after).collect(), Vec::new())
            }
            (Kind::Rest, None) => return,
        };
        let (Some(from), Some(to)) = (own.times.first(), own.times.last()) else { return };
        // One value has room at both sides.
        let span = if to > from { (*from, *to) } else { (from - 1.0, to + 1.0) };
        let zero = [0.0];
        let ends = lines.iter().flat_map(|own| &own.0).chain(&values);
        let ends = ends.chain(if kind == Kind::Rest { &zero[..] } else { &[] });
        let Some((low, high)) = range(ends) else { return };
        let area = inner(bounds);
        let wide = f64::from(f32::from(area.size.width));
        #[expect(clippy::cast_possible_truncation, reason = "pixels")]
        let place = |(time, value): (f64, f64)| {
            let across = ((time - span.0) / (span.1 - span.0)) as f32;
            let up = ((value - low) / (high - low)) as f32;
            point(area.left() + area.size.width * across, area.bottom() - area.size.height * up)
        };
        for own in ticks(span.0, span.1, wide / 80.0) {
            let at = place((own, low)).x;
            let line = Bounds::new(point(at, area.top()), size(px(1.0), area.size.height));
            window.paint_quad(fill(line, grid));
            let text = format!("{} s", precise(own, span.1 - span.0));
            let below = point(at, area.bottom() + px(9.0));
            label(&text, below, Place::Middle, 10.0, soft, window, cx);
        }
        // The small chart needs more than one, or nobody knows how large its values are.
        let apart = if kind == Kind::Rest { 16.0 } else { 30.0 };
        for own in ticks(low, high, f64::from(f32::from(area.size.height)) / apart) {
            let at = place((span.0, own));
            window.paint_quad(fill(Bounds::new(at, size(area.size.width, px(1.0))), grid));
            let beside = at - point(px(6.0), px(0.0));
            label(&precise(own, high - low), beside, Place::Right, 10.0, soft, window, cx);
        }
        for (values, ink, _) in &lines {
            for piece in thinned(&own.times, values, span, wide) {
                let places: Vec<_> = piece.into_iter().map(place).collect();
                paint::line(&places, 1.75, *ink, window);
            }
        }
        // A ring for what the fit has not seen.
        let ring = |at, window: &mut Window| {
            paint::dot(at, 3.5, ink, window);
            paint::dot(at, 2.25, ground, window);
        };
        let full = |at, window: &mut Window| paint::dot(at, 2.5, ink, window);
        let pale = |at, window: &mut Window| paint::dot(at, 1.5, soft, window);
        for at in points(&own.times, &of(own, &values, 'n'), span, wide) {
            pale(place(at), window);
        }
        for at in points(&own.times, &of(own, &values, 'f'), span, wide) {
            full(place(at), window);
        }
        for at in points(&own.times, &of(own, &values, 'c'), span, wide) {
            ring(place(at), window);
        }
        let mut at = bounds.origin + point(px(4.0), px(10.0));
        let text = match kind {
            Kind::Values => title(&own.name, &own.unit),
            Kind::Rest => format!("What is left of {}", own.name),
        };
        at.x += label(&text, at, Place::Left, 11.0, ink, window, cx) + px(16.0);
        if own.used.contains('f') {
            let text = if kind == Kind::Rest { "measured less computed" } else { "measured" };
            at = meaning((text, at), soft, full, window, cx);
        }
        if own.used.contains('c') {
            at = meaning(("only checks", at), soft, ring, window, cx);
        }
        for (_, ink, text) in &lines {
            let mark = |at: gpui::Point<Pixels>, window: &mut Window| {
                let own = Bounds::new(at - point(px(6.0), px(1.0)), size(px(12.0), px(3.0)));
                window.paint_quad(fill(own, *ink));
            };
            at = meaning((text, at), soft, mark, window, cx);
        }
    };
    let high = if kind == Kind::Values { HIGH } else { LOW };
    canvas(|_, _, _| (), draw).w_full().h(px(high))
}
