//! The curve of a check with its limits, or with the stored curve and how far a run may be
//! away from it.

use std::rc::Rc;

use gpui::{App, Bounds, Hsla, IntoElement, Pixels, Window, canvas, fill, point, prelude::*, px};
use gpui::{Point, size};
use gpui_component::ActiveTheme as _;

use super::answer::Curve;
use crate::paint::{self, Place, label};
use crate::results::{clock as precise, range, thinned, ticks};

const HIGH: f32 = 180.0;

/// A line across the area, with gaps so that nobody takes it for a curve.
fn dashes(from: Point<Pixels>, to: Point<Pixels>, ink: Hsla, window: &mut Window) {
    let flat = from.y == to.y;
    let long = f32::from(if flat { to.x - from.x } else { to.y - from.y });
    let mut at = 0.0;
    while at < long {
        let dash = px((long - at).min(6.0));
        let (place, area) = if flat {
            (from + point(px(at), px(0.0)), size(dash, px(1.5)))
        } else {
            (from + point(px(0.0), px(at)), size(px(1.5), dash))
        };
        window.paint_quad(fill(Bounds::new(place, area), ink));
        at += 10.0;
    }
}

/// All values that have to be in the picture.
fn seen(own: &Curve) -> Vec<f64> {
    let mut all = own.run.1.clone();
    if let Some((_, values)) = &own.stored {
        all.extend(values.iter().flat_map(|value| [value - own.near.0, value + own.near.0]));
    }
    all.extend(own.level);
    all.extend(own.point.map(|own| own.1));
    if !own.is_time {
        all.extend(own.limits.into_iter().flatten());
    }
    all
}

/// The span of time that is shown. A limit that is a time can be after the end of a run.
fn span(own: &Curve) -> Option<(f64, f64)> {
    let mut all = own.run.0.clone();
    all.extend(own.stored.iter().flat_map(|own| &own.0));
    if own.is_time {
        all.extend(own.limits.into_iter().flatten().filter(|own| own.is_finite()));
    }
    let (from, to) = crate::results::ends(&all)?;
    Some(if to > from { (from, to) } else { (from - 1.0, to + 1.0) })
}

pub fn chart(own: Rc<Curve>, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let (grid, soft, ink) = (theme.border, theme.muted_foreground, theme.foreground);
    let (line, wrong) = (crate::theme::series(0, cx), theme.danger);
    let band = Hsla { a: 0.7, ..crate::theme::series(1, cx) };
    let draw = move |bounds: Bounds<Pixels>, (), window: &mut Window, cx: &mut App| {
        let (Some(span), Some((low, high))) = (span(&own), range(&seen(&own))) else { return };
        let (left, above, below) = (px(56.0), px(24.0), px(18.0));
        let area = Bounds::new(
            bounds.origin + point(left, above),
            size(
                (bounds.size.width - left - px(12.0)).max(px(1.0)),
                (bounds.size.height - above - below).max(px(1.0)),
            ),
        );
        let wide = f64::from(f32::from(area.size.width));
        #[expect(clippy::cast_possible_truncation, reason = "pixels")]
        let place = |(time, value): (f64, f64)| {
            let across = ((time - span.0) / (span.1 - span.0)) as f32;
            let up = ((value - low) / (high - low)) as f32;
            point(area.left() + area.size.width * across, area.bottom() - area.size.height * up)
        };
        for time in ticks(span.0, span.1, wide / 80.0) {
            let at = place((time, low)).x;
            window.paint_quad(fill(
                Bounds::new(point(at, area.top()), size(px(1.0), area.size.height)),
                grid,
            ));
            let text = format!("{} s", precise(time, span.1 - span.0));
            label(&text, point(at, area.bottom() + px(9.0)), Place::Middle, 10.0, soft, window, cx);
        }
        for value in ticks(low, high, f64::from(f32::from(area.size.height)) / 30.0) {
            let at = place((span.0, value));
            window.paint_quad(fill(Bounds::new(at, size(area.size.width, px(1.0))), grid));
            let beside = at - point(px(6.0), px(0.0));
            label(&precise(value, high - low), beside, Place::Right, 10.0, soft, window, cx);
        }
        let mut meanings = vec![("run", line)];
        let mut curve = |times: &[f64], values: &[f64], width: f32, ink: Hsla| {
            for piece in thinned(times, values, span, wide) {
                let places: Vec<_> = piece.into_iter().map(place).collect();
                paint::line(&places, width, ink, window);
            }
        };
        if let Some((times, values)) = &own.stored {
            for by in [-own.near.0, own.near.0] {
                let moved: Vec<f64> = values.iter().map(|own| own + by).collect();
                curve(times, &moved, 1.0, band);
            }
            curve(times, values, 1.75, soft);
            meanings.extend([("stored", soft), ("tolerance", band)]);
        }
        curve(&own.run.0, &own.run.1, 1.75, line);
        for limit in own.limits.into_iter().flatten() {
            if own.is_time {
                let at = place((limit, low)).x;
                dashes(point(at, area.top()), point(at, area.bottom()), wrong, window);
            } else {
                let at = place((span.0, limit));
                dashes(at, point(area.right(), at.y), wrong, window);
            }
        }
        if own.limits.iter().any(Option::is_some) {
            meanings.push(("limit", wrong));
        }
        if let Some(level) = own.level {
            let at = place((span.0, level));
            dashes(at, point(area.right(), at.y), soft, window);
            meanings.push(("wanted value", soft));
        }
        if let Some(at) = own.point {
            paint::dot(place(at), 4.0, if own.is_good { ink } else { wrong }, window);
        }
        let marks = [("first", own.first), ("largest", own.largest)];
        for (number, (text, at)) in marks.into_iter().enumerate() {
            let Some([time, stored, value]) = at else { continue };
            // Both are at one moment if the difference only gets smaller.
            if number == 1 && own.first.is_some_and(|own| own[0] == time) {
                continue;
            }
            let (from, to) = (place((time, stored)), place((time, value)));
            paint::line(&[from, to], 1.5, wrong, window);
            paint::dot(to, 3.5, wrong, window);
            let is_right = to.x > area.left() + area.size.width * 0.8;
            let (beside, side) = if is_right { (-8.0, Place::Right) } else { (8.0, Place::Left) };
            // Beside the line of the curve and not on it.
            let down = if to.y > area.bottom() - px(24.0) { -12.0 } else { 12.0 };
            label(text, to + point(px(beside), px(down)), side, 10.0, wrong, window, cx);
        }
        let mut at = bounds.origin + point(px(4.0), px(10.0));
        let unit = if own.unit == "1" { String::new() } else { format!("  [{}]", own.unit) };
        at.x += label(&format!("{}{unit}", own.name), at, Place::Left, 11.0, ink, window, cx)
            + px(16.0);
        for (text, ink) in meanings {
            let mark = Bounds::new(at - point(px(0.0), px(1.0)), size(px(12.0), px(3.0)));
            window.paint_quad(fill(mark, ink));
            let after = at + point(px(17.0), px(0.0));
            at.x = after.x + label(text, after, Place::Left, 11.0, soft, window, cx) + px(14.0);
        }
    };
    canvas(|_, _, _| (), draw).w_full().h(px(HIGH))
}
