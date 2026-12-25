//! The energy of offsets in a model with amplitudes.
//!
//! The product of two waves has a mean and a pulsation `Re(P exp(2 j a))`, where
//! `a` is the angle of the network. Accounts leave out the pulsation, but the
//! square of an offset that decays is a part of it that does not pulsate: `P`
//! turns backwards there. Integration by parts,
//!
//! ```text
//! integral of P exp(2 j a) = [P exp(2 j a)/(2 j w)] - integral of dP/dt exp(2 j a)/(2 j w)
//! ```
//!
//! separates both. The first term only oscillates around zero, so accounts
//! leave out its present value. The second one is zero at rest and has all that
//! an offset contributes. `P` is a polynomial within a step, and the step can be
//! longer than many periods, so the integral is taken with spherical Bessel
//! functions, which belong to the Legendre polynomials.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use rustscape_compile::{CompiledModel, PhasorKind};
use rustscape_solve::Sample;

use super::ports::Flow;

/// The factors of the sine and the cosine.
pub(super) type Pair = [f64; 2];

/// Samples in a step between its ends.
const COUNT: usize = 4;

/// The pulsation of the power through some flows.
pub(super) fn pulsation(flows: &[Flow], values: &[f64]) -> Pair {
    let mut sum = [0.0; 2];
    for flow in flows {
        let Some((through, across)) = flow.cosines else { continue };
        let (i, v) = ([flow.through, through], [flow.across, across]);
        let (i, v) = (i.map(|k| values[k]), v.map(|k| values[k]));
        sum[0] += flow.sign() * (i[0] * v[0] - i[1] * v[1]);
        sum[1] += flow.sign() * (i[0] * v[1] + i[1] * v[0]);
    }
    sum
}

/// The rate of an amplitude in a motion at another pace.
///
/// An amplitude `X` stands for a quantity with the rate `dX/dt + j w X`. At
/// another pace this sum changes in proportion and not `dX/dt` alone.
pub(super) struct Turn {
    /// The positions of the rates of both parts, if they occur.
    rates: [Option<usize>; 2],
    values: [usize; 2],
    speed: f64,
    /// Whether the pace changes the quantity itself and not its rate.
    negated: bool,
}

impl Turn {
    /// Corrects rates after all values were changed as if they did not turn.
    pub fn change(&self, values: &mut [f64], pace: f64) {
        let [re, im] = self.values.map(|k| values[k]);
        // Of what is negated, the values here have the factor already.
        let share = if self.negated { (1.0 - pace) / pace } else { pace - 1.0 };
        for (rate, turned) in self.rates.iter().zip([-im, re]) {
            if let Some(rate) = rate {
                values[*rate] += share * self.speed * turned;
            }
        }
    }
}

/// Finds the rates of amplitudes among some symbols. `negated` says whether a
/// quantity that is integrated changes its sign with the direction.
pub(super) fn turns(
    model: &CompiledModel,
    rates: &BTreeMap<usize, usize>,
    symbols: &[usize],
    negated: impl Fn(usize) -> bool,
) -> Vec<Turn> {
    let Some(phasors) = model.phasors() else { return Vec::new() };
    let speed = TAU * phasors.frequency();
    // By the name of the whole, the element and the order.
    let mut found: BTreeMap<(&str, u32, u32), [Option<usize>; 2]> = BTreeMap::new();
    for (place, symbol) in symbols.iter().enumerate() {
        let info = model.symbol_info(model.symbol_at(*symbol));
        let Some(part) = phasors.part(info.variable) else { continue };
        let which = match part.kind {
            PhasorKind::Real => 0,
            PhasorKind::Imaginary => 1,
            _ => continue,
        };
        found.entry((&part.name, info.element, info.order)).or_default()[which] = Some(place);
    }
    let first = found.iter().filter(|((_, _, order), _)| *order == 1);
    first
        .filter_map(|((name, element, _), own)| {
            let [Some(re), Some(im)] = *found.get(&(*name, *element, 0))? else { return None };
            let base = own.iter().flatten().find_map(|place| rates.get(&symbols[*place]))?;
            Some(Turn { rates: *own, values: [re, im], speed, negated: negated(*base) })
        })
        .collect()
}

/// The pulsations at the samples of a step, of all power and of what is stored.
#[derive(Default)]
pub(super) struct Pulsations {
    count: usize,
    list: [(f64, f64, [Pair; 2]); COUNT],
}

impl Pulsations {
    pub fn add(&mut self, sample: &Sample, pairs: [Pair; 2]) {
        if let Some(place) = self.list.get_mut(self.count) {
            *place = (sample.time, sample.weight, pairs);
        }
        self.count += 1;
    }

    /// The energies that belong to offsets and not to a pulsation. `ends` has
    /// what the pulsations had added at the end of the last step, and whether
    /// there was one; an event can have changed that.
    pub fn offsets(&self, samples: &[Sample], speed: f64, ends: &mut [f64; 3]) -> [f64; 2] {
        let [first, .., last] = samples else { return [0.0; 2] };
        if speed == 0.0 {
            return [0.0; 2];
        }
        let length = last.time - first.time;
        if self.count != COUNT || length <= 0.0 {
            // A jump lasts no time. Its energy counts as a whole.
            let (time, weight, pairs) = self.list[0];
            return pairs.map(|pair| weight * present(pair, speed, time));
        }
        let begun = std::mem::replace(&mut ends[2], 1.0) != 0.0;
        [0, 1].map(|which| {
            let shape = Shape::new(&self.list, which, first.time, length);
            // The integral of Re(P exp(2 j a)) for a constant P.
            let swing = |end: f64, time: f64| {
                let [re, im] = shape.at(end);
                present([im, -re], speed, time) / (2.0 * speed)
            };
            let change = if begun { ends[which] - swing(-1.0, first.time) } else { 0.0 };
            ends[which] = swing(1.0, last.time);
            change + shape.offset(speed, length, f64::midpoint(first.time, last.time))
        })
    }
}

/// `Re(P exp(2 j a))` with `exp(2 j a) = -exp(2 j w t)`.
fn present([re, im]: Pair, speed: f64, time: f64) -> f64 {
    let (sine, cosine) = (2.0 * speed * time).sin_cos();
    im * sine - re * cosine
}

/// A pulsation within a step, as the factors of Legendre polynomials.
struct Shape([Pair; COUNT]);

impl Shape {
    fn new(list: &[(f64, f64, [Pair; 2]); COUNT], which: usize, start: f64, length: f64) -> Self {
        let mut factors = [[0.0; 2]; COUNT];
        for (time, weight, pairs) in list {
            let x = 2.0 * (time - start) / length - 1.0;
            let polynomials = [1.0, x, (3.0 * x * x - 1.0) / 2.0, (5.0 * x * x - 3.0) * x / 2.0];
            for ((own, value), odd) in factors.iter_mut().zip(polynomials).zip([1.0, 3.0, 5.0, 7.0])
            {
                let share = odd * value * weight / length;
                own[0] += share * pairs[which][0];
                own[1] += share * pairs[which][1];
            }
        }
        Self(factors)
    }

    /// The value at the start, for -1, or at the end, for 1.
    fn at(&self, end: f64) -> Pair {
        let [a, b, c, d] = self.0;
        [0, 1].map(|k| a[k] + c[k] + end * (b[k] + d[k]))
    }

    /// Minus the integral of `Re(dP/dt exp(2 j a)/(2 j w))`.
    fn offset(&self, speed: f64, length: f64, middle: f64) -> f64 {
        // With P2' = 3 P1 and P3' = 5 P2 + P0. The integral of P_n exp(j k x)
        // over -1 to 1 is 2 j^n j_n(k).
        let [_, a, b, c] = self.0;
        let [j0, j1, j2] = bessel(speed * length);
        let part = |k: usize, turned: f64| {
            2.0 * ((a[k] + c[k]) * j0 + 3.0 * turned * j1 - 5.0 * c[k] * j2)
        };
        let (re, im) = (part(0, -b[1]), part(1, b[0]));
        // The factor is j/(2 w).
        present([-im, re], speed, middle) / (2.0 * speed)
    }
}

/// The spherical Bessel functions of the orders 0, 1 and 2.
fn bessel(x: f64) -> [f64; 3] {
    if x > 1.0 {
        let (sine, cosine) = x.sin_cos();
        let j0 = sine / x;
        let j1 = (j0 - cosine) / x;
        return [j0, j1, 3.0 * j1 / x - j0];
    }
    // Where these differences cancel, the series.
    let mut lead = 1.0;
    [1.0, 3.0, 5.0].map(|odd| {
        let (mut term, mut sum) = (lead, lead);
        for k in (1..=9).map(f64::from) {
            term *= -x * x / (2.0 * k * (odd + 2.0 * k));
            sum += term;
        }
        lead *= x / (odd + 2.0);
        sum
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bessel_functions_have_known_values() {
        // From the closed forms, with 30 digits.
        let table = [
            (0.1, [0.998_334_166_468_281_5, 0.033_300_011_902_557_57, 6.661_906_084_455_687e-4]),
            (1.0, [0.841_470_984_807_896_5, 0.301_168_678_939_756_8, 0.062_035_052_011_373_86]),
            (5.0, [-0.191_784_854_932_627_7, -0.095_089_408_079_170_8, 0.134_731_210_085_125_2]),
        ];
        for (x, wanted) in table {
            for (found, wanted) in bessel(x).into_iter().zip(wanted) {
                assert!((found - wanted).abs() < 1e-14, "{x}: {found}, not {wanted}");
            }
        }
        // Both ways agree where they meet.
        for (a, b) in bessel(1.0).into_iter().zip(bessel(1.0 + 1e-15)) {
            assert!((a - b).abs() < 1e-14);
        }
    }
}
