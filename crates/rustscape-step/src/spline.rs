//! B-spline curves and surfaces, rational ones too.

use rustscape_ir::Diagnostic;

use crate::records::invalid;
use crate::vector::{Range, Vector, distance, real};

/// The highest degree, for the size of tables.
const DEGREE: usize = 25;

/// Knots with their degree: how the parameter chooses among points.
#[derive(Debug, Clone)]
pub(crate) struct Knots {
    degree: usize,
    /// Each as often as it counts.
    all: Vec<f64>,
}

/// The weights of `degree + 1` points and their derivatives.
struct Basis {
    first: usize,
    value: [f64; DEGREE + 1],
    slope: [f64; DEGREE + 1],
}

impl Knots {
    /// `points` is how many points there are.
    pub fn new(
        degree: usize,
        points: usize,
        knots: &[f64],
        counts: &[usize],
    ) -> Result<Self, Diagnostic> {
        if degree == 0 || degree > DEGREE {
            return Err(invalid(format!("a spline has the degree {degree}")));
        }
        let wanted = points + degree + 1;
        let total = counts.iter().try_fold(0_usize, |sum, own| sum.checked_add(*own));
        if points <= degree || total != Some(wanted) || knots.len() != counts.len() {
            return Err(invalid("the numbers of points and knots of a spline do not fit"));
        }
        if knots.windows(2).any(|pair| pair[0] > pair[1]) {
            return Err(invalid("the knots of a spline do not increase"));
        }
        let repeated = knots.iter().zip(counts).flat_map(|(own, n)| std::iter::repeat_n(*own, *n));
        let own = Self { degree, all: repeated.collect() };
        let Range { from, to, .. } = own.range();
        if from < to { Ok(own) } else { Err(invalid("the knots of a spline are all the same")) }
    }

    /// Knots at whole numbers. If `clamped`, the ends count so often that the
    /// spline begins and ends at points.
    pub fn even(degree: usize, points: usize, clamped: bool) -> Result<Self, Diagnostic> {
        if degree == 0 || points <= degree {
            return Err(invalid("a spline has too few points"));
        }
        if !clamped {
            let count = points + degree + 1;
            let knots: Vec<f64> = (0..count).map(real).collect();
            return Self::new(degree, points, &knots, &vec![1; count]);
        }
        let spans = points - degree;
        let knots: Vec<f64> = (0..=spans).map(real).collect();
        let mut counts = vec![1; spans + 1];
        counts[0] = degree + 1;
        counts[spans] = degree + 1;
        Self::new(degree, points, &knots, &counts)
    }

    /// Knots of joined Bézier curves.
    pub fn pieces(degree: usize, points: usize) -> Result<Self, Diagnostic> {
        if degree == 0 || points <= degree || !(points - 1).is_multiple_of(degree) {
            return Err(invalid("a Bézier curve has a wrong number of points"));
        }
        let spans = (points - 1) / degree;
        let knots: Vec<f64> = (0..=spans).map(real).collect();
        let mut counts = vec![degree; spans + 1];
        counts[0] = degree + 1;
        counts[spans] = degree + 1;
        Self::new(degree, points, &knots, &counts)
    }

    pub fn range(&self) -> Range {
        let last = self.all.len() - 1 - self.degree;
        Range { from: self.all[self.degree], to: self.all[last], closed: false }
    }

    /// Where polynomials meet, with both ends.
    pub fn breaks(&self) -> Vec<f64> {
        let last = self.all.len() - 1 - self.degree;
        let mut found = self.all[self.degree..=last].to_vec();
        found.dedup();
        found
    }

    fn basis(&self, t: f64) -> Basis {
        let p = self.degree;
        let last = self.all.len() - 2 - p;
        // The span with some length in which t lies.
        let above = self.all[p..=last].partition_point(|own| *own <= t);
        let mut span = p + above.max(1) - 1;
        while span > p && self.all[span] >= self.all[span + 1] {
            span -= 1;
        }
        let knot = |k: usize| self.all[k];
        let mut value = [0.0; DEGREE + 1];
        let mut lower = [0.0; DEGREE + 1];
        value[0] = 1.0;
        for level in 1..=p {
            if level == p {
                lower = value;
            }
            let mut saved = 0.0;
            for (k, value) in value.iter_mut().enumerate().take(level) {
                let (right, left) = (knot(span + k + 1), knot(span + 1 + k - level));
                let width = right - left;
                let part = if width > 0.0 { *value / width } else { 0.0 };
                *value = saved + (right - t) * part;
                saved = (t - left) * part;
            }
            value[level] = saved;
        }
        let mut slope = [0.0; DEGREE + 1];
        // The derivative follows from the values of one degree less.
        for (k, slope) in slope.iter_mut().enumerate().take(p + 1) {
            let part = |k: usize| {
                let width = knot(span + k + 1) - knot(span + k + 1 - p);
                if width > 0.0 { lower[k] * real(p) / width } else { 0.0 }
            };
            let up = if k > 0 { part(k - 1) } else { 0.0 };
            let down = if k < p { part(k) } else { 0.0 };
            *slope = up - down;
        }
        Basis { first: span - p, value, slope }
    }
}

/// A point times its weight, and the weight.
pub(crate) type Weighted = [f64; 4];

pub(crate) fn weighted(point: Vector, weight: f64) -> Weighted {
    [point[0] * weight, point[1] * weight, point[2] * weight, weight]
}

fn collect(sum: &mut Weighted, point: &Weighted, by: f64) {
    for (sum, own) in sum.iter_mut().zip(point) {
        *sum += own * by;
    }
}

fn plain(sum: &Weighted) -> Vector {
    [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3]]
}

/// The derivative of a quotient whose value is `point`.
fn slope(change: &Weighted, sum: &Weighted, point: Vector) -> Vector {
    std::array::from_fn(|k| (change[k] - point[k] * change[3]) / sum[3])
}

#[derive(Debug, Clone)]
pub(crate) struct Spline {
    knots: Knots,
    points: Vec<Weighted>,
    range: Range,
}

fn check(points: &[Weighted]) -> Result<(), Diagnostic> {
    if points.iter().all(|own| own.iter().all(|x| x.is_finite()) && own[3] > 0.0) {
        return Ok(());
    }
    Err(invalid("a spline has a weight that is not above zero"))
}

impl Spline {
    /// `near` is the distance at which two points count as one.
    pub fn new(knots: Knots, points: Vec<Weighted>, near: f64) -> Result<Self, Diagnostic> {
        check(&points)?;
        let range = knots.range();
        let mut own = Self { knots, points, range };
        let ends = distance(own.eval(range.from).0, own.eval(range.to).0);
        let size = own.points.iter().map(|p| distance(plain(p), plain(&own.points[0])));
        own.range.closed = ends <= near.min(1e-3 * size.fold(0.0, f64::max));
        Ok(own)
    }

    pub fn range(&self) -> Range {
        self.range
    }

    pub fn breaks(&self) -> Vec<f64> {
        self.knots.breaks()
    }

    pub fn eval(&self, t: f64) -> (Vector, Vector) {
        let basis = self.knots.basis(self.range.inside(t));
        let (mut sum, mut change) = ([0.0; 4], [0.0; 4]);
        for k in 0..=self.knots.degree {
            let point = &self.points[basis.first + k];
            collect(&mut sum, point, basis.value[k]);
            collect(&mut change, point, basis.slope[k]);
        }
        let point = plain(&sum);
        (point, slope(&change, &sum, point))
    }
}

/// A surface over two parameters.
#[derive(Debug, Clone)]
pub(crate) struct Net {
    knots: [Knots; 2],
    /// Rows for the first parameter, one after the other.
    points: Vec<Weighted>,
    pub ranges: [Range; 2],
    /// Whether each side, at the lower and upper end of each parameter, is
    /// only a point.
    pub points_at: [[bool; 2]; 2],
}

impl Net {
    pub fn new(knots: [Knots; 2], points: Vec<Weighted>, near: f64) -> Result<Self, Diagnostic> {
        check(&points)?;
        let ranges = [knots[0].range(), knots[1].range()];
        let mut own = Self { knots, points, ranges, points_at: [[false; 2]; 2] };
        let first = plain(&own.points[0]);
        let size = own.points.iter().map(|p| distance(plain(p), first)).fold(0.0, f64::max);
        let near = near.min(1e-3 * size);
        for way in 0..2 {
            let across = own.ranges[1 - way];
            let sides: [Vec<Vector>; 2] = [own.ranges[way].from, own.ranges[way].to].map(|at| {
                let step = (across.to - across.from) / 16.0;
                let other = (0..=16).map(|k| across.from + step * f64::from(k));
                other
                    .map(|other| own.eval(if way == 0 { [at, other] } else { [other, at] }).0)
                    .collect()
            });
            let equal = sides[0].iter().zip(&sides[1]).all(|(a, b)| distance(*a, *b) <= near);
            let single = sides.map(|side| side.iter().all(|p| distance(*p, side[0]) <= near));
            own.points_at[way] = single;
            own.ranges[way].closed = equal && single != [true; 2];
        }
        Ok(own)
    }

    /// How many steps of work one point takes.
    pub fn cost(&self) -> usize {
        4 + 2 * (self.knots[0].degree + 1) * (self.knots[1].degree + 1)
    }

    pub fn breaks(&self, way: usize) -> Vec<f64> {
        self.knots[way].breaks()
    }

    /// The point and its derivatives with respect to both parameters.
    pub fn eval(&self, [u, v]: [f64; 2]) -> (Vector, Vector, Vector) {
        let across = self.knots[0].basis(self.ranges[0].inside(u));
        let along = self.knots[1].basis(self.ranges[1].inside(v));
        let row = self.points.len() / (self.knots[0].all.len() - self.knots[0].degree - 1);
        let (mut sum, mut du, mut dv) = ([0.0; 4], [0.0; 4], [0.0; 4]);
        for i in 0..=self.knots[0].degree {
            let (mut own, mut change) = ([0.0; 4], [0.0; 4]);
            let from = (across.first + i) * row + along.first;
            for k in 0..=self.knots[1].degree {
                collect(&mut own, &self.points[from + k], along.value[k]);
                collect(&mut change, &self.points[from + k], along.slope[k]);
            }
            collect(&mut sum, &own, across.value[i]);
            collect(&mut du, &own, across.slope[i]);
            collect(&mut dv, &change, across.value[i]);
        }
        let point = plain(&sum);
        (point, slope(&du, &sum, point), slope(&dv, &sum, point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rational_spline_is_an_exact_circle() {
        // A quarter with weights 1, 1/sqrt(2), 1, three times.
        let half = 0.5_f64.sqrt();
        let corners = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0], [-1.0, 1.0], [-1.0, 0.0]];
        let points = corners.iter().enumerate();
        let points =
            points.map(|(k, [x, y])| weighted([*x, *y, 0.0], if k % 2 == 1 { half } else { 1.0 }));
        let knots = Knots::new(2, 5, &[0.0, 1.0, 2.0], &[3, 2, 3]).unwrap();
        let arc = Spline::new(knots, points.collect(), 1e-9).unwrap();
        for k in 0..=40 {
            let t = f64::from(k) / 20.0;
            let (point, slope) = arc.eval(t);
            assert!((crate::vector::length(point) - 1.0).abs() < 1e-15, "{point:?}");
            assert!(crate::vector::dot(point, slope).abs() < 1e-14);
            if k > 0 && k < 40 && k != 20 {
                let (a, b) = (arc.eval(t - 1e-6).0, arc.eval(t + 1e-6).0);
                assert!((slope[0] - (b[0] - a[0]) / 2e-6).abs() < 1e-8);
            }
        }
        assert!(!arc.range().closed);
    }

    #[test]
    fn knots_that_do_not_fit_are_refused() {
        assert!(Knots::new(2, 5, &[0.0, 1.0], &[3, 3]).is_err());
        assert!(Knots::new(2, 3, &[1.0, 0.0], &[3, 3]).is_err());
        assert!(Knots::new(2, 3, &[1.0, 1.0], &[3, 3]).is_err());
        assert!(Knots::new(0, 3, &[0.0, 1.0], &[2, 2]).is_err());
        assert!(Knots::new(2, 3, &[0.0, 1.0], &[usize::MAX, 7]).is_err());
        assert!(Knots::new(90, 91, &[0.0, 1.0], &[91, 91]).is_err());
        assert!(Knots::pieces(3, 7).is_ok() && Knots::pieces(3, 6).is_err());
        // One polynomial after the other, without ends that count more often.
        let even = Knots::even(3, 7, false).unwrap();
        assert_eq!((even.range().from, even.range().to), (3.0, 7.0));
    }
}
