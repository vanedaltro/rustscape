//! Real numbers with twice the usual precision.
//!
//! A number is the sum of two floating-point numbers that do not overlap, which
//! gives about 32 digits. The error-free sums and products are those of Dekker
//! and Knuth. Time constants of one system often differ by many orders of
//! magnitude, and the usual 16 digits lose the small poles next to the large
//! ones.

use std::cmp::Ordering;
use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// What the eigenvalue solver needs from a number.
pub(crate) trait Real:
    Copy
    + Debug
    + PartialOrd
    + From<f64>
    + Neg<Output = Self>
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
{
    /// The relative spacing of numbers.
    const EPSILON: f64;

    fn to_f64(self) -> f64;

    fn sqrt(self) -> Self;

    fn abs(self) -> Self {
        if self < Self::from(0.0) { -self } else { self }
    }

    fn is_zero(self) -> bool {
        self == Self::from(0.0)
    }
}

impl Real for f64 {
    const EPSILON: f64 = f64::EPSILON;

    fn to_f64(self) -> f64 {
        self
    }

    fn sqrt(self) -> Self {
        self.sqrt()
    }
}

/// The sum of a number and a much smaller one.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct Double {
    high: f64,
    low: f64,
}

/// The sum of two numbers and its rounding error.
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let sum = a + b;
    let part = sum - a;
    (sum, (a - (sum - part)) + (b - part))
}

/// Like [`two_sum`] if `a` is not smaller than `b`.
fn quick_sum(a: f64, b: f64) -> Double {
    let high = a + b;
    Double { high, low: b - (high - a) }
}

/// The product of two numbers and its rounding error.
fn two_product(a: f64, b: f64) -> (f64, f64) {
    let product = a * b;
    (product, a.mul_add(b, -product))
}

impl From<f64> for Double {
    fn from(value: f64) -> Self {
        Self { high: value, low: 0.0 }
    }
}

impl Neg for Double {
    type Output = Self;

    fn neg(self) -> Self {
        Self { high: -self.high, low: -self.low }
    }
}

impl Add for Double {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        let (high, error) = two_sum(self.high, other.high);
        let (low, rest) = two_sum(self.low, other.low);
        let sum = quick_sum(high, error + low);
        quick_sum(sum.high, sum.low + rest)
    }
}

impl Sub for Double {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + -other
    }
}

impl Mul for Double {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let (high, error) = two_product(self.high, other.high);
        quick_sum(high, error + (self.high * other.low + self.low * other.high))
    }
}

impl Div for Double {
    type Output = Self;

    fn div(self, other: Self) -> Self {
        let first = self.high / other.high;
        if !first.is_finite() {
            return Self::from(first);
        }
        let rest = self - other * Self::from(first);
        let second = rest.high / other.high;
        let rest = rest - other * Self::from(second);
        let third = rest.high / other.high;
        quick_sum(first, second) + Self::from(third)
    }
}

impl PartialOrd for Double {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match self.high.partial_cmp(&other.high) {
            Some(Ordering::Equal) => self.low.partial_cmp(&other.low),
            order => order,
        }
    }
}

impl Real for Double {
    const EPSILON: f64 = 2.5e-32;

    fn to_f64(self) -> f64 {
        self.high
    }

    fn sqrt(self) -> Self {
        if self.high <= 0.0 {
            return Self::from(self.high.sqrt());
        }
        // One step of Newton's method doubles the number of digits.
        let root = Self::from(self.high.sqrt());
        root + (self - root * root) / (root + root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_beyond_the_usual_ones_are_kept() {
        let one = Double::from(1.0);
        let tiny = Double::from(1e-25);
        assert_eq!((one + tiny - one).to_f64(), 1e-25);
        let third = one / Double::from(3.0);
        let error = third * Double::from(3.0) - one;
        assert!(error.to_f64().abs() < 1e-31, "{error:?}");
        let root = Double::from(2.0).sqrt();
        let error = root * root - Double::from(2.0);
        assert!(error.to_f64().abs() < 1e-31, "{error:?}");
        assert!(-tiny < Double::from(0.0) && one + tiny > one);
        assert_eq!((-one).abs(), one);
    }
}
