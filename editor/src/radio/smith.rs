//! The Smith chart: reflections in a circle, with lines for the impedances.
//!
//! An impedance `z`, as a multiple of the reference, reflects `(z - 1) / (z + 1)` of a
//! wave. Lines of equal resistance and of equal reactance become circles.

use gpui::{App, Bounds, ContentMask, Hsla, Pixels, Point, Window, point, px};

use crate::paint::{self, Place, label};

/// The resistances and the reactances that have a line.
const RESISTANCES: [f64; 6] = [0.0, 0.2, 0.5, 1.0, 2.0, 5.0];
const REACTANCES: [f64; 5] = [0.2, 0.5, 1.0, 2.0, 5.0];
/// How many pieces a whole circle has.
const PIECES: i32 = 96;
/// Reflections above this size are outside of the picture.
const LARGEST: f64 = 4.0;

/// What an impedance reflects, which is given as a multiple of the reference.
pub fn reflection((r, x): (f64, f64)) -> (f64, f64) {
    let below = (r + 1.0).powi(2) + x * x;
    ((r * r - 1.0 + x * x) / below, 2.0 * x / below)
}

/// The impedance that reflects this, at a port with the reference `r0 + j x0`. It is
/// that of power waves, `(conj(z0) + g z0) / (1 - g)`. An open end has none.
pub fn impedance((re, im): (f64, f64), (r0, x0): (f64, f64)) -> Option<(f64, f64)> {
    let below = (1.0 - re).powi(2) + im * im;
    if below < 1e-24 || !below.is_finite() {
        return None;
    }
    // As a multiple of r0, without the part of x0.
    let (r, x) = ((1.0 - re * re - im * im) / below, 2.0 * im / below);
    Some((r * r0, x * r0 - x0))
}

/// The ratio of the highest and the lowest voltage on a line with this reflection.
/// There is none if all of a wave comes back, or more.
pub fn standing((re, im): (f64, f64)) -> Option<f64> {
    let size = re.hypot(im);
    (size < 1.0).then_some((1.0 + size) / (1.0 - size))
}

/// Points of a circle from one angle to another.
fn arc((x, y): (f64, f64), radius: f64, from: f64, to: f64) -> Vec<(f64, f64)> {
    let count = f64::from(PIECES);
    let at = |own: i32| {
        let angle = from + (to - from) * f64::from(own) / count;
        (x + radius * angle.cos(), y + radius * angle.sin())
    };
    (0..=PIECES).map(at).collect()
}

/// The reflections of all impedances with this resistance.
fn resistance(r: f64) -> Vec<(f64, f64)> {
    let turn = std::f64::consts::TAU;
    arc((r / (r + 1.0), 0.0), 1.0 / (r + 1.0), 0.0, turn)
}

/// The reflections of all impedances with this reactance, from the outer circle to
/// the open end.
fn reactance(x: f64) -> Vec<(f64, f64)> {
    let begin = reflection((0.0, x));
    let from = (begin.1 - 1.0 / x).atan2(begin.0 - 1.0);
    // The open end is below the middle of the circle, or above it.
    let to = -std::f64::consts::FRAC_PI_2 * x.signum();
    // The way inside of the outer circle.
    let turn = std::f64::consts::TAU;
    let to = if x > 0.0 && from > 0.0 { to + turn } else { to };
    let to = if x < 0.0 && from < 0.0 { to - turn } else { to };
    arc((1.0, 1.0 / x), 1.0 / x.abs(), from, to)
}

/// A curve of reflections.
pub struct Trace {
    pub points: Vec<(f64, f64)>,
    pub ink: Hsla,
}

/// The colours of the lines, the numbers and the edge.
#[derive(Clone, Copy)]
pub struct Inks {
    pub grid: Hsla,
    pub soft: Hsla,
    pub line: Hsla,
    pub ground: Hsla,
}

/// Where reflections are in a picture.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scale {
    middle: Point<Pixels>,
    /// The size of the outer circle.
    radius: f32,
}

impl Scale {
    /// The largest one in which all points are.
    pub fn new<'p>(
        bounds: Bounds<Pixels>,
        points: impl IntoIterator<Item = &'p (f64, f64)>,
    ) -> Self {
        let sizes = points.into_iter().map(|own| own.0.hypot(own.1)).filter(|own| own.is_finite());
        let far = sizes.fold(1.0, f64::max);
        let far = if far > 1.001 { (far * 1.05).min(LARGEST) } else { 1.0 };
        let half = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0 - 14.0;
        #[expect(clippy::cast_possible_truncation, reason = "pixels")]
        Self { middle: bounds.center(), radius: half.max(1.0) / far as f32 }
    }

    /// The place of a reflection.
    #[expect(clippy::cast_possible_truncation, reason = "pixels")]
    pub fn place(&self, (re, im): (f64, f64)) -> Point<Pixels> {
        self.middle + point(px(re as f32 * self.radius), px(-im as f32 * self.radius))
    }

    /// The row whose point is nearest to a place, with its distance.
    pub fn near(&self, points: &[(f64, f64)], at: Point<Pixels>) -> Option<(f32, usize)> {
        let far = |own: &(f64, f64)| {
            let by = self.place(*own) - at;
            f32::from(by.x).hypot(f32::from(by.y))
        };
        let all = points.iter().enumerate().map(|(row, own)| (far(own), row));
        all.filter(|own| own.0.is_finite()).min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

/// Draws the chart with curves and a marker on each.
pub fn paint(
    bounds: Bounds<Pixels>,
    traces: &[Trace],
    row: usize,
    inks: Inks,
    window: &mut Window,
    cx: &mut App,
) {
    let scale = Scale::new(bounds, traces.iter().flat_map(|own| &own.points));
    let draw = |points: &[(f64, f64)], wide, ink, window: &mut Window| {
        let places: Vec<_> = points.iter().map(|own| scale.place(*own)).collect();
        paint::line(&places, wide, ink, window);
    };
    for r in RESISTANCES {
        let (wide, ink) = if r == 0.0 { (1.25, inks.soft) } else { (1.0, inks.grid) };
        draw(&resistance(r), wide, ink, window);
    }
    for x in REACTANCES.iter().flat_map(|own| [*own, -own]) {
        draw(&reactance(x), 1.0, inks.grid, window);
    }
    draw(&[(-1.0, 0.0), (1.0, 0.0)], 1.0, inks.grid, window);
    for r in RESISTANCES.into_iter().filter(|own| *own > 0.0) {
        let at = scale.place(reflection((r, 0.0))) + point(px(3.0), px(7.0));
        label(&r.to_string(), at, Place::Left, 9.0, inks.soft, window, cx);
    }
    for x in REACTANCES.iter().flat_map(|own| [*own, -own]) {
        // Beside the outer circle.
        let (re, im) = reflection((0.0, x));
        let edge = scale.place((re, im));
        #[expect(clippy::cast_possible_truncation, reason = "pixels")]
        let at = edge + point(px(re as f32 * 9.0), px(-im as f32 * 8.0));
        let place = if re < -0.3 {
            Place::Right
        } else if re > 0.3 {
            Place::Left
        } else {
            Place::Middle
        };
        let sign = if x < 0.0 { "-" } else { "" };
        label(&format!("{sign}{}j", x.abs()), at, place, 9.0, inks.soft, window, cx);
    }
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        for own in traces {
            for piece in own.points.split(|own| !(own.0 + own.1).is_finite()) {
                draw(piece, 1.75, own.ink, window);
                if let [one] = piece {
                    paint::dot(scale.place(*one), 2.0, own.ink, window);
                }
            }
        }
        for own in traces {
            let Some(at) = own.points.get(row).filter(|own| (own.0 + own.1).is_finite()) else {
                continue;
            };
            let at = scale.place(*at);
            paint::dot(at, 6.5, inks.line, window);
            paint::dot(at, 5.0, inks.ground, window);
            paint::dot(at, 3.5, own.ink, window);
        }
    });
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    fn near(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).hypot(a.1 - b.1) < 1e-9 * (1.0 + a.0.hypot(a.1))
    }

    /// The impedance of a point in the picture, by dividing complex numbers.
    fn back((re, im): (f64, f64)) -> (f64, f64) {
        let below = (1.0 - re).powi(2) + im * im;
        (((1.0 + re) * (1.0 - re) - im * im) / below, (im * (1.0 - re) + (1.0 + re) * im) / below)
    }

    #[test]
    fn every_line_has_the_impedances_that_it_stands_for() {
        // All of them end in the open end, where an impedance has no bound.
        let inner = |own: &&(f64, f64)| (1.0 - own.0).hypot(own.1) > 1e-3;
        for r in RESISTANCES {
            let all = resistance(r);
            assert!(all.iter().filter(inner).count() > 90);
            for own in all.iter().filter(inner) {
                assert!((back(*own).0 - r).abs() < 1e-6, "{r}: {own:?}");
            }
        }
        for x in REACTANCES.iter().flat_map(|own| [*own, -own]) {
            let all = reactance(x);
            assert!(near(all[0], reflection((0.0, x))), "{x}");
            assert!(near(all[all.len() - 1], (1.0, 0.0)), "{x}");
            for own in all.iter().filter(inner) {
                assert!((back(*own).1 - x).abs() < 1e-6, "{x}: {own:?}");
                // Nothing of it is outside of the outer circle.
                assert!(own.0.hypot(own.1) < 1.0 + 1e-9, "{x}: {own:?}");
            }
        }
    }

    #[test]
    fn known_points_are_where_they_belong() {
        assert!(near(reflection((1.0, 0.0)), (0.0, 0.0)));
        assert!(near(reflection((0.0, 0.0)), (-1.0, 0.0)));
        assert!(near(reflection((0.0, 1.0)), (0.0, 1.0)));
        assert!(near(reflection((3.0, 0.0)), (0.5, 0.0)));
        let bounds = Bounds::new(point(px(100.0), px(50.0)), size(px(228.0), px(228.0)));
        let scale = Scale::new(bounds, &[(0.5, 0.5)]);
        assert_eq!(scale.place((0.0, 0.0)), point(px(214.0), px(164.0)));
        // An inductive reactance is above.
        assert_eq!(scale.place((0.0, 1.0)), point(px(214.0), px(64.0)));
        assert_eq!(scale.place((-1.0, 0.0)), point(px(114.0), px(164.0)));
        let points = [(0.0, 0.0), (0.5, 0.0), (f64::NAN, 0.0)];
        assert_eq!(scale.near(&points, point(px(260.0), px(164.0))).unwrap().1, 1);
        // What gives back more than it gets needs more room.
        let wide = Scale::new(bounds, &[(1.9, 0.0)]);
        assert!(wide.radius < 51.0 && wide.radius > 49.0);
    }

    #[test]
    fn an_impedance_belongs_to_the_reference_of_its_port() {
        let of = |z: (f64, f64), r0: f64| reflection((z.0 / r0, z.1 / r0));
        let own = impedance(of((75.0, -20.0), 50.0), (50.0, 0.0)).unwrap();
        assert!(near(own, (75.0, -20.0)), "{own:?}");
        // With a complex reference, its conjugate reflects nothing.
        assert!(near(impedance((0.0, 0.0), (50.0, 10.0)).unwrap(), (50.0, -10.0)));
        // (z - conj(z0)) / (z + z0) for z = 100 and z0 = 50 + 10j is (50+10j)/(150+10j).
        let below = 150.0 * 150.0 + 100.0;
        let gamma = ((50.0 * 150.0 + 100.0) / below, (1500.0 - 500.0) / below);
        assert!(near(impedance(gamma, (50.0, 10.0)).unwrap(), (100.0, 0.0)));
        assert_eq!(impedance((1.0, 0.0), (50.0, 0.0)), None);
        assert_eq!(standing((0.0, -0.5)), Some(3.0));
        assert_eq!(standing((1.0, 0.0)), None);
    }
}
