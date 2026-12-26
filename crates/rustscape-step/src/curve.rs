//! Curves of edges and of swept surfaces.

use std::f64::consts::PI;

use crate::spline::Spline;
use crate::vector::{Axes, Range, Vector, add, dot, length, nearest, scale, sub};

/// The cosine of the largest turn from one point of an edge to the next, 23
/// degrees. A circle gets 16 points at least.
pub(crate) const TURN: f64 = 0.92;

#[derive(Debug, Clone)]
pub(crate) enum Curve {
    /// With a unit vector as its direction.
    Line {
        origin: Vector,
        along: Vector,
    },
    /// A circle if both radii are the same.
    Ellipse {
        axes: Axes,
        radii: [f64; 2],
    },
    /// The branch in the direction of x.
    Hyperbola {
        axes: Axes,
        radii: [f64; 2],
    },
    Parabola {
        axes: Axes,
        focus: f64,
    },
    Spline(Box<Spline>),
}

impl Curve {
    pub fn range(&self) -> Range {
        match self {
            Self::Ellipse { .. } => Range::TURN,
            Self::Spline(own) => own.range(),
            // Beyond this, the functions overflow.
            Self::Hyperbola { .. } => Range { from: -300.0, to: 300.0, closed: false },
            Self::Line { .. } | Self::Parabola { .. } => Range::ALL,
        }
    }

    /// The point and the derivative.
    pub fn eval(&self, t: f64) -> (Vector, Vector) {
        match self {
            Self::Line { origin, along } => (add(*origin, scale(*along, t)), *along),
            Self::Ellipse { axes, radii: [a, b] } => {
                let (sin, cos) = libm::sincos(t);
                (axes.point([a * cos, b * sin, 0.0]), axes.direction([-a * sin, b * cos, 0.0]))
            }
            Self::Hyperbola { axes, radii: [a, b] } => {
                let (sin, cos) = (libm::sinh(t), libm::cosh(t));
                (axes.point([a * cos, b * sin, 0.0]), axes.direction([a * sin, b * cos, 0.0]))
            }
            Self::Parabola { axes, focus } => (
                axes.point([focus * t * t, 2.0 * focus * t, 0.0]),
                axes.direction([2.0 * focus * t, 2.0 * focus, 0.0]),
            ),
            Self::Spline(own) => own.eval(t),
        }
    }

    /// Where polynomials meet, within a range.
    pub fn breaks(&self, from: f64, to: f64) -> Vec<f64> {
        let mut found = vec![from, to];
        if let Self::Spline(own) = self {
            let inner = own.breaks();
            let period = own.range().period().unwrap_or(0.0);
            for turn in [-1.0, 0.0, 1.0, 2.0] {
                if turn == 0.0 || period > 0.0 {
                    found.extend(inner.iter().map(|t| t + turn * period));
                }
            }
        }
        let (low, high) = (from.min(to), from.max(to));
        let width = high - low;
        found.retain(|t| {
            *t == from || *t == to || *t > low + 1e-9 * width && *t < high - 1e-9 * width
        });
        found.sort_by(f64::total_cmp);
        found.dedup();
        found
    }

    /// Where to begin a search over all of a spline.
    fn starts(&self) -> Vec<f64> {
        let Self::Spline(own) = self else { return vec![0.0] };
        let breaks = own.breaks();
        let inner = breaks
            .windows(2)
            .flat_map(|pair| (0..6).map(|k| pair[0] + (pair[1] - pair[0]) * f64::from(k) / 6.0));
        inner.chain(breaks.last().copied()).collect()
    }

    /// The parameter where it comes nearest to a point, perhaps near a guess.
    pub fn nearest(&self, point: Vector, guess: Option<f64>) -> f64 {
        match self {
            Self::Line { origin, along } => dot(sub(point, *origin), *along),
            Self::Ellipse { axes, radii: [a, b] } => {
                let [x, y, _] = axes.local(point);
                let first = libm::atan2(y * a, x * b);
                if a == b {
                    first
                } else {
                    nearest(point, self.range(), &[first], |t| self.eval(t))
                }
            }
            Self::Hyperbola { axes, radii: [_, b] } => {
                let first = libm::asinh(axes.local(point)[1] / b);
                nearest(point, self.range(), &[first], |t| self.eval(t))
            }
            Self::Parabola { axes, focus } => {
                let first = axes.local(point)[1] / (2.0 * focus);
                nearest(point, self.range(), &[first], |t| self.eval(t))
            }
            Self::Spline(own) => match guess {
                Some(guess) => {
                    nearest(point, own.range(), &[own.range().inside(guess)], |t| own.eval(t))
                }
                None => nearest(point, own.range(), &self.starts(), |t| own.eval(t)),
            },
        }
    }

    /// The same as a function for searches in another space.
    pub fn nearest_mapped(
        &self,
        target: Vector,
        guess: Option<f64>,
        limits: Range,
        map: impl Fn(Vector, Vector) -> (Vector, Vector),
    ) -> f64 {
        let eval = |t: f64| {
            let (point, slope) = self.eval(t);
            map(point, slope)
        };
        let starts = match (guess, self) {
            (Some(guess), _) => vec![limits.inside(guess)],
            (None, Self::Ellipse { .. }) => {
                (0..16).map(|k| limits.inside(PI / 8.0 * f64::from(k))).collect()
            }
            (None, Self::Spline(_)) => self.starts(),
            (None, _) => vec![limits.inside(0.0)],
        };
        nearest(target, limits, &starts, eval)
    }

    /// Parameters from one to the other, so close that straight lines between
    /// their points keep within a distance and turn little.
    pub fn divided(&self, from: f64, to: f64, deviation: f64) -> Vec<f64> {
        if matches!(self, Self::Line { .. }) || from == to {
            return vec![from, to];
        }
        let mut found = Vec::new();
        let mut breaks = self.breaks(from, to);
        if from > to {
            breaks.reverse();
        }
        for pair in breaks.windows(2) {
            let parts = match self {
                Self::Ellipse { .. } => ((pair[1] - pair[0]).abs() / (PI / 2.0)).ceil().max(1.0),
                _ => 1.0,
            };
            let step = (pair[1] - pair[0]) / parts;
            let mut at = 0.0;
            while at < parts {
                let a = pair[0] + step * at;
                let b = if at + 1.0 < parts { a + step } else { pair[1] };
                found.push(a);
                self.divide(a, b, deviation, 10, &mut found);
                at += 1.0;
            }
        }
        found.push(to);
        found
    }

    fn divide(&self, a: f64, b: f64, deviation: f64, depth: usize, found: &mut Vec<f64>) {
        let ((p, along), (q, onward)) = (self.eval(a), self.eval(b));
        let chord = sub(q, p);
        let size = length(chord);
        let far = |part: f64| {
            let from = sub(self.eval(a + (b - a) * part).0, p);
            let square = dot(chord, chord);
            let foot = if square > 0.0 { dot(from, chord) / square } else { 0.0 };
            length(sub(from, scale(chord, foot.clamp(0.0, 1.0))))
        };
        let turn = dot(along, onward) < TURN * length(along) * length(onward);
        // Very short pieces may turn as they like.
        let bent = turn && size > 0.02 * deviation;
        if depth > 0 && (bent || [0.25, 0.5, 0.75].into_iter().any(|part| far(part) > deviation)) {
            let middle = f64::midpoint(a, b);
            self.divide(a, middle, deviation, depth - 1, found);
            found.push(middle);
            self.divide(middle, b, deviation, depth - 1, found);
        }
    }
}
