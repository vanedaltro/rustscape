//! Random values that depend only on a seed and the number of a run.
//!
//! Every run has its own sequence, so values do not depend on which thread
//! computes a run or on how many runs there are. The generator is `SplitMix64`
//! (Steele, Lea and Flood 2014): a counter grows by a fixed odd number, and a
//! mixing function turns it into 64 random bits. The counter of run `k` begins
//! at the mixed value of `seed + (k + 1) * step`. Each parameter takes exactly
//! one number, which the inverse of its distribution function maps to a value.

use rustscape_ir::Diagnostic;

use crate::error;
use crate::normal;

/// The odd number closest to 2^64 divided by the golden ratio.
const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

fn mix(mut bits: u64) -> u64 {
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^ (bits >> 31)
}

/// The random numbers of one run.
#[derive(Debug, Clone)]
pub struct Draws {
    counter: u64,
}

impl Draws {
    /// The sequence of a run.
    #[must_use]
    pub fn new(seed: u64, run: u64) -> Self {
        Self { counter: mix(seed.wrapping_add(run.wrapping_add(1).wrapping_mul(STEP))) }
    }

    /// The next 64 random bits.
    pub fn bits(&mut self) -> u64 {
        self.counter = self.counter.wrapping_add(STEP);
        mix(self.counter)
    }

    /// The next number between 0 and 1. Both ends are excluded.
    pub fn number(&mut self) -> f64 {
        // 32 and 20 bits fit into a number exactly, and one half is added.
        let bits = self.bits();
        let high = u32::try_from(bits >> 32).unwrap_or(0);
        let low = u32::try_from((bits >> 12) & 0xf_ffff).unwrap_or(0);
        let whole = f64::from(high) * 2.0_f64.powi(20) + f64::from(low) + 0.5;
        whole / 2.0_f64.powi(52)
    }

    /// A value with a distribution. Takes one number.
    pub fn value(&mut self, distribution: &Distribution) -> f64 {
        distribution.quantile(self.number())
    }
}

/// The shape of a distribution.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Uniform,
    /// Mean and standard deviation.
    Normal(f64, f64),
    /// Mean and standard deviation of the logarithm.
    LogNormal(f64, f64),
}

/// How a random parameter is distributed. Values are in SI units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Distribution {
    shape: Shape,
    lower: f64,
    upper: f64,
}

impl Distribution {
    /// Every value between two bounds is equally likely.
    #[must_use]
    pub fn uniform(lower: f64, upper: f64) -> Self {
        Self { shape: Shape::Uniform, lower, upper }
    }

    /// A normal distribution.
    #[must_use]
    pub fn normal(mean: f64, deviation: f64) -> Self {
        let (lower, upper) = (f64::NEG_INFINITY, f64::INFINITY);
        Self { shape: Shape::Normal(mean, deviation), lower, upper }
    }

    /// A distribution of positive values whose natural logarithm is normal.
    /// Half of the values are below `median`, and `deviation` is the standard
    /// deviation of the logarithm: about the relative spread if it is small.
    #[must_use]
    pub fn log_normal(median: f64, deviation: f64) -> Self {
        let shape = Shape::LogNormal(median.ln(), deviation);
        Self { shape, lower: 0.0, upper: f64::INFINITY }
    }

    /// The same distribution without the values outside two bounds.
    #[must_use]
    pub fn within(self, lower: f64, upper: f64) -> Self {
        // A bound that is not a number must not be ignored.
        let larger = |a: f64, b: f64| if a >= b { a } else { b };
        let smaller = |a: f64, b: f64| if a <= b { a } else { b };
        Self { lower: larger(self.lower, lower), upper: smaller(self.upper, upper), ..self }
    }

    /// The range in terms of the standard normal distribution.
    fn range(&self) -> (f64, f64) {
        match self.shape {
            Shape::Uniform => (self.lower, self.upper),
            Shape::Normal(mean, deviation) => {
                ((self.lower - mean) / deviation, (self.upper - mean) / deviation)
            }
            Shape::LogNormal(mean, deviation) => {
                ((self.lower.ln() - mean) / deviation, (self.upper.ln() - mean) / deviation)
            }
        }
    }

    pub(crate) fn check(&self, name: &str) -> Result<(), Diagnostic> {
        let ordered = self.lower <= self.upper;
        let text = match self.shape {
            Shape::Uniform if !(self.lower.is_finite() && self.upper.is_finite() && ordered) => {
                "needs a lower and an upper bound"
            }
            Shape::Normal(mean, deviation) | Shape::LogNormal(mean, deviation)
                if !(mean.is_finite() && deviation.is_finite() && deviation > 0.0) =>
            {
                "needs a finite centre, which is positive for a log-normal one, and a positive \
                 deviation"
            }
            _ if !ordered => "has bounds that exclude every value",
            Shape::Normal(..) | Shape::LogNormal(..) if self.mass() <= 0.0 => {
                "is practically never within its bounds"
            }
            _ => return Ok(()),
        };
        Err(error(format!("the distribution of `{name}` {text}")))
    }

    /// The probability of the range before it was cut, on the side of the
    /// distribution where it can be told exactly.
    fn mass(&self) -> f64 {
        let (low, high) = mirrored(self.range()).0;
        if low == high { 1.0 } else { normal::below(high) - normal::below(low) }
    }

    /// The value that a part of all values is below.
    fn quantile(&self, part: f64) -> f64 {
        let value = match self.shape {
            // The difference of both could be too large.
            Shape::Uniform => self.lower * (1.0 - part) + self.upper * part,
            Shape::Normal(mean, deviation) => mean + deviation * self.standard(part),
            Shape::LogNormal(mean, deviation) => (mean + deviation * self.standard(part)).exp(),
        };
        value.max(self.lower).min(self.upper)
    }

    /// The same for the standard normal distribution within the range.
    fn standard(&self, part: f64) -> f64 {
        let ((low, high), is_mirrored) = mirrored(self.range());
        let part = if is_mirrored { 1.0 - part } else { part };
        let (from, to) = (normal::below(low), normal::below(high));
        let value = normal::quantile(from + part * (to - from));
        if is_mirrored { -value } else { value }
    }
}

/// Turns a range above zero around, because probabilities close to one have no
/// digits left for their distance from it.
fn mirrored((low, high): (f64, f64)) -> ((f64, f64), bool) {
    if low > 0.0 { ((-high, -low), true) } else { ((low, high), false) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_reproducible_and_spread() {
        let mut first = Draws::new(7, 3);
        let list: Vec<f64> = (0..1000).map(|_| first.number()).collect();
        let mut again = Draws::new(7, 3);
        assert!(list.iter().all(|value| *value == again.number()));
        assert!(list.iter().all(|value| 0.0 < *value && *value < 1.0));
        assert_ne!(Draws::new(7, 4).bits(), Draws::new(7, 3).bits());
        assert_ne!(Draws::new(8, 3).bits(), Draws::new(7, 3).bits());
        let below = list.iter().filter(|value| **value < 0.25).count();
        assert!((200..300).contains(&below), "{below}");
        // The published sequence of SplitMix64 for a counter of zero.
        let mut plain = Draws { counter: 0 };
        assert_eq!(plain.bits(), 0xe220_a839_7b1d_cdaf);
    }

    #[test]
    fn distributions_have_the_right_centre_and_width() {
        let collect = |distribution: Distribution| -> Vec<f64> {
            (0..20_000).map(|run| Draws::new(1, run).value(&distribution)).collect()
        };
        let mean = |list: &[f64]| list.iter().sum::<f64>() / 20_000.0;
        let spread = |list: &[f64]| {
            let centre = mean(list);
            (list.iter().map(|x| (x - centre).powi(2)).sum::<f64>() / 20_000.0).sqrt()
        };
        let list = collect(Distribution::normal(5.0, 2.0));
        assert!((mean(&list) - 5.0).abs() < 0.05 && (spread(&list) - 2.0).abs() < 0.05);
        let list = collect(Distribution::uniform(1.0, 3.0));
        assert!((mean(&list) - 2.0).abs() < 0.02 && (spread(&list) - 0.577).abs() < 0.02);
        let list = collect(Distribution::log_normal(100.0, 0.5));
        let logs: Vec<f64> = list.iter().map(|x| x.ln()).collect();
        assert!((mean(&logs) - 100.0_f64.ln()).abs() < 0.02 && (spread(&logs) - 0.5).abs() < 0.02);

        // The mean of a normal distribution cut at one and two deviations.
        let list = collect(Distribution::normal(0.0, 1.0).within(1.0, 2.0));
        assert!(list.iter().all(|x| (1.0..=2.0).contains(x)));
        assert!((mean(&list) - 1.383_2).abs() < 0.01, "{}", mean(&list));
        // Far out in the tail.
        let list = collect(Distribution::normal(0.0, 1.0).within(20.0, 30.0));
        assert!(list.iter().all(|x| (20.0..=20.6).contains(x)));
        assert!(spread(&list) > 0.03);
    }

    #[test]
    fn impossible_distributions_are_refused() {
        let check = |distribution: Distribution| distribution.check("r").is_err();
        assert!(check(Distribution::uniform(1.0, 0.0)));
        assert!(check(Distribution::uniform(0.0, f64::INFINITY)));
        assert!(check(Distribution::normal(0.0, 0.0)));
        assert!(check(Distribution::normal(f64::NAN, 1.0)));
        assert!(check(Distribution::log_normal(-1.0, 1.0)));
        assert!(check(Distribution::normal(0.0, 1.0).within(2.0, 1.0)));
        assert!(check(Distribution::normal(0.0, 1.0).within(f64::NAN, 1.0)));
        assert!(check(Distribution::normal(0.0, 1.0).within(1e3, 1e4)));
        assert!(!check(Distribution::normal(0.0, 1.0).within(2.0, 2.0)));
        assert!(!check(Distribution::log_normal(10.0, 0.1).within(5.0, 20.0)));
        assert!(!check(Distribution::uniform(1.0, 1.0)));
    }
}
