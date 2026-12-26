//! Smooth curves in space.

use crate::math::{Scalar, Vector, constant, length, sub};

/// The most points of one curve.
const MOST_POINTS: usize = 1000;

/// A smooth curve through points, which something can follow.
///
/// Between the points it is a cubic spline: place, direction and curvature
/// change without a jump. The parameter that runs along it grows from each
/// point to the next by their distance, so that it is close to the length of
/// the way. An open curve has no curvature at its ends and goes on straight
/// beyond them; a closed one returns to its first point.
///
/// ```
/// use rustscape_multibody::Curve;
///
/// let hill = Curve::through(&[[0.0, 0.0, 0.0], [1.0, 0.0, 0.4], [2.0, 0.0, 0.0]]);
/// assert!((hill.place(1.0_f64.hypot(0.4))[2] - 0.4).abs() < 1e-12);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    /// The parameter at each point; for a closed curve also at its end.
    knots: Vec<f64>,
    /// Coefficients of 1, x, x^2 and x^3 after each point but the last.
    pieces: Vec<[Vector; 4]>,
    closed: bool,
    problem: Option<&'static str>,
}

impl Curve {
    /// An open curve through at least two points.
    #[must_use]
    pub fn through(points: &[Vector]) -> Self {
        Self::new(points, false)
    }

    /// A closed curve through at least three points. The first one is not
    /// repeated at the end.
    #[must_use]
    pub fn around(points: &[Vector]) -> Self {
        Self::new(points, true)
    }

    fn new(points: &[Vector], closed: bool) -> Self {
        let bad = |problem| Self {
            knots: vec![0.0, 1.0],
            pieces: vec![[[0.0; 3]; 4]],
            closed,
            problem: Some(problem),
        };
        if points.len() < if closed { 3 } else { 2 } {
            return bad(if closed { "needs at least three points" } else { "needs two points" });
        }
        if points.len() > MOST_POINTS {
            return bad("has more than 1000 points");
        }
        if !points.iter().flatten().all(|x| x.is_finite()) {
            return bad("has a point that is not finite");
        }
        let mut points = points.to_vec();
        if closed {
            points.push(points[0]);
        }
        let steps: Vec<f64> = points.windows(2).map(|p| length(&sub(&p[1], &p[0]))).collect();
        if !steps.iter().all(|h| *h > 0.0 && h.is_finite()) {
            return bad("has the same point twice in a row");
        }
        let mut knots = vec![0.0];
        for step in &steps {
            knots.push(knots[knots.len() - 1] + step);
        }
        let bends = bends(&points, &steps, closed);
        let piece = |k: usize| {
            let step = steps[k];
            let of = |i: usize| {
                let (at, rise) = (points[k][i], points[k + 1][i] - points[k][i]);
                let (first, last) = (bends[k][i], bends[k + 1][i]);
                let slope = rise / step - step * (2.0 * first + last) / 6.0;
                [at, slope, first / 2.0, (last - first) / (6.0 * step)]
            };
            let all = [of(0), of(1), of(2)];
            std::array::from_fn(|order| std::array::from_fn(|i| all[i][order]))
        };
        let pieces: Vec<[Vector; 4]> = (0..steps.len()).map(piece).collect();
        if pieces.iter().zip(&steps).any(|(own, step)| turns_back(own, *step)) {
            return bad("turns back on itself, so that nothing could pass the turning point");
        }
        Self { knots, pieces, closed, problem: None }
    }

    /// What prevents its use.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        self.problem
    }

    /// The parameter at its end, which is the sum of the distances between
    /// neighbouring points in m.
    #[must_use]
    pub fn length(&self) -> f64 {
        self.knots[self.knots.len() - 1]
    }

    /// The largest distance of a point from the origin.
    pub(crate) fn extent(&self) -> f64 {
        self.pieces.iter().fold(0.0, |most, piece| most.max(length(&piece[0])))
    }

    /// The place at a value of the parameter.
    #[must_use]
    pub fn place(&self, parameter: f64) -> Vector {
        self.at(&parameter, 0)
    }

    /// The place, or its first or second derivative by the parameter.
    pub(crate) fn at<T: Scalar>(&self, parameter: &T, order: usize) -> Vector<T> {
        let mut x = parameter.clone();
        if self.closed {
            let turns = (x.clone() / T::from(self.length())).floor();
            x = x - T::from(self.length()) * turns;
        }
        self.search(&x, order, 0, self.pieces.len())
    }

    /// Finds the piece by halves, so that expressions stay shallow.
    fn search<T: Scalar>(&self, x: &T, order: usize, first: usize, end: usize) -> Vector<T> {
        if end - first == 1 {
            return self.piece(x, order, first);
        }
        let middle = usize::midpoint(first, end);
        let later = x.clone() - T::from(self.knots[middle]);
        if let Some(known) = later.known() {
            let (first, end) = if known > 0.0 { (middle, end) } else { (first, middle) };
            return self.search(x, order, first, end);
        }
        let [before, after] =
            [(first, middle), (middle, end)].map(|(a, b)| self.search(x, order, a, b));
        let mut before = before.into_iter();
        after.map(|after| {
            let before = before.next().unwrap_or_else(|| T::from(0.0));
            later.clone().if_positive_quietly(after, before)
        })
    }

    fn piece<T: Scalar>(&self, x: &T, order: usize, index: usize) -> Vector<T> {
        let x = x.clone() - T::from(self.knots[index]);
        let own = &self.pieces[index];
        let bent = |x: &T| -> Vector<T> {
            std::array::from_fn(|i| {
                let part = |power: usize| T::from(own[power][i]);
                let x = || x.clone();
                match order {
                    0 => ((part(3) * x() + part(2)) * x() + part(1)) * x() + part(0),
                    1 => (T::from(3.0) * part(3) * x() + T::from(2.0) * part(2)) * x() + part(1),
                    _ => T::from(6.0) * part(3) * x() + T::from(2.0) * part(2),
                }
            })
        };
        let straight = |x: &T, at: &Vector, slope: &Vector| -> Vector<T> {
            std::array::from_fn(|i| match order {
                0 => T::from(slope[i]) * x.clone() + T::from(at[i]),
                1 => T::from(slope[i]),
                _ => T::from(0.0),
            })
        };
        let choose = |test: T, yes: Vector<T>, no: Vector<T>| {
            let mut no = no.into_iter();
            yes.map(|yes| {
                test.clone().if_positive_quietly(yes, no.next().unwrap_or_else(|| T::from(0.0)))
            })
        };
        let mut found = bent(&x);
        if self.closed {
            return found;
        }
        if index == 0 {
            found = choose(x.clone(), found, straight(&x, &own[0], &own[1]));
        }
        if index + 1 == self.pieces.len() {
            let h = self.knots[index + 1] - self.knots[index];
            let slope =
                std::array::from_fn(|i| own[1][i] + h * (2.0 * own[2][i] + h * 3.0 * own[3][i]));
            let end: Vector = std::array::from_fn(|i| {
                own[0][i] + h * (own[1][i] + h * (own[2][i] + h * own[3][i]))
            });
            let beyond = x - T::from(h);
            found = choose(beyond.clone(), straight(&beyond, &end, &slope), found);
        }
        found
    }
}

/// Whether a piece has a place without a direction, which only a curve has that
/// comes back on the same line. The first derivative is about one elsewhere.
fn turns_back(piece: &[Vector; 4], step: f64) -> bool {
    let slope = |x: f64| -> Vector {
        std::array::from_fn(|i| piece[1][i] + x * (2.0 * piece[2][i] + x * 3.0 * piece[3][i]))
    };
    (0..3).any(|i| {
        // Where one coordinate has no slope: the zeros of a parabola.
        let (a, b, c) = (3.0 * piece[3][i], piece[2][i], piece[1][i]);
        let root = (b * b - a * c).max(0.0).sqrt();
        let far = -b - root.copysign(b);
        let places = [0.0, step, far / a, c / far];
        places.iter().filter(|x| (0.0..=step).contains(*x)).any(|x| length(&slope(*x)) < 1e-9)
    })
}

/// The second derivatives at the points, for which the first ones have no jump.
fn bends(points: &[Vector], steps: &[f64], closed: bool) -> Vec<Vector> {
    let count = steps.len();
    let slope = |k: usize| sub(&points[k + 1], &points[k]).map(|x| x / steps[k]);
    let right = |before: usize, after: usize| sub(&slope(after), &slope(before)).map(|x| 6.0 * x);
    if !closed {
        let inner: Vec<(f64, f64, f64)> =
            (1..count).map(|k| (steps[k - 1], 2.0 * (steps[k - 1] + steps[k]), steps[k])).collect();
        let rights: Vec<Vector> = (1..count).map(|k| right(k - 1, k)).collect();
        let mut found = vec![constant([0.0; 3])];
        found.extend(tridiagonal(&inner, rights));
        found.push([0.0; 3]);
        return found;
    }
    // The first and the last unknown are neighbours as well. A row more solves
    // that (Sherman and Morrison).
    let before = |k: usize| (k + count - 1) % count;
    let mut rows: Vec<(f64, f64, f64)> = (0..count)
        .map(|k| (steps[before(k)], 2.0 * (steps[before(k)] + steps[k]), steps[k]))
        .collect();
    let rights: Vec<Vector> = (0..count).map(|k| right(before(k), k)).collect();
    let corner = steps[count - 1];
    let gamma = -rows[0].1;
    rows[0].1 -= gamma;
    rows[count - 1].1 -= corner * corner / gamma;
    let mut extra = vec![[0.0; 3]; count];
    extra[0] = [gamma; 3];
    extra[count - 1] = [corner; 3];
    let x = tridiagonal(&rows, rights);
    let z = tridiagonal(&rows, extra);
    let part = |v: &[Vector], i: usize| v[0][i] + v[count - 1][i] * corner / gamma;
    let factor: Vector = std::array::from_fn(|i| part(&x, i) / (1.0 + part(&z, i)));
    let mut found: Vec<Vector> =
        x.iter().zip(&z).map(|(x, z)| std::array::from_fn(|i| x[i] - factor[i] * z[i])).collect();
    found.push(found[0]);
    found
}

/// Solves equations in which each unknown meets only its neighbours.
fn tridiagonal(rows: &[(f64, f64, f64)], mut right: Vec<Vector>) -> Vec<Vector> {
    let mut diagonal: Vec<f64> = rows.iter().map(|row| row.1).collect();
    for k in 1..rows.len() {
        let factor = rows[k].0 / diagonal[k - 1];
        diagonal[k] -= factor * rows[k - 1].2;
        let above = right[k - 1];
        right[k] = std::array::from_fn(|i| right[k][i] - factor * above[i]);
    }
    for k in (0..rows.len()).rev() {
        let below = right.get(k + 1).copied().unwrap_or([0.0; 3]);
        right[k] = std::array::from_fn(|i| (right[k][i] - rows[k].2 * below[i]) / diagonal[k]);
    }
    right
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn circle(count: u32) -> Vec<Vector> {
        let angle = |k: u32| TAU * f64::from(k) / f64::from(count);
        (0..count).map(|k| [angle(k).cos(), angle(k).sin(), 0.0]).collect()
    }

    #[test]
    fn passes_through_its_points_without_a_jump() {
        let points = [[0.0, 0.0, 0.0], [1.0, 0.5, 0.0], [1.5, 2.0, 1.0], [3.0, 2.0, 0.0]];
        for curve in [Curve::through(&points), Curve::around(&points)] {
            let mut along = 0.0;
            for (k, point) in points.iter().enumerate() {
                assert!(length(&sub(&curve.place(along), point)) < 1e-12);
                for order in 0..3 {
                    let [a, b] = [-1e-9, 1e-9].map(|by| curve.at(&(along + by), order));
                    assert!(length(&sub(&a, &b)) < 1e-7, "{order} at {k}");
                }
                along += points.get(k + 1).map_or(0.0, |next| length(&sub(next, point)));
            }
        }
        // An open curve goes on straight.
        let curve = Curve::through(&points);
        let end = curve.length();
        let [a, b, c] = [0.0, 1.0, 2.0].map(|by| curve.place(end + by));
        assert!(length(&sub(&sub(&c, &b), &sub(&b, &a))) < 1e-12);
    }

    #[test]
    fn comes_close_to_a_circle_with_more_points() {
        let error = |count| {
            let curve = Curve::around(&circle(count));
            let steps = (0..997).map(|k| curve.length() * f64::from(k) / 997.0);
            steps.fold(0.0_f64, |most, s| most.max((length(&curve.place(s)) - 1.0).abs()))
        };
        let (coarse, fine) = (error(16), error(32));
        // The error of cubic splines falls with the fourth power of the step.
        assert!(coarse < 1e-3 && fine < coarse / 12.0, "{coarse} {fine}");
        // Several times around, and backwards.
        let curve = Curve::around(&circle(16));
        let (a, b) = (curve.place(0.3), curve.place(0.3 - 2.0 * curve.length()));
        assert!(length(&sub(&a, &b)) < 1e-12);
    }

    #[test]
    fn says_what_is_wrong_with_points() {
        let problem = |curve: Curve| curve.problem().unwrap_or("nothing");
        assert_eq!(problem(Curve::through(&[[0.0; 3]])), "needs two points");
        assert_eq!(problem(Curve::around(&[[0.0; 3], [1.0; 3]])), "needs at least three points");
        assert!(problem(Curve::through(&[[1.0; 3], [1.0; 3]])).contains("same point"));
        assert!(problem(Curve::through(&[[1.0; 3], [f64::NAN; 3]])).contains("finite"));
        assert!(problem(Curve::through(&vec![[0.0; 3]; 2000])).contains("more than"));
        // Back on the same line there is no direction at the turning point. A
        // hairpin beside it, and a way that crosses itself, are fine.
        let line = |list: &[f64]| list.iter().map(|x| [*x, 0.0, 2.0 * x]).collect::<Vec<_>>();
        assert!(problem(Curve::through(&line(&[0.0, 1.0, 0.0]))).contains("turns back"));
        assert!(problem(Curve::through(&line(&[0.0, 1.0, 0.0, 1.0]))).contains("turns back"));
        assert!(problem(Curve::through(&line(&[0.0, 0.3, 1.0, 0.9]))).contains("turns back"));
        assert!(problem(Curve::around(&line(&[0.0, 1.0, 2.0]))).contains("turns back"));
        assert_eq!(problem(Curve::through(&line(&[0.0, 0.3, 1.0, 1.1]))), "nothing");
        let hairpin = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.1, 0.0]];
        assert_eq!(problem(Curve::through(&hairpin)), "nothing");
        let back = [[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3], [0.0, 1.0, 0.0]];
        assert_eq!(problem(Curve::through(&back)), "nothing");
    }
}
