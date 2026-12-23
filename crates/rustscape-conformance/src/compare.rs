//! Compares a simulated trajectory with its reference.

use serde::Serialize;

use crate::manifest::Tolerance;
use crate::trajectory::{Side, Trajectories};

/// One compared sample.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Sample {
    /// Signal name.
    pub signal: String,
    /// Simulation time.
    pub time: f64,
    /// Reference value.
    pub expected: f64,
    /// Simulated value, or `None` if the simulation has no value there.
    pub actual: Option<f64>,
    /// Absolute difference, or `None` if it cannot be computed.
    pub error: Option<f64>,
    /// Largest difference the tolerance permits.
    pub allowed: f64,
}

/// The outcome of comparing every reference sample.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    /// The sample with the largest absolute difference.
    pub largest: Option<Sample>,
    /// The earliest sample outside tolerance for each failing signal.
    pub violations: Vec<Sample>,
}

impl Comparison {
    /// Whether every sample is within tolerance.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }
}

/// Compares every reference sample with the interpolated simulation result.
///
/// A sample passes when `|actual - expected| <= absolute + relative *
/// |expected|`. A signal that is missing, ends early or is not finite fails.
#[must_use]
pub fn compare(
    reference: &Trajectories,
    actual: &Trajectories,
    tolerance: Tolerance,
) -> Comparison {
    let mut result = Comparison { largest: None, violations: Vec::new() };
    for (signal, values) in reference.signals() {
        let mut failed = false;
        for (index, (&time, &expected)) in reference.time().iter().zip(values).enumerate() {
            let sample = evaluate(reference, actual, tolerance, signal, index, time, expected);
            let within = sample.error.is_some_and(|error| error <= sample.allowed);
            if !within && !failed {
                failed = true;
                result.violations.push(sample.clone());
            }
            if sample.error > result.largest.as_ref().and_then(|s| s.error) {
                result.largest = Some(sample);
            }
        }
    }
    result
}

fn evaluate(
    reference: &Trajectories,
    actual: &Trajectories,
    tolerance: Tolerance,
    signal: &str,
    index: usize,
    time: f64,
    expected: f64,
) -> Sample {
    let times = reference.time();
    let before = actual.value(signal, time, Side::Before);
    let after = actual.value(signal, time, Side::After);
    let value = if times.get(index + 1) == Some(&time) {
        before
    } else if index > 0 && times[index - 1] == time {
        after
    } else {
        // The reference has one value here, so either side of a jump that the
        // simulation places at exactly this time is acceptable.
        match (before, after) {
            (Some(b), Some(a)) if (b - expected).abs() < (a - expected).abs() => Some(b),
            _ => after,
        }
    };
    let error = value.map(|v| (v - expected).abs()).filter(|e| e.is_finite());
    Sample {
        signal: signal.to_owned(),
        time,
        expected,
        actual: value.filter(|v| v.is_finite()),
        error,
        allowed: tolerance.absolute + tolerance.relative * expected.abs(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const TOLERANCE: Tolerance = Tolerance { absolute: 0.01, relative: 0.1 };

    fn trace(time: &[f64], values: &[f64]) -> Trajectories {
        let signals = BTreeMap::from([("x".to_owned(), values.to_vec())]);
        Trajectories::new(time.to_vec(), signals).unwrap()
    }

    #[test]
    fn reports_the_largest_error_when_passing() {
        let reference = trace(&[0.0, 1.0, 2.0], &[0.0, 1.0, 10.0]);
        let result = compare(&reference, &trace(&[0.0, 1.0, 2.0], &[0.005, 1.05, 10.5]), TOLERANCE);
        assert!(result.passed());
        assert_eq!(result.largest.unwrap().time, 2.0);
    }

    #[test]
    fn reports_the_first_violation() {
        let reference = trace(&[0.0, 1.0, 2.0], &[0.0, 1.0, 10.0]);
        let result = compare(&reference, &trace(&[0.0, 1.0, 2.0], &[0.0, 1.5, 20.0]), TOLERANCE);
        let sample = &result.violations[0];
        assert_eq!(result.violations.len(), 1);
        assert_eq!((sample.signal.as_str(), sample.time), ("x", 1.0));
        assert_eq!((sample.expected, sample.actual), (1.0, Some(1.5)));
    }

    #[test]
    fn combines_absolute_and_relative_tolerance() {
        let zero = trace(&[0.0], &[0.0]);
        assert!(compare(&zero, &trace(&[0.0], &[0.01]), TOLERANCE).passed());
        assert!(!compare(&zero, &trace(&[0.0], &[0.011]), TOLERANCE).passed());
        let ten = trace(&[0.0], &[10.0]);
        assert!(compare(&ten, &trace(&[0.0], &[11.0]), TOLERANCE).passed());
        assert!(!compare(&ten, &trace(&[0.0], &[11.02]), TOLERANCE).passed());
    }

    #[test]
    fn interpolates_the_simulation() {
        let reference = trace(&[0.5], &[0.5]);
        assert!(compare(&reference, &trace(&[0.0, 1.0], &[0.0, 1.0]), TOLERANCE).passed());
    }

    #[test]
    fn missing_short_or_non_finite_signals_fail() {
        let reference = trace(&[0.0, 1.0], &[1.0, 1.0]);
        let other = Trajectories::new(vec![0.0, 1.0], BTreeMap::new()).unwrap();
        assert!(!compare(&reference, &other, TOLERANCE).passed());
        let short = compare(&reference, &trace(&[0.0, 0.5], &[1.0, 1.0]), TOLERANCE);
        assert_eq!(short.violations[0].actual, None);
        assert!(!compare(&reference, &trace(&[0.0, 1.0], &[1.0, f64::NAN]), TOLERANCE).passed());
    }

    #[test]
    fn compares_both_sides_of_a_jump() {
        let jump = trace(&[0.0, 1.0, 1.0, 2.0], &[0.0, 0.0, 5.0, 5.0]);
        assert!(compare(&jump, &jump, TOLERANCE).passed());
        let late = trace(&[0.0, 1.5, 1.5, 2.0], &[0.0, 0.0, 5.0, 5.0]);
        assert!(!compare(&jump, &late, TOLERANCE).passed());
    }
}
