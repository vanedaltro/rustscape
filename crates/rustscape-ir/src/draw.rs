//! Random numbers that are the same on every computer.
//!
//! The generator is the one that IEEE Std 1364 prescribes for its random
//! functions, so that a model draws the same numbers in every simulator that
//! follows the standard. Only operations that every processor rounds alike are
//! used; logarithms and exponentials are computed here for the same reason.

use serde::{Deserialize, Serialize};

/// A distribution of random numbers with its arguments after the seed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Law {
    /// A whole number with 32 bits and a sign. No arguments.
    Integer,
    /// Between a start and an end.
    Uniform,
    /// With a mean and a standard deviation.
    Normal,
    /// With a mean.
    Exponential,
    /// Whole numbers with a mean.
    Poisson,
    /// With a number of degrees of freedom.
    ChiSquare,
    /// Student's distribution, with a number of degrees of freedom.
    Student,
    /// With a number of stages and a mean.
    Erlang,
}

/// One result of drawing a random number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Draw {
    /// The distribution.
    pub law: Law,
    /// Whether this is the seed for the next draw instead of the number.
    pub seed: bool,
}

impl Draw {
    /// The result for a seed followed by the arguments.
    #[must_use]
    pub fn evaluate(self, operands: &[f64]) -> f64 {
        let Some((seed, arguments)) = operands.split_first() else { return f64::NAN };
        let (value, next) = self.law.draw(*seed, arguments);
        if self.seed { next } else { value }
    }
}

/// The largest number of stages, degrees of freedom or expected events. More would only take
/// long.
pub(crate) const MOST: f64 = 1e6;

impl Law {
    /// How many arguments follow the seed.
    #[must_use]
    pub fn arguments(self) -> usize {
        match self {
            Self::Integer => 0,
            Self::Exponential | Self::Poisson | Self::ChiSquare | Self::Student => 1,
            Self::Uniform | Self::Normal | Self::Erlang => 2,
        }
    }

    /// Draws a number. Returns it with the seed for the next one. Arguments
    /// without a meaning give a result that is not a number.
    #[must_use]
    pub fn draw(self, seed: f64, arguments: &[f64]) -> (f64, f64) {
        #[allow(clippy::cast_possible_truncation)]
        let mut source = Source(seed.round() as i32);
        let get = |index: usize| arguments.get(index).copied().unwrap_or(f64::NAN);
        let (a, b) = (get(0), get(1));
        let sensible = |x: f64| x > 0.0 && x <= MOST;
        let value = match self {
            Self::Integer => source.integer(),
            Self::Uniform if a < b => source.uniform(a, b),
            Self::Normal => source.normal() * b + a,
            Self::Exponential if a > 0.0 => source.exponential(a),
            Self::Poisson if sensible(a) => source.poisson(a),
            Self::ChiSquare if sensible(a) => source.chi_square(a),
            Self::Student if sensible(a) => {
                let spread = (source.chi_square(a) / a).sqrt();
                source.normal() / spread
            }
            Self::Erlang if sensible(a) && b > 0.0 => source.erlang(a, b),
            _ => f64::NAN,
        };
        (value, f64::from(source.0))
    }
}

/// The state of the generator.
struct Source(i32);

impl Source {
    /// The next number between `start` and `end`.
    fn uniform(&mut self, start: f64, end: f64) -> f64 {
        let seed = if self.0 == 0 { 259_341_593 } else { self.0.cast_unsigned() };
        let seed = seed.wrapping_mul(69_069).wrapping_add(1);
        self.0 = seed.cast_signed();
        // The upper 23 bits make a number from one to two, moved up a little
        // so that the lowest result is not the start itself.
        let step = f64::EPSILON * f64::from(1_u32 << 29);
        let raised = 1.0 + f64::from(seed >> 9) * step;
        let raised = raised + raised * step;
        (end - start) * (raised - 1.0) + start
    }

    fn integer(&mut self) -> f64 {
        let (low, high) = (f64::from(i32::MIN), f64::from(i32::MAX));
        let part = (self.uniform(low, high) - low) / (high - low);
        let value = part * (high - low + 1.0) + low;
        if value >= 0.0 { value.trunc() } else { (value - 1.0).trunc() }
    }

    /// The polar method for a mean of zero and a deviation of one.
    fn normal(&mut self) -> f64 {
        loop {
            let (a, b) = (self.uniform(-1.0, 1.0), self.uniform(-1.0, 1.0));
            let square = a * a + b * b;
            if square < 1.0 && square != 0.0 {
                return a * (-2.0 * logarithm(square) / square).sqrt();
            }
        }
    }

    fn exponential(&mut self, mean: f64) -> f64 {
        let part = self.uniform(0.0, 1.0);
        if part == 0.0 { 0.0 } else { -logarithm(part) * mean }
    }

    fn poisson(&mut self, mean: f64) -> f64 {
        let limit = exponential(-mean);
        let mut count = 0.0;
        let mut product = self.uniform(0.0, 1.0);
        while limit < product {
            count += 1.0;
            product *= self.uniform(0.0, 1.0);
        }
        count
    }

    fn chi_square(&mut self, freedom: f64) -> f64 {
        let freedom = freedom.trunc();
        let mut sum = 0.0;
        if freedom % 2.0 != 0.0 {
            sum = self.normal().powi(2);
        }
        let mut k = 2.0;
        while k <= freedom {
            sum += 2.0 * self.exponential(1.0);
            k += 2.0;
        }
        sum
    }

    fn erlang(&mut self, stages: f64, mean: f64) -> f64 {
        let (mut product, mut k) = (1.0, 1.0);
        while k <= stages {
            product *= self.uniform(0.0, 1.0);
            k += 1.0;
        }
        -mean * logarithm(product) / stages
    }
}

/// The natural logarithm of a positive number.
fn logarithm(x: f64) -> f64 {
    if x < f64::MIN_POSITIVE {
        // Zero, or a number with fewer digits.
        return if x == 0.0 {
            f64::NEG_INFINITY
        } else {
            logarithm(x * 2.0_f64.powi(54)) - 54.0 * std::f64::consts::LN_2
        };
    }
    let bits = x.to_bits();
    let mut exponent = f64::from(u32::try_from(bits >> 52).unwrap_or(0)) - 1023.0;
    let mut part = f64::from_bits(bits & 0x000f_ffff_ffff_ffff | 0x3ff0_0000_0000_0000);
    if part > std::f64::consts::SQRT_2 {
        part /= 2.0;
        exponent += 1.0;
    }
    // ln(m) = 2 artanh((m - 1) / (m + 1))
    let ratio = (part - 1.0) / (part + 1.0);
    let square = ratio * ratio;
    let mut sum = 0.0;
    for k in (0..14_u32).rev() {
        sum = sum * square + 1.0 / f64::from(2 * k + 1);
    }
    exponent * std::f64::consts::LN_2 + 2.0 * ratio * sum
}

/// The exponential function.
fn exponential(x: f64) -> f64 {
    if x < -745.2 {
        return 0.0;
    }
    // Halving keeps the powers of two in range.
    let whole = (x / 2.0 / std::f64::consts::LN_2).round();
    let rest = x / 2.0 - whole * std::f64::consts::LN_2;
    let mut sum = 1.0;
    for k in (1..20_u32).rev() {
        sum = 1.0 + sum * rest / f64::from(k);
    }
    #[allow(clippy::cast_possible_truncation)]
    let half = sum * 2.0_f64.powi(whole as i32);
    half * half
}

#[cfg(test)]
mod tests {
    use super::{Law, exponential, logarithm};

    /// What simulators that follow the standard are known to print for the
    /// first calls of the integer function with a seed of zero.
    #[test]
    fn draws_the_well_known_numbers() {
        let known: [u32; 10] = [
            0x1215_3524,
            0xc089_5e81,
            0x8484_d609,
            0xb1f0_5663,
            0x06b9_7b0d,
            0x46df_998d,
            0xb2c2_8465,
            0x8937_5212,
            0x00f3_e301,
            0x06d7_cd0d,
        ];
        let mut seed = 0.0;
        for expected in known {
            let (value, next) = Law::Integer.draw(seed, &[]);
            assert_eq!(value.to_bits(), f64::from(expected.cast_signed()).to_bits());
            seed = next;
        }
    }

    #[test]
    fn own_functions_agree_with_the_library() {
        for k in 1..400 {
            let x = 1.07_f64.powi(k - 200);
            assert!((logarithm(x) - x.ln()).abs() <= 1e-15 * x.ln().abs().max(1.0), "ln {x}");
            let y = -f64::from(k) * 1.7;
            assert!((exponential(y) / y.exp() - 1.0).abs() < 1e-13, "exp {y}");
        }
        assert_eq!(exponential(0.0).to_bits(), 1.0_f64.to_bits());
        assert!(exponential(-1e9).abs() < f64::MIN_POSITIVE);
        assert!((logarithm(1e-310) - 1e-310_f64.ln()).abs() < 1e-11);
    }

    /// Means and variances of many draws, against those of the distributions.
    #[test]
    fn distributions_have_their_moments() {
        let cases: [(Law, &[f64], f64, f64); 7] = [
            (Law::Uniform, &[2.0, 5.0], 3.5, 0.75),
            (Law::Normal, &[1.0, 2.0], 1.0, 4.0),
            (Law::Exponential, &[3.0], 3.0, 9.0),
            (Law::Poisson, &[4.0], 4.0, 4.0),
            (Law::ChiSquare, &[5.0], 5.0, 10.0),
            (Law::Student, &[10.0], 0.0, 1.25),
            (Law::Erlang, &[3.0, 6.0], 6.0, 12.0),
        ];
        for (law, arguments, mean, variance) in cases {
            let (count, mut seed) = (40_000_i32, 1.0);
            let (mut sum, mut squares) = (0.0, 0.0);
            for _ in 0..count {
                let (value, next) = law.draw(seed, arguments);
                seed = next;
                sum += value - mean;
                squares += (value - mean).powi(2);
            }
            let count = f64::from(count);
            // Five standard errors.
            let allowed = 5.0 * (variance / count).sqrt();
            assert!((sum / count).abs() < allowed, "{law:?}: mean off by {}", sum / count);
            assert!(
                (squares / count / variance - 1.0).abs() < 0.08,
                "{law:?}: {}",
                squares / count
            );
        }
    }

    #[test]
    fn wrong_arguments_give_no_number() {
        for (law, arguments) in [
            (Law::Uniform, vec![1.0, 1.0]),
            (Law::Exponential, vec![-1.0]),
            (Law::Poisson, vec![f64::NAN]),
            (Law::ChiSquare, vec![0.0]),
            (Law::Student, vec![f64::INFINITY]),
            (Law::Erlang, vec![1e300, 1.0]),
            (Law::Normal, vec![]),
        ] {
            assert!(law.draw(f64::NAN, &arguments).0.is_nan(), "{law:?}");
        }
    }
}
