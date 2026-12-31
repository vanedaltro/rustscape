//! What a fit does not tell: parameters that hide each other, and differences that are
//! not random.

use rustscape_ir::{Diagnostic, Severity};

use crate::fit::{Estimate, Residual};
use crate::matrix::Matrix;
use crate::warning;

/// How often differences that are random are taken for a pattern, at most.
const CHANCE: f64 = 1e-4;

/// Differences of one measurement that are not random: neighbours in time are alike.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Pattern {
    /// Position of the trial.
    pub trial: usize,
    /// Position of the measurement in the trial.
    pub measurement: usize,
    /// How much a difference has in common with the next one: about 0 if they are
    /// random, and 1 if they change slowly.
    pub correlation: f64,
    /// The root of the mean square of the differences, in the SI unit of the variable.
    pub error: f64,
}

impl Pattern {
    pub(crate) fn message(&self, output: &str, trials: usize) -> Diagnostic {
        let place = match trials {
            1 => String::new(),
            _ => format!(" in trial {}", self.trial + 1),
        };
        let text = format!("what is left of `{output}`{place} is not random");
        warning(text).with_code("not-random").help(
            "the model does not follow the measurement, or its errors depend on each other; the \
             intervals are too narrow",
        )
    }
}

/// Finds measurements whose differences are not random.
///
/// The test compares the sum of the products of neighbours with the root of the sum of
/// their squares. If errors are independent and symmetric, the signs of these products
/// are too, so the chance that the ratio is above `x` is below `exp(-x^2/2)`, whatever
/// the sizes of the errors are (Hoeffding 1963). The signs alone find a pattern that is
/// large in one place only: how often they change is like tossing a coin. This needs at
/// least 16 values to find anything.
pub(crate) fn patterns(residuals: &[Residual], precision: f64) -> Vec<Pattern> {
    let same = |a: &Residual, b: &Residual| (a.trial, a.measurement) == (b.trial, b.measurement);
    let series: Vec<&[Residual]> = residuals.chunk_by(same).collect();
    #[allow(clippy::cast_precision_loss)]
    let chance = CHANCE / (2.0 * series.len() as f64);
    let limit = (-2.0 * libm::log(chance)).sqrt();
    let find = |own: &&[Residual]| {
        let mut own = own.to_vec();
        own.sort_by(|a, b| a.time.total_cmp(&b.time));
        let errors: Vec<f64> = own.iter().map(|own| own.computed - own.measured).collect();
        let square = |all: &mut dyn Iterator<Item = f64>| all.map(|x| x * x).sum::<f64>();
        let sum = square(&mut errors.iter().copied());
        let extent = square(&mut own.iter().map(|own| own.computed));
        // The errors of the simulation are not random either.
        if sum.sqrt() <= 100.0 * precision * extent.sqrt() {
            return None;
        }
        let products = || errors.windows(2).map(|pair| pair[0] * pair[1]);
        let changes = products().filter(|own| *own < 0.0).count();
        let equal = products().filter(|own| *own > 0.0).count();
        let is_pattern = products().sum::<f64>() > limit * square(&mut products()).sqrt()
            || at_most(changes, changes + equal) < chance;
        #[allow(clippy::cast_precision_loss)]
        let count = errors.len() as f64;
        is_pattern.then(|| Pattern {
            trial: own[0].trial,
            measurement: own[0].measurement,
            correlation: products().sum::<f64>() / sum,
            error: (sum / count).sqrt(),
        })
    };
    series.iter().filter_map(find).collect()
}

/// The probability that a coin falls on one side at most `count` times of `all`.
#[allow(clippy::cast_precision_loss)]
fn at_most(count: usize, all: usize) -> f64 {
    // Each term from the one before it, as logarithms, since the first ones are tiny.
    let mut term = -(all as f64) * std::f64::consts::LN_2;
    let mut sum = libm::exp(term);
    for k in 1..=count {
        term += libm::log((all - k + 1) as f64 / k as f64);
        sum += libm::exp(term);
    }
    sum
}

/// Which columns of a matrix hide each other, from the directions in which it does not
/// change. Pairs that have nothing to do with each other are separate, although the
/// directions can mix them.
pub(crate) fn groups(hidden: &[&Vec<f64>], count: usize) -> Vec<Vec<usize>> {
    // The projection on these directions does not depend on how they are chosen.
    let shared = |a: usize, b: usize| hidden.iter().map(|own| own[a] * own[b]).sum::<f64>().abs();
    let mut open: Vec<usize> = (0..count).filter(|k| shared(*k, *k) > 0.0025).collect();
    let mut found = Vec::new();
    while !open.is_empty() {
        let mut group = vec![open.remove(0)];
        let mut next = 0;
        while let Some(&own) = group.get(next) {
            let (near, far): (Vec<usize>, Vec<usize>) =
                open.iter().partition(|other| shared(own, **other) > 0.0025);
            group.extend(near);
            open = far;
            next += 1;
        }
        group.sort_unstable();
        found.push(group);
    }
    found
}

/// Notes about parameters that are determined, but badly.
pub(crate) fn uncertain(parameters: &[Estimate], covariance: &Matrix) -> Vec<Diagnostic> {
    let note = |text: String, help: &str| {
        Diagnostic::new(Severity::Note, text).with_code("uncertain").help(help)
    };
    // Half of the interval relative to the value.
    let width = |own: &Estimate| {
        let (low, high) = own.interval?;
        Some((high - low) / 2.0 / own.value.abs())
    };
    let is_wide = |own: &Estimate, part: f64| width(own).is_some_and(|own| own > part);
    let mut notes = Vec::new();
    for (k, a) in parameters.iter().enumerate() {
        for (j, b) in parameters.iter().enumerate().skip(k + 1) {
            let (Some(first), Some(second)) = (a.deviation, b.deviation) else { continue };
            let common = covariance[(k, j)].abs() / (first * second);
            if common > 0.99 && is_wide(a, 0.1) && is_wide(b, 0.1) {
                let text = format!("`{}` and `{}` can hardly be told apart", a.name, b.name);
                notes.push(note(
                    text,
                    "a change of one is nearly made up by the other; fix one of them, or measure \
                     something else",
                ));
            }
        }
    }
    for own in parameters.iter().filter(|own| is_wide(own, 1.0)) {
        let text = format!("the measurements hardly tell `{}` from zero", own.name);
        notes.push(note(text, "its interval is larger than its value"));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::{at_most, groups};

    #[test]
    fn coins_have_their_probabilities() {
        assert!((at_most(2, 25) * 2.0_f64.powi(25) - 326.0).abs() < 1e-9);
        assert!((at_most(500, 1001) - 0.5).abs() < 1e-10);
        assert!((at_most(4000, 4000) - 1.0).abs() < 1e-9 && at_most(0, 4000) == 0.0);
    }

    #[test]
    fn pairs_are_separate_however_directions_mix_them() {
        let half = 0.5_f64;
        // Both span the same as (1 -1 0 0) and (0 0 1 -1).
        let mixed = [vec![half, -half, half, -half, 0.0], vec![half, -half, -half, half, 0.0]];
        let mixed: Vec<&Vec<f64>> = mixed.iter().collect();
        assert_eq!(groups(&mixed, 5), [vec![0, 1], vec![2, 3]]);
        let third = 3.0_f64.sqrt().recip();
        let one = vec![third, 0.0, -third, third];
        assert_eq!(groups(&[&one], 4), [vec![0, 2, 3]]);
        assert_eq!(groups(&[], 3).len(), 0);
    }
}
