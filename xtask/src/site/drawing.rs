//! Pictures made from results. Lines are drawn in a square that is stretched to
//! the size of the picture, and texts lie above it, so that both can be read at
//! any width. The colours come from the style sheet.

// Pictures need neither exact numbers nor large counts.
#![allow(clippy::cast_precision_loss)]

use std::fmt::Write as _;

use super::escaped;

/// The side of the square. Smaller differences than one are not drawn.
const SIDE: f64 = 1000.0;

/// The range of an axis, which can have equal steps for equal ratios.
#[derive(Debug, Clone, Copy)]
pub struct Axis {
    pub low: f64,
    pub high: f64,
    pub ratios: bool,
}

impl Axis {
    /// A range with some space around the values and with round numbers at both
    /// ends.
    pub fn around(values: impl IntoIterator<Item = f64>) -> Self {
        let mut own = Self { low: f64::INFINITY, high: f64::NEG_INFINITY, ratios: false };
        for value in values {
            own.low = own.low.min(value);
            own.high = own.high.max(value);
        }
        // Nothing, or always the same.
        if own.low > own.high {
            (own.low, own.high) = (0.0, 1.0);
        }
        if own.high - own.low <= 1e-9 * own.high.abs().max(own.low.abs()) {
            let more = (0.1 * own.high.abs()).max(1e-9);
            (own.low, own.high) = (own.low - more, own.high + more);
        }
        let step = step(own.high - own.low, 4.0);
        // What is only a little beyond a mark deserves no step of its own.
        own.low = ((own.low / step) + 0.03).floor() * step;
        own.high = ((own.high / step) - 0.03).ceil() * step;
        own
    }

    /// The part of the axis before a value.
    pub fn part(&self, value: f64) -> f64 {
        let own = |value: f64| if self.ratios { value.max(1e-300).ln() } else { value };
        (own(value) - own(self.low)) / (own(self.high) - own(self.low))
    }

    /// Round numbers along the axis.
    pub fn marks(&self, count: f64) -> Vec<f64> {
        if self.ratios {
            let decades = (-12..13).flat_map(|k| [1.0, 2.0, 5.0].map(|own| own * 10f64.powi(k)));
            return decades.filter(|own| (self.low..=self.high).contains(own)).collect();
        }
        let step = step(self.high - self.low, count);
        let mut marks = Vec::new();
        let mut value = (self.low / step - 1e-6).ceil() * step;
        while value <= self.high + 1e-6 * step && marks.len() < 100 {
            // Not -0 or 1e-17.
            marks.push(if value.abs() < 1e-6 * step { 0.0 } else { value });
            value += step;
        }
        marks
    }
}

/// The step of 1, 2 or 5 that divides a range into about so many parts.
fn step(range: f64, count: f64) -> f64 {
    let raw = range / count;
    let unit = 10f64.powf(raw.log10().floor());
    let own = [1.0, 2.0, 5.0].into_iter().find(|own| own * unit >= raw * 0.999);
    own.unwrap_or(10.0) * unit
}

/// A number with so many digits as it needs, at most `digits` behind the point.
pub fn number(value: f64, digits: usize) -> String {
    let text = format!("{value:.digits$}");
    let text =
        if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.') } else { &text };
    // A true sign for negative numbers.
    let text = if text == "-0" { "0" } else { text };
    text.replacen('-', "\u{2212}", 1)
}

/// A curve with the number of its colour.
pub struct Curve {
    pub points: Vec<(f64, f64)>,
    pub colour: usize,
    /// Whether the area down to zero has a colour too.
    pub area: bool,
}

/// A text at a point of a diagram.
pub struct Label {
    pub at: (f64, f64),
    pub text: String,
    /// Where the text stands: `up`, `down`, `left` or `right` of the point.
    pub side: String,
}

/// One diagram.
pub struct Plot {
    pub x: Axis,
    pub y: Axis,
    pub curves: Vec<Curve>,
    pub labels: Vec<Label>,
    /// What stands at the end of each axis.
    pub units: (String, String),
    /// Whether the numbers below the diagram are shown.
    pub below: bool,
}

/// Points in the square, without those that are too close to be seen.
fn thinned(points: impl IntoIterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    let mut kept: Vec<(f64, f64)> = Vec::new();
    let mut left = None;
    for own in points {
        let far =
            |last: &(f64, f64)| (own.0 - last.0).abs() >= 1.0 || (own.1 - last.1).abs() >= 1.0;
        if kept.last().is_none_or(far) {
            // A corner stays where it is.
            kept.extend(
                left.take().filter(|_| kept.last().is_some_and(|last| own.0 - last.0 > 4.0)),
            );
            kept.push(own);
        } else {
            left = Some(own);
        }
    }
    kept.extend(left);
    kept
}

fn path(points: &[(f64, f64)]) -> String {
    let mut path = String::new();
    for (k, (x, y)) in points.iter().enumerate() {
        let _ = write!(path, "{}{x:.1} {y:.1}", if k == 0 { 'M' } else { 'L' });
    }
    path
}

impl Plot {
    pub fn html(&self) -> String {
        let place = |(x, y): (f64, f64)| (SIDE * self.x.part(x), SIDE * (1.0 - self.y.part(y)));
        let within = |own: &f64| (-1e-9..=1.0 + 1e-9).contains(own);
        let mut lines = String::new();
        let mut texts = String::new();
        for mark in self.y.marks(4.0) {
            let part = self.y.part(mark);
            let y = SIDE * (1.0 - part);
            let _ = write!(lines, "<path class=\"grid\" d=\"M0 {y:.1}H1000\"/>");
            let (top, text) = (100.0 * (1.0 - part), number(mark, 6));
            let _ = write!(texts, "<span class=\"y\" style=\"top:{top:.1}%\">{text}</span>");
        }
        // The unit stands at the end of the axis.
        let free = |mark: &f64| self.below && self.x.part(*mark) < 0.9;
        for mark in self.x.marks(5.0).into_iter().filter(free) {
            let (left, text) = (100.0 * self.x.part(mark), number(mark, 6));
            let _ = write!(texts, "<span class=\"x\" style=\"left:{left:.1}%\">{text}</span>");
        }
        for own in &self.curves {
            let inside = own.points.iter().filter(|(x, _)| within(&self.x.part(*x)));
            let points = thinned(inside.map(|own| place(*own)));
            let line = path(&points);
            let colour = own.colour;
            if let Some(((first, _), (last, _))) =
                points.first().zip(points.last()).filter(|_| own.area)
            {
                let zero = place((self.x.low, 0.0_f64.clamp(self.y.low, self.y.high))).1;
                let _ = write!(
                    lines,
                    "<path class=\"area c{colour}\" d=\"{line}L{last:.1} {zero:.1}L{first:.1} {zero:.1}Z\"/>"
                );
            }
            let _ = write!(lines, "<path class=\"curve c{colour}\" d=\"{line}\"/>");
        }
        for own in &self.labels {
            let (x, y) = place(own.at);
            let _ = write!(
                texts,
                "<span class=\"point {}\" style=\"left:{:.1}%;top:{:.1}%\">{}</span>",
                escaped(&own.side),
                x / 10.0,
                y / 10.0,
                escaped(&own.text)
            );
        }
        let (x, y) = (escaped(&self.units.0), escaped(&self.units.1));
        let end =
            if self.below { format!("<span class=\"x unit\">{x}</span>") } else { String::new() };
        format!(
            "<div class=\"plot{}\"><span class=\"unit\">{y}</span><div>\
             <svg viewBox=\"0 0 1000 1000\" preserveAspectRatio=\"none\" aria-hidden=\"true\">{lines}</svg>\
             {texts}{end}</div></div>",
            if self.below { " below" } else { "" }
        )
    }
}

/// The names of curves with their colours.
pub fn legend(names: &[(usize, String)]) -> String {
    let line = |(colour, name): &(usize, String)| {
        format!("<li><i class=\"c{colour}\"></i>{}</li>", escaped(name))
    };
    format!("<ul class=\"legend\">{}</ul>", names.iter().map(line).collect::<String>())
}

/// The corners of the smallest shape without dents around some points.
pub fn hull(mut points: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let turn = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let half = |points: &mut dyn Iterator<Item = (f64, f64)>| {
        let mut side: Vec<(f64, f64)> = Vec::new();
        for own in points {
            while let [.., a, b] = side[..] {
                if turn(a, b, own) > 0.0 {
                    break;
                }
                side.pop();
            }
            side.push(own);
        }
        side.pop();
        side
    };
    let mut around = half(&mut points.iter().copied());
    around.extend(half(&mut points.iter().rev().copied()));
    around
}

/// The outline of a body.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub points: Vec<(f64, f64)>,
    /// A number that is the same at all moments.
    pub colour: usize,
}

/// Outlines at several moments, the last one strongest, with a way that a point
/// has gone. All are in the same units, with y upwards.
pub fn motion(moments: &[Vec<Outline>], way: &[(f64, f64)], ratio: f64) -> String {
    let all = moments.iter().flatten().flat_map(|own| &own.points).chain(way);
    let (mut low, mut high) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for (x, y) in all {
        low = (low.0.min(*x), low.1.min(*y));
        high = (high.0.max(*x), high.1.max(*y));
    }
    let size = ((high.0 - low.0).max((high.1 - low.1) * ratio) * 1.08).max(1e-9);
    let (width, height) = (SIDE, SIDE / ratio);
    let middle = (f64::midpoint(low.0, high.0), f64::midpoint(low.1, high.1));
    let place = |(x, y): &(f64, f64)| {
        ((x - middle.0) / size * SIDE + width / 2.0, height / 2.0 - (y - middle.1) / size * SIDE)
    };
    let mut lines = String::new();
    let count = moments.len().max(2) - 1;
    if !way.is_empty() {
        let own: Vec<_> = way.iter().map(place).collect();
        let _ = write!(lines, "<path class=\"way\" d=\"{}\"/>", path(&thinned(own)));
    }
    for (k, bodies) in moments.iter().enumerate() {
        let strength = 0.2 + 0.8 * (k as f64 / count as f64).powi(3);
        let _ = write!(lines, "<g opacity=\"{strength:.2}\">");
        for body in bodies.iter().filter(|own| own.points.len() > 1) {
            let own: Vec<_> = body.points.iter().map(place).collect();
            let _ = write!(
                lines,
                "<path class=\"body c{}\" d=\"{}Z\"/>",
                1 + body.colour % 6,
                path(&own)
            );
        }
        lines.push_str("</g>");
    }
    format!(
        "<svg class=\"motion\" viewBox=\"0 0 {width:.0} {height:.0}\" aria-hidden=\"true\">{lines}</svg>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_end_with_round_numbers() {
        let axis = Axis::around([0.3, 9.2]);
        assert_eq!((axis.low, axis.high), (0.0, 10.0));
        assert_eq!(axis.marks(4.0), [0.0, 5.0, 10.0]);
        assert_eq!(axis.part(2.5), 0.25);
        let same = Axis::around([5.0, 5.0]);
        assert!(same.low < 5.0 && same.high > 5.0);
        assert!(Axis::around([]).marks(4.0).len() > 1);
        let ratios = Axis { low: 1.0, high: 100.0, ratios: true };
        assert_eq!(ratios.marks(4.0), [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0]);
        assert!((ratios.part(10.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn numbers_are_short() {
        assert_eq!(number(1.5, 6), "1.5");
        assert_eq!(number(-20.0, 0), "\u{2212}20");
        assert_eq!(number(-0.0001, 2), "0");
        assert_eq!(number(100.0, 2), "100");
    }

    #[test]
    fn curves_keep_their_corners_and_lose_what_nobody_sees() {
        let many = (0..100_000).map(|k| (f64::from(k) / 100.0, 5.0));
        assert!(thinned(many).len() < 1100);
        let square = [(0.0, 0.0), (99.9, 0.0), (100.0, 0.0), (100.0, 50.0), (200.0, 50.0)];
        assert_eq!(thinned(square).last(), Some(&(200.0, 50.0)));
        // Without the point before the jump, the line would be slanted.
        assert!(thinned(square).iter().any(|own| *own == (99.9, 0.0) || *own == (100.0, 0.0)));
    }

    #[test]
    fn a_hull_has_no_inner_points() {
        let points = vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.5, 0.5), (0.5, 0.0)];
        assert_eq!(hull(points), [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]);
        assert_eq!(hull(vec![(1.0, 1.0), (1.0, 1.0)]), [(1.0, 1.0)]);
    }
}
