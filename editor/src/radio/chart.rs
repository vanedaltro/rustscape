//! Curves over the frequency, and the lines of a spectrum.

use gpui::{App, Bounds, ContentMask, Hsla, Pixels, Window, fill, point, px, size};

use super::question::{hertz, scale};
use crate::paint::{self, Place, label};
use crate::results::{clock as precise, range, thinned, ticks};

/// The height of the line with the names of the curves.
const HEAD: f32 = 20.0;

/// The colours beside those of the curves.
#[derive(Clone, Copy)]
pub struct Inks {
    pub grid: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
    pub ground: Hsla,
}

/// The part of the frequencies that is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    pub low: f64,
    pub high: f64,
    /// Whether equal factors have equal lengths.
    pub decade: bool,
}

impl Axis {
    /// The axis of some frequencies, which rise.
    pub fn new(frequencies: &[f64], decade: bool) -> Self {
        let low = frequencies.first().copied().unwrap_or(0.0);
        let high = frequencies.last().copied().unwrap_or(1.0);
        // One frequency has room at both sides.
        let (low, high) = if high > low { (low, high) } else { (low * 0.9, low * 1.1 + 1e-9) };
        Self { low, high, decade: decade && low > 0.0 }
    }

    /// Where a frequency is, from 0 to 1.
    pub fn part(&self, own: f64) -> f64 {
        if self.decade {
            (own / self.low).log10() / (self.high / self.low).log10()
        } else {
            (own - self.low) / (self.high - self.low)
        }
    }

    /// The frequencies with a line of the grid, for about `count` of them.
    pub fn ticks(&self, count: f64) -> Vec<f64> {
        if !self.decade {
            return ticks(self.low, self.high, count);
        }
        let decades = (self.high / self.low).log10();
        if decades < 1.0 {
            return ticks(self.low, self.high, count);
        }
        let steps: &[f64] = if decades * 3.0 <= count { &[1.0, 2.0, 5.0] } else { &[1.0] };
        #[expect(clippy::cast_possible_truncation, reason = "a small count")]
        let (first, last) =
            (self.low.log10().floor() as i32, self.high.log10().ceil().min(300.0) as i32);
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "above 0")]
        let every = (decades / count.max(1.0)).ceil().max(1.0) as usize;
        let all = (first..=last).step_by(every);
        let all = all.flat_map(|own| steps.iter().map(move |step| step * 10_f64.powi(own)));
        let room = 1.0 + 1e-9;
        all.filter(|own| self.low <= own * room && *own <= self.high * room).collect()
    }

    /// The row of the frequency that is nearest to a place in the picture.
    pub fn row(&self, frequencies: &[f64], bounds: Bounds<Pixels>, at: Pixels) -> Option<usize> {
        let area = inner(bounds);
        let wanted = f64::from((at - area.left()) / area.size.width);
        let far = |own: &f64| (self.part(*own) - wanted).abs();
        let all = frequencies.iter().enumerate().map(|(row, own)| (far(own), row));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|own| own.1)
    }

    fn x(&self, area: Bounds<Pixels>, own: f64) -> Pixels {
        area.left() + area.size.width * short(self.part(own))
    }

    /// The numbers and the lines of the grid for the frequencies.
    fn paint(&self, area: Bounds<Pixels>, inks: Inks, window: &mut Window, cx: &mut App) {
        let (size, unit) = scale(self.high);
        let span = (self.high - self.low) / size;
        for own in self.ticks(f64::from(f32::from(area.size.width)) / 80.0) {
            let at = self.x(area, own);
            window.paint_quad(fill(upright(area, at, 1.0), inks.grid));
            let text = if self.decade {
                hertz(own)
            } else {
                format!("{} {unit}", precise(own / size, span))
            };
            let place = point(at, area.bottom() + px(9.0));
            label(&text, place, Place::Middle, 10.0, inks.soft, window, cx);
        }
    }
}

#[expect(clippy::cast_possible_truncation, reason = "pixels")]
fn short(own: f64) -> f32 {
    own as f32
}

fn upright(area: Bounds<Pixels>, at: Pixels, wide: f32) -> Bounds<Pixels> {
    Bounds::new(point(at, area.top()), size(px(wide), area.size.height))
}

/// Where curves are drawn, without the names above and the numbers beside them.
fn inner(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let (left, right, below) = (px(48.0), px(26.0), px(18.0));
    let wide = (bounds.size.width - left - right).max(px(1.0));
    let high = (bounds.size.height - below - px(HEAD)).max(px(1.0));
    Bounds::new(bounds.origin + point(left, px(HEAD)), size(wide, high))
}

/// The numbers and the lines of the grid for the values. The result is the place of a
/// value.
fn values(
    area: Bounds<Pixels>,
    (low, high): (f64, f64),
    grid: &[f64],
    inks: Inks,
    window: &mut Window,
    cx: &mut App,
) -> impl Fn(f64) -> Pixels + use<> {
    let y = move |own: f64| area.bottom() - area.size.height * short((own - low) / (high - low));
    for own in grid.iter().copied() {
        let line = Bounds::new(point(area.left(), y(own)), size(area.size.width, px(1.0)));
        window.paint_quad(fill(line, inks.grid));
        let at = point(area.left() - px(6.0), y(own));
        label(&precise(own, high - low), at, Place::Right, 10.0, inks.soft, window, cx);
    }
    y
}

/// A curve over the frequency.
pub struct Curve {
    pub name: String,
    pub values: Vec<f64>,
    pub ink: Hsla,
}

/// Curves with the same unit.
pub struct Chart {
    pub title: &'static str,
    pub curves: Vec<Curve>,
    /// Whether 180 degrees are the same as -180, so that a jump there is no line.
    pub turns: bool,
    /// Values above this say nothing more, such as a stability without a bound.
    pub most: Option<f64>,
    /// What is further below the highest value than this is only rounding, as at the
    /// frequency where nothing comes back, and would leave no room for the rest.
    pub depth: Option<f64>,
}

/// The curves of a phase without the lines from one end of the scale to the other.
fn without_jumps(xs: &[f64], values: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let mut own = (Vec::new(), Vec::new());
    for (row, (x, value)) in xs.iter().zip(values).enumerate() {
        if row > 0 && (value - values[row - 1]).abs() > 180.0 {
            own.0.push(*x);
            own.1.push(f64::NAN);
        }
        own.0.push(*x);
        own.1.push(*value);
    }
    own
}

impl Chart {
    /// Draws the curves with a marker at a row.
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        (axis, frequencies, row): (Axis, &[f64], usize),
        inks: Inks,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = inner(bounds);
        let place = point(bounds.left() + px(4.0), bounds.top() + px(9.0));
        let wide = label(self.title, place, Place::Left, 11.0, inks.soft, window, cx);
        let mut left = place.x + wide + px(14.0);
        for own in &self.curves {
            let mark = Bounds::new(point(left, place.y - px(1.0)), size(px(12.0), px(3.0)));
            window.paint_quad(fill(mark, own.ink));
            let at = point(left + px(16.0), place.y);
            left += label(&own.name, at, Place::Left, 11.0, inks.line, window, cx) + px(28.0);
        }
        axis.paint(area, inks, window, cx);
        let below = |own: &f64| self.most.is_none_or(|most| *own <= most);
        let all = self.curves.iter().flat_map(|own| &own.values).filter(|own| below(own));
        let Some(mut ends) = range(all) else { return };
        if let Some(depth) = self.depth {
            ends.0 = ends.0.max(ends.1 - depth);
        }
        // The whole turn, or enough that rounding does not look like a curve.
        let ends = if self.turns {
            (-190.0, 190.0)
        } else {
            let room = (0.01 - (ends.1 - ends.0)).max(0.0) / 2.0;
            (ends.0 - room, ends.1 + room)
        };
        let grid = if self.turns {
            vec![-180.0, -90.0, 0.0, 90.0, 180.0]
        } else {
            ticks(ends.0, ends.1, f64::from(f32::from(area.size.height)) / 26.0)
        };
        let y = values(area, ends, &grid, inks, window, cx);
        let xs: Vec<f64> = frequencies.iter().map(|own| axis.part(*own)).collect();
        let place =
            |(x, value): (f64, f64)| point(area.left() + area.size.width * short(x), y(value));
        window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
            for own in &self.curves {
                let columns = f64::from(f32::from(area.size.width));
                let pieces = if self.turns {
                    let (xs, values) = without_jumps(&xs, &own.values);
                    thinned(&xs, &values, (0.0, 1.0), columns)
                } else {
                    thinned(&xs, &own.values, (0.0, 1.0), columns)
                };
                for piece in pieces {
                    let places: Vec<_> = piece.into_iter().map(place).collect();
                    match &places[..] {
                        [one] => paint::dot(*one, 2.0, own.ink, window),
                        all => paint::line(all, 1.75, own.ink, window),
                    }
                }
            }
        });
        let Some(x) = xs.get(row).copied() else { return };
        let at = area.left() + area.size.width * short(x);
        window.paint_quad(fill(upright(area, at, 1.0), inks.soft));
        for own in &self.curves {
            let value = own.values.get(row).copied().unwrap_or(f64::NAN);
            if (ends.0..=ends.1).contains(&value) {
                paint::dot(place((x, value)), 3.5, own.ink, window);
            }
        }
    }
}

/// The lines of a spectrum, as decibels over one unit.
pub struct Lines {
    pub title: String,
    /// Frequencies with their peaks in decibels.
    pub all: Vec<(f64, f64)>,
    pub ink: Hsla,
}

impl Lines {
    /// Draws the lines with a marker at one of them.
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        (axis, chosen): (Axis, usize),
        inks: Inks,
        window: &mut Window,
        cx: &mut App,
    ) {
        let area = inner(bounds);
        let place = point(bounds.left() + px(4.0), bounds.top() + px(9.0));
        label(&self.title, place, Place::Left, 11.0, inks.line, window, cx);
        // A line at the end of the axis is not cut in half.
        let area =
            Bounds::new(area.origin + point(px(8.0), px(0.0)), area.size - size(px(8.0), px(0.0)));
        axis.paint(area, inks, window, cx);
        let shown = |own: &&(f64, f64)| (axis.low..=axis.high).contains(&own.0);
        let sizes: Vec<f64> = self.all.iter().filter(shown).map(|own| own.1).collect();
        let Some(ends) = range(&sizes) else { return };
        let grid = ticks(ends.0, ends.1, f64::from(f32::from(area.size.height)) / 26.0);
        let y = values(area, ends, &grid, inks, window, cx);
        for (number, own) in self.all.iter().enumerate().filter(|own| shown(&own.1)) {
            let at = axis.x(area, own.0);
            let (wide, ink) = if number == chosen { (3.0, inks.line) } else { (2.0, self.ink) };
            let top = point(at - px(wide / 2.0), y(own.1));
            let line = Bounds::from_corners(top, point(at + px(wide / 2.0), area.bottom()));
            window.paint_quad(fill(line, ink));
            paint::dot(point(at, y(own.1)), if number == chosen { 4.5 } else { 3.0 }, ink, window);
        }
    }

    /// The line that is nearest to a place, by its frequency.
    pub fn near(&self, axis: Axis, bounds: Bounds<Pixels>, at: Pixels) -> Option<usize> {
        let area = inner(bounds);
        let area =
            Bounds::new(area.origin + point(px(8.0), px(0.0)), area.size - size(px(8.0), px(0.0)));
        let far = |own: f64| f32::from(axis.x(area, own) - at).abs();
        let all = self.all.iter().enumerate();
        let all = all.filter(|own| (axis.low..=axis.high).contains(&own.1.0));
        // Of lines at one place, the largest is meant.
        all.min_by(|a, b| {
            let by = far(a.1.0).round().total_cmp(&far(b.1.0).round());
            by.then(b.1.1.total_cmp(&a.1.1))
        })
        .map(|own| own.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_axis_has_round_frequencies() {
        let own = Axis::new(&[1e6, 1e10], true);
        assert_eq!(own.ticks(5.0), [1e6, 1e7, 1e8, 1e9, 1e10]);
        assert_eq!(own.ticks(2.0).len(), 3);
        assert_eq!(own.ticks(20.0).len(), 13);
        assert!((own.part(1e8) - 0.5).abs() < 1e-12);
        let near = Axis::new(&[8e7, 9e7, 1.2e8], false);
        assert_eq!(near.ticks(2.0), [8e7, 1e8, 1.2e8]);
        // Nothing has a logarithm of zero, and one frequency is in the middle.
        assert!(!Axis::new(&[0.0, 1e9], true).decade);
        assert!((Axis::new(&[1e9], false).part(1e9) - 0.5).abs() < 1e-6);
        assert!(!Axis::new(&[], true).decade);
    }

    #[test]
    fn a_place_belongs_to_the_nearest_frequency() {
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(274.0), px(100.0)));
        let all = [0.0, 10.0, 20.0];
        let axis = Axis::new(&all, false);
        for (at, row) in [(0.0, 0), (48.0, 0), (140.0, 1), (247.0, 2), (999.0, 2)] {
            assert_eq!(axis.row(&all, bounds, px(at)), Some(row), "{at}");
        }
    }

    #[test]
    fn a_phase_jumps_without_a_line() {
        let (xs, values) = without_jumps(&[0.0, 1.0, 2.0], &[170.0, -170.0, -160.0]);
        assert_eq!(xs, [0.0, 1.0, 1.0, 2.0]);
        assert!(values[1].is_nan() && values[2] == -170.0);
    }
}
