//! Formulas for advancing in time.
//!
//! All methods have the form `x = offset + coefficient * x'` at the new time.
//! The offsets come from a polynomial through earlier points. The backward
//! differentiation formulas use a fixed leading coefficient, as described by
//! Brenan, Campbell and Petzold; backward Euler is the first of them.

use std::collections::VecDeque;
use std::sync::Arc;

/// Values of all symbols at one time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Past {
    pub time: f64,
    /// Shared with the state from before a step, which is kept in case the step
    /// fails.
    pub values: Arc<Vec<f64>>,
    /// The same without the errors of the step that are known; see
    /// [`Formula::refined`].
    pub refined: Arc<Vec<f64>>,
}

impl Past {
    /// Values without a known error.
    pub fn new(time: f64, values: Vec<f64>) -> Self {
        let values = Arc::new(values);
        Self { time, refined: Arc::clone(&values), values }
    }
}

/// Earlier points, newest first.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct History {
    pub points: VecDeque<Past>,
    /// The oldest point was made up from the derivatives at the start, and is
    /// only good for symbols with a known derivative.
    pub made_up: bool,
}

/// Points kept for the highest order and the estimate for one above it.
const KEPT: usize = 8;

impl History {
    pub fn restart(&mut self, time: f64, values: &[f64]) {
        self.points.clear();
        self.points.push_front(Past::new(time, values.to_vec()));
        self.made_up = false;
    }

    /// Number of points that were really computed.
    pub fn genuine(&self) -> usize {
        self.points.len() - usize::from(self.made_up)
    }

    pub fn push(&mut self, time: f64, values: Vec<f64>, refined: Option<Vec<f64>>) {
        let mut past = Past::new(time, values);
        if let Some(refined) = refined {
            past.refined = Arc::new(refined);
        }
        self.points.push_front(past);
        if self.points.len() > KEPT {
            self.points.truncate(KEPT);
            self.made_up = false;
        }
    }

    /// Whether the newest `count` points include the made-up one.
    pub fn reaches_made_up(&self, count: usize) -> bool {
        self.made_up && count >= self.points.len()
    }

    fn times(&self, count: usize) -> Vec<f64> {
        self.points.iter().take(count).map(|past| past.time).collect()
    }

    /// A weighted sum of the newest points.
    pub fn combine(&self, weights: &[f64], symbol: usize) -> f64 {
        weights.iter().zip(&self.points).map(|(w, past)| w * past.values[symbol]).sum()
    }

    fn combine_refined(&self, weights: &[f64], symbol: usize) -> f64 {
        weights.iter().zip(&self.points).map(|(w, past)| w * past.refined[symbol]).sum()
    }

    /// Weights that give the value and slope at `time` of the polynomial
    /// through the newest `count` points.
    pub fn extrapolate(&self, count: usize, time: f64) -> (Vec<f64>, Vec<f64>) {
        interpolation(&self.times(count), time)
    }
}

/// Weights for the value and the slope at `at` of the polynomial through the
/// points at `times`.
pub(crate) fn interpolation(times: &[f64], at: f64) -> (Vec<f64>, Vec<f64>) {
    let count = times.len();
    let (mut values, mut slopes) = (Vec::with_capacity(count), Vec::with_capacity(count));
    for (i, own) in times.iter().enumerate() {
        let (mut value, mut slope) = (1.0, 0.0);
        for (j, other) in times.iter().enumerate() {
            if i != j {
                let width = own - other;
                slope = (slope * (at - other) + value) / width;
                value *= (at - other) / width;
            }
        }
        values.push(value);
        slopes.push(slope);
    }
    (values, slopes)
}

/// Weights of the divided difference over points at `times`.
pub(crate) fn difference(times: &[f64]) -> Vec<f64> {
    let width = |i: usize| -> f64 {
        let others = times.iter().enumerate().filter(|(j, _)| *j != i);
        others.map(|(_, other)| times[i] - other).product()
    };
    (0..times.len()).map(|i| width(i).recip()).collect()
}

/// How a step computes states from their derivatives.
pub(crate) struct Formula {
    pub coefficient: f64,
    /// Weights of earlier values in the offsets.
    offset: Vec<f64>,
    /// Weight of the derivative at the last point in the offsets.
    slope: f64,
    /// Weights of earlier values in the first guess.
    pub guess: Vec<f64>,
    /// How the error of a state follows from its distance to the first guess, if
    /// that is known.
    correction: Option<f64>,
}

/// A formula for refined values; see [`Formula::refined`].
pub(crate) struct Refined {
    pub coefficient: f64,
    offset: Vec<f64>,
}

impl Refined {
    pub fn offset(&self, history: &History, symbol: usize) -> f64 {
        history.combine_refined(&self.offset, symbol)
    }
}

impl Formula {
    /// The backward differentiation formula of an order from 1 to 5 for a step
    /// to `time`.
    pub fn backward(history: &History, order: usize, time: f64) -> Self {
        let step = time - history.points[0].time;
        let (guess, slopes) = history.extrapolate(order + 1, time);
        let leading: f64 = (1..=order).map(|k| 1.0 / as_float(k)).sum();
        let coefficient = step / leading;
        let offset = guess.iter().zip(&slopes).map(|(g, s)| g - coefficient * s).collect();
        // The polynomial through one more point has another slope at the end.
        let ages = history.points.iter().take(order + 1).map(|past| time - past.time);
        let slope: f64 = ages.map(f64::recip).sum();
        let correction = Some(1.0 - coefficient * slope);
        Self { coefficient, offset, slope: 0.0, guess, correction }
    }

    /// The trapezoidal rule for a step to `time`.
    pub fn trapezoidal(history: &History, time: f64) -> Self {
        let step = time - history.points[0].time;
        let (guess, _) = history.extrapolate(history.points.len().min(3), time);
        Self {
            coefficient: step / 2.0,
            offset: vec![1.0],
            slope: step / 2.0,
            guess,
            correction: None,
        }
    }

    /// The formula of the next higher order, which goes on from refined values.
    ///
    /// The error of a formula, divided by the coefficient, is in each
    /// derivative and so in the current through a capacitance or in a force of
    /// inertia. It jumps when the order or the length of steps changes, and
    /// would then look like a change of the signal, for which steps must become
    /// shorter and shorter.
    pub fn refined(&self) -> Option<Refined> {
        let correction = self.correction?;
        let part = 1.0 / (1.0 - correction);
        let weights = self.offset.iter().zip(&self.guess);
        let offset = weights.map(|(own, guess)| part * (own - correction * guess)).collect();
        Some(Refined { coefficient: part * self.coefficient, offset })
    }

    pub fn offset(&self, history: &History, symbol: usize, derivative: usize) -> f64 {
        let slope = self.slope * history.points[0].values[derivative];
        history.combine(&self.offset, symbol) + slope
    }
}

/// Estimates of the error of a step at neighbouring orders, each relative to
/// the tolerance.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Errors {
    /// Error of the step that was made.
    pub made: f64,
    /// The part of the states in it.
    pub states: f64,
    /// Whether the refined values have lost their way: they change much more
    /// from step to step than those without. They then begin again.
    pub astray: bool,
    /// Estimated terms `h^(q+1) x^(q+1)` for orders two and one below, equal to
    /// and one above the one used. Infinite if there are not enough points.
    pub terms: [f64; 4],
}

impl Errors {
    /// The larger of two errors in everything.
    pub fn or(&self, other: &Self) -> Self {
        let larger = |k: usize| self.terms[k].max(other.terms[k]);
        Self {
            made: self.made.max(other.made),
            states: self.states.max(other.states),
            astray: self.astray || other.astray,
            terms: [0, 1, 2, 3].map(larger),
        }
    }

    /// Whether a lower order is clearly better. Little evidence is not enough,
    /// because the terms are disturbed by changes of the step.
    pub fn favour_lower(&self, order: usize) -> bool {
        let [two_below, below, same, _] = self.terms;
        match order {
            0 | 1 => false,
            2 => below <= 0.5 * same,
            _ => below.max(two_below) <= same,
        }
    }
}

/// How much more than others refined values may change.
const FAR: f64 = 10.0;

/// The largest divided differences of some symbols.
#[derive(Debug, Default)]
struct Differences {
    most: f64,
    /// Of states only.
    states: f64,
    /// Of others only, as they are and refined.
    raw: f64,
    refined: f64,
}

pub(crate) struct Measure<'a> {
    pub history: &'a History,
    pub time: f64,
    pub values: &'a [f64],
    /// The values without known errors.
    pub refined: Option<&'a [f64]>,
    /// Symbols to consider and whether each is a state.
    pub symbols: &'a [(usize, bool)],
    pub tolerance: &'a dyn Fn(usize, f64) -> f64,
    /// A length of time that is short for the run. In a step that is shorter
    /// still, the error of a value that is no state may be larger: what counts
    /// is how long it lasts. Otherwise the current of a tiny capacitance, which
    /// is known only as well as time and voltage divided by each other, can make
    /// steps ever shorter.
    pub short: f64,
}

impl Measure<'_> {
    /// Largest divided difference of an order in units of the tolerance, or
    /// `None` if there are not enough points.
    fn difference(&self, order: usize) -> Option<f64> {
        self.differences(order).map(|found| found.most)
    }

    /// The largest divided differences in units of the tolerance.
    fn differences(&self, order: usize) -> Option<Differences> {
        if self.history.points.len() < order {
            return None;
        }
        let points = self.history.points.iter().take(order);
        let mut times = Vec::with_capacity(order + 1);
        times.push(self.time);
        times.extend(points.map(|past| past.time));
        let weights = difference(&times);
        let made_up = self.history.reaches_made_up(order);
        let step = self.time - self.history.points[0].time;
        let brief = if step < self.short { 100.0 * self.short / step } else { 1.0 };
        let mut found = Differences::default();
        for &(symbol, state) in self.symbols {
            if made_up && !state {
                continue;
            }
            let value = self.values[symbol];
            let mut sum = weights[0] * value + self.history.combine(&weights[1..], symbol);
            let size = value.abs().max(self.history.points[0].values[symbol].abs());
            let allowed = (self.tolerance)(symbol, size) * if state { 1.0 } else { brief };
            if let (Some(refined), false) = (self.refined, state) {
                let earlier = self.history.combine_refined(&weights[1..], symbol);
                let other = weights[0] * refined[symbol] + earlier;
                found.raw = found.raw.max(sum.abs() / allowed);
                found.refined = found.refined.max(other.abs() / allowed);
                if other.abs() < sum.abs() {
                    sum = other;
                }
            }
            let ratio = sum.abs() / allowed;
            // A value that is not a number must not look small.
            let ratio = if ratio.is_nan() { f64::INFINITY } else { ratio };
            found.most = found.most.max(ratio);
            if state {
                found.states = found.states.max(ratio);
            }
        }
        Some(found)
    }

    /// `h^(q+1) x^(q+1)` for an order `q`.
    fn term(&self, order: usize) -> Option<f64> {
        let step = self.time - self.history.points[0].time;
        let factor: f64 = (1..=order + 1).map(|k| as_float(k) * step).product();
        Some(self.difference(order + 1)? * factor)
    }

    /// Errors of a step made with a backward differentiation formula.
    pub fn backward(&self, order: usize) -> Errors {
        let ages: Vec<f64> =
            self.history.points.iter().take(order + 1).map(|p| self.time - p.time).collect();
        let step = ages[0];
        // The error constant of a fixed-leading-coefficient formula: the error
        // of the formula itself or of interpolating with it.
        let leading: f64 = (1..=order).map(|k| 1.0 / as_float(k)).sum();
        let actual: f64 = ages[..order].iter().map(|age| step / age).sum();
        let last = ages.get(order).map_or(1.0, |age| step / age);
        let constant = (last - leading + actual).abs().max(last);
        // The distance to the first guess.
        let product: f64 = ages.iter().product();
        let found = self.differences(order + 1);
        let distance = |part: fn(&Differences) -> f64| {
            found.as_ref().map_or(f64::INFINITY, |found| part(found) * product)
        };
        let term = |order: usize| self.term(order).unwrap_or(f64::INFINITY);
        Errors {
            made: constant * distance(|found| found.most),
            states: constant * distance(|found| found.states),
            astray: found.as_ref().is_some_and(|found| found.refined > FAR * found.raw),
            terms: [
                if order > 2 { term(order - 2) } else { f64::INFINITY },
                if order > 1 { term(order - 1) } else { f64::INFINITY },
                term(order),
                term(order + 1),
            ],
        }
    }

    /// Errors of a step made with the trapezoidal rule.
    pub fn trapezoidal(&self) -> Errors {
        let term = self.term(2).unwrap_or(f64::INFINITY);
        let made = term / 12.0;
        let terms = [f64::INFINITY, f64::INFINITY, term, f64::INFINITY];
        Errors { made, states: made, astray: false, terms }
    }
}

/// A small whole number as a float.
pub(crate) fn as_float(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::INFINITY, f64::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Integrates `x' = -x + cos t` from exact starting values with a constant
    /// step and returns the largest error.
    fn error(order: usize, steps: u32) -> f64 {
        // x = (cos t + sin t) / 2 + e^-t
        let exact = |t: f64| f64::midpoint(t.cos(), t.sin()) + (-t).exp();
        let step = 2.0 / f64::from(steps);
        let mut history = History::default();
        for k in (0..=order).rev() {
            let time = -as_float(k) * step;
            history.push(time, vec![exact(time), 0.0], None);
        }
        let mut most = 0.0_f64;
        for k in 1..=steps {
            let time = f64::from(k) * step;
            let formula = Formula::backward(&history, order, time);
            // x = p + c x' with x' = -x + cos t
            let offset = formula.offset(&history, 0, 1);
            let c = formula.coefficient;
            let x = (offset + c * time.cos()) / (1.0 + c);
            history.push(time, vec![x, 0.0], None);
            most = most.max((x - exact(time)).abs());
        }
        most
    }

    #[test]
    fn backward_formulas_have_their_order() {
        for order in 1..=5 {
            let ratio = error(order, 40) / error(order, 80);
            let observed = ratio.log2();
            assert!((observed - as_float(order)).abs() < 0.25, "order {order}: {observed}");
        }
    }

    #[test]
    fn interpolation_is_exact_for_polynomials() {
        let times = [3.0, 2.5, 1.0, 0.2];
        let (values, slopes) = interpolation(&times, 1.7);
        let sum = |weights: &[f64], f: fn(f64) -> f64| -> f64 {
            weights.iter().zip(&times).map(|(w, t)| w * f(*t)).sum()
        };
        let cube = |t: f64| t * t * t - 2.0 * t;
        assert!((sum(&values, cube) - cube(1.7)).abs() < 1e-12);
        assert!((sum(&slopes, cube) - (3.0 * 1.7 * 1.7 - 2.0)).abs() < 1e-12);
        let third: f64 = difference(&times).iter().zip(&times).map(|(w, t)| w * cube(*t)).sum();
        assert!((third - 1.0).abs() < 1e-12);
    }
}
