//! Data on isolines: for each value of the first coordinate a line of data
//! over the others, with breakpoints of its own.
//!
//! The lines are interpolated from the last coordinate to the first. Every
//! method used here is linear in the data, so that a derivative by an inner
//! coordinate is the same interpolation between the derivatives of the lines.

use crate::evaluate::Number;
use crate::graph::BinaryOp::{Add, Divide, Multiply, Subtract};

use super::{Ending, Line, Partial, Problem, RANGE_SLACK, Style, problem};

/// Data over one or more coordinates.
#[derive(Debug)]
pub(super) struct Lines {
    /// Breakpoints of the first coordinate, rising.
    at: Vec<f64>,
    inner: Inner,
}

#[derive(Debug)]
enum Inner {
    /// Values with the slopes at them.
    Values(Vec<f64>, Vec<f64>),
    Lines(Vec<Lines>),
}

fn add<T: Number>(a: T, b: T) -> T {
    a.binary(Add, b)
}

fn minus<T: Number>(a: T, b: T) -> T {
    a.binary(Subtract, b)
}

fn times<T: Number>(a: T, factor: f64) -> T {
    a.binary(Multiply, T::from_f64(factor))
}

impl Lines {
    /// `axes` has the coordinates of every point, the first one first.
    pub fn new(axes: &[&[f64]], values: &[f64], rules: &[Line]) -> Result<Self, Problem> {
        if axes.iter().any(|axis| axis.len() != values.len()) {
            return Err(problem("all columns of a table must have the same length"));
        }
        let mut rows: Vec<usize> = (0..values.len()).collect();
        let place = |row: usize| axes.iter().map(move |axis| axis[row]);
        rows.sort_by(|a, b| {
            // Adding zero makes both kinds of zero the same, as they are for groups.
            let mut pairs = place(*a).zip(place(*b)).map(|(a, b)| (a + 0.0).total_cmp(&(b + 0.0)));
            pairs.find(|order| order.is_ne()).unwrap_or(std::cmp::Ordering::Equal)
        });
        Self::over(axes, values, rules, &rows)
    }

    fn over(
        axes: &[&[f64]],
        values: &[f64],
        rules: &[Line],
        rows: &[usize],
    ) -> Result<Self, Problem> {
        let (own, rest) = axes.split_first().ok_or_else(|| problem("no coordinates"))?;
        let groups: Vec<&[usize]> = rows.chunk_by(|a, b| own[*a] == own[*b]).collect();
        if groups.len() < 2 {
            return Err(Problem {
                message: format!(
                    "a line of data has {} instead of at least two breakpoints",
                    groups.len()
                ),
                help: Some("each combination of outer coordinates needs two points or more"),
            });
        }
        let at: Vec<f64> = groups.iter().map(|group| own[group[0]]).collect();
        let inner = if rest.is_empty() {
            for group in &groups {
                if group.iter().any(|row| values[*row] != values[group[0]]) {
                    let place = own[group[0]];
                    let text = format!("two rows have different values at the same point, {place}");
                    return Err(problem(text));
                }
            }
            let values: Vec<f64> = groups.iter().map(|group| values[group[0]]).collect();
            let slopes = slopes(&at, &values, rules[0]);
            Inner::Values(values, slopes)
        } else {
            let lines = groups.iter().map(|group| Self::over(rest, values, &rules[1..], group));
            Inner::Lines(lines.collect::<Result<_, _>>()?)
        };
        Ok(Self { at, inner })
    }

    /// Whether data is there, or may be continued, wherever it is needed.
    pub fn allows(&self, point: &[f64], rules: &[Line]) -> bool {
        let (x, rule) = (point[0], rules[0]);
        let (first, last) = (self.at[0], self.at[self.at.len() - 1]);
        let slack = RANGE_SLACK * (last - first);
        let own = (x >= first - slack || rule.below != Ending::Error)
            && (x <= last + slack || rule.above != Ending::Error);
        own && match &self.inner {
            Inner::Values(..) => true,
            Inner::Lines(lines) => {
                let used = match rule.style {
                    Style::Closest => {
                        let k = closest(&self.at, x);
                        k..k + 1
                    }
                    Style::Linear => {
                        let k = cell(&self.at, x);
                        k..k + 2
                    }
                    Style::Quadratic | Style::Cubic => 0..lines.len(),
                };
                lines[used].iter().all(|line| line.allows(&point[1..], &rules[1..]))
            }
        }
    }

    pub fn evaluate<T: Number>(&self, partial: &[u8], point: &[T], rules: &[Line]) -> T {
        let (x, rule, order) = (point[0], rules[0], partial[0]);
        let lines = match &self.inner {
            Inner::Values(values, slopes) => {
                return piece(&self.at, x, rule, order, &|k| {
                    let k = k.min(values.len() - 1);
                    (T::from_f64(values[k]), T::from_f64(slopes[k]))
                });
            }
            Inner::Lines(lines) => lines,
        };
        let value = |k: usize| lines[k].evaluate(&partial[1..], &point[1..], &rules[1..]);
        match rule.style {
            Style::Closest => piece(&self.at, x, rule, order, &|k| (value(k), T::from_f64(0.0))),
            Style::Linear => {
                let k = cell(&self.at, x.real());
                let pair = [value(k), value(k + 1)];
                let slope = times(minus(pair[1], pair[0]), 1.0 / (self.at[k + 1] - self.at[k]));
                piece(&self.at, x, rule, order, &|i| (pair[i - k], slope))
            }
            Style::Quadratic | Style::Cubic => {
                let values: Vec<T> = (0..lines.len()).map(value).collect();
                let slopes = slopes(&self.at, &values, rule);
                piece(&self.at, x, rule, order, &|k| (values[k], slopes[k]))
            }
        }
    }
}

/// The cell for a value: the one above a breakpoint, but the last at the end.
fn cell(at: &[f64], x: f64) -> usize {
    at.partition_point(|a| *a <= x).clamp(1, at.len() - 1) - 1
}

/// The closest breakpoint. Halfway between two, it is the one further from zero.
fn closest(at: &[f64], x: f64) -> usize {
    let k = cell(at, x);
    let (low, high) = (x - at[k], at[k + 1] - x);
    let up = high < low || high == low && at[k + 1].abs() >= at[k].abs();
    k + usize::from(up)
}

/// One coordinate: the value or a derivative from the values and slopes at the
/// breakpoints around it.
fn piece<T: Number>(at: &[f64], x: T, rule: Line, order: u8, node: &impl Fn(usize) -> (T, T)) -> T {
    let zero = T::from_f64(0.0);
    let real = x.real();
    if real.is_nan() {
        return T::from_f64(f64::NAN);
    }
    if rule.style == Style::Closest {
        return if order == 0 { node(closest(at, real)).0 } else { zero };
    }
    let last = at.len() - 1;
    let k = cell(at, real);
    let outside = if real < at[0] {
        Some((0, rule.below))
    } else if real > at[last] {
        Some((last, rule.above))
    } else {
        None
    };
    if let Some((end, ending)) = outside {
        let (value, slope) = node(end);
        return match (ending, order) {
            (_, 0) if ending == Ending::Constant => value,
            (_, 0) => add(value, slope.binary(Multiply, minus(x, T::from_f64(at[end])))),
            (Ending::Linear | Ending::Error, 1) => slope,
            _ => zero,
        };
    }
    let width = at[k + 1] - at[k];
    let ((start, slope), (stop, last_slope)) = (node(k), node(k + 1));
    let (first, second) = (times(slope, width), times(last_slope, width));
    let rise = minus(stop, start);
    // The polynomial in the part of the cell that has these ends and slopes.
    let mut factors = [
        start,
        first,
        minus(times(rise, 3.0), add(times(first, 2.0), second)),
        minus(add(first, second), times(rise, 2.0)),
    ];
    if rule.style == Style::Linear {
        factors = [start, rise, zero, zero];
    }
    for _ in 0..order.min(4) {
        factors = [factors[1], times(factors[2], 2.0), times(factors[3], 3.0), zero]
            .map(|factor| times(factor, 1.0 / width));
    }
    let part = minus(x, T::from_f64(at[k])).binary(Divide, T::from_f64(width));
    factors.into_iter().rev().fold(zero, |sum, factor| add(factor, sum.binary(Multiply, part)))
}

/// The slopes at the breakpoints of a line.
fn slopes<T: Number>(at: &[f64], values: &[T], rule: Line) -> Vec<T> {
    let widths: Vec<f64> = at.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let steep: Vec<T> = (values.windows(2).zip(&widths))
        .map(|(pair, width)| times(minus(pair[1], pair[0]), 1.0 / width))
        .collect();
    match rule.style {
        Style::Closest => vec![T::from_f64(0.0); at.len()],
        Style::Linear => {
            let mut slopes = steep.clone();
            slopes.push(steep[steep.len() - 1]);
            slopes
        }
        Style::Quadratic => quadratic(&widths, &steep, rule),
        Style::Cubic => cubic(&widths, &steep, rule),
    }
}

/// Parabolas with a continuous slope. Each cell gives the slope at its end from
/// that at its start, so one slope is free: it is zero at an end with constant
/// continuation, and otherwise makes the curvature as small as possible.
fn quadratic<T: Number>(widths: &[f64], steep: &[T], rule: Line) -> Vec<T> {
    let next = |slope: T, steep: &T| minus(times(*steep, 2.0), slope);
    let first = if rule.below == Ending::Constant {
        T::from_f64(0.0)
    } else if rule.above == Ending::Constant {
        steep.iter().rev().fold(T::from_f64(0.0), next)
    } else {
        // With a first slope s, the slopes are p + s or p - s in turn, with p
        // those for a first slope of zero.
        let (mut slope, mut sign) = (T::from_f64(0.0), 1.0);
        let (mut sum, mut weight) = (T::from_f64(0.0), 0.0);
        for (steep, width) in steep.iter().zip(widths) {
            sum = add(sum, times(minus(*steep, slope), sign / width));
            weight += 1.0 / width;
            (slope, sign) = (next(slope, steep), -sign);
        }
        times(sum, 1.0 / weight)
    };
    let mut slopes = vec![first];
    for steep in steep {
        slopes.push(next(slopes[slopes.len() - 1], steep));
    }
    slopes
}

/// Cubic polynomials with a continuous second derivative. At an end it is zero,
/// or the slope is with constant continuation.
fn cubic<T: Number>(widths: &[f64], steep: &[T], rule: Line) -> Vec<T> {
    let last = widths.len();
    // Elimination in a matrix with three diagonals; the middle one dominates.
    let mut above = Vec::with_capacity(last + 1);
    let mut right: Vec<T> = Vec::with_capacity(last + 1);
    for k in 0..=last {
        let ending = if k == 0 { rule.below } else { rule.above };
        let (left, middle, upper, value) = if k > 0 && k < last {
            let (low, high) = (1.0 / widths[k - 1], 1.0 / widths[k]);
            let value = add(times(steep[k - 1], 3.0 * low), times(steep[k], 3.0 * high));
            (low, 2.0 * (low + high), high, value)
        } else if ending == Ending::Constant {
            (0.0, 1.0, 0.0, T::from_f64(0.0))
        } else {
            let value = times(steep[k.min(last - 1)], 3.0);
            if k == 0 { (0.0, 2.0, 1.0, value) } else { (1.0, 2.0, 0.0, value) }
        };
        let (before, known) = match (above.last(), right.last()) {
            (Some(above), Some(known)) => (*above, *known),
            _ => (0.0, T::from_f64(0.0)),
        };
        let pivot = middle - left * before;
        above.push(upper / pivot);
        right.push(times(minus(value, times(known, left)), 1.0 / pivot));
    }
    for k in (0..last).rev() {
        right[k] = minus(right[k], times(right[k + 1], above[k]));
    }
    right
}

/// The next derivative by one coordinate, or `None` if it is zero everywhere.
pub(super) fn raise(partial: Partial, axis: usize, rules: &[Line]) -> bool {
    let most = match rules[axis].style {
        Style::Closest => 0,
        Style::Linear => 1,
        Style::Quadratic => 2,
        Style::Cubic => 3,
    };
    partial.0[axis] <= most
}
