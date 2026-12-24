//! Numbers that carry their derivatives by two variables.

use std::ops::{Add, Mul, Sub};

/// A value with its first and second derivatives by the reduced density `d` and
/// the reduced inverse temperature `t`.
#[derive(Debug, Clone, Copy)]
pub struct Jet {
    pub value: f64,
    pub d: f64,
    pub t: f64,
    pub dd: f64,
    pub dt: f64,
    pub tt: f64,
}

impl Jet {
    pub const fn constant(value: f64) -> Self {
        Self { value, d: 0.0, t: 0.0, dd: 0.0, dt: 0.0, tt: 0.0 }
    }

    pub const fn density(value: f64) -> Self {
        Self { d: 1.0, ..Self::constant(value) }
    }

    pub const fn temperature(value: f64) -> Self {
        Self { t: 1.0, ..Self::constant(value) }
    }

    /// A function with this value, slope and curvature at the value of `self`.
    fn chain(self, value: f64, slope: f64, curvature: f64) -> Self {
        Self {
            value,
            d: slope * self.d,
            t: slope * self.t,
            dd: slope * self.dd + curvature * self.d * self.d,
            dt: slope * self.dt + curvature * self.d * self.t,
            tt: slope * self.tt + curvature * self.t * self.t,
        }
    }

    pub fn exp(self) -> Self {
        let value = self.value.exp();
        self.chain(value, value, value)
    }

    pub fn ln(self) -> Self {
        let inverse = self.value.recip();
        self.chain(self.value.ln(), inverse, -inverse * inverse)
    }

    pub fn power(self, exponent: f64) -> Self {
        if exponent == 0.0 {
            return Self::constant(1.0);
        }
        let x = self.value;
        // The first two powers keep their derivatives at zero.
        let slope = if exponent == 1.0 { 1.0 } else { exponent * x.powf(exponent - 1.0) };
        let curvature = if exponent == 1.0 {
            0.0
        } else {
            exponent * (exponent - 1.0) * x.powf(exponent - 2.0)
        };
        self.chain(x.powf(exponent), slope, curvature)
    }
}

impl Add for Jet {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            value: self.value + other.value,
            d: self.d + other.d,
            t: self.t + other.t,
            dd: self.dd + other.dd,
            dt: self.dt + other.dt,
            tt: self.tt + other.tt,
        }
    }
}

impl Add<f64> for Jet {
    type Output = Self;

    fn add(self, other: f64) -> Self {
        Self { value: self.value + other, ..self }
    }
}

impl Sub for Jet {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        self + other * -1.0
    }
}

impl Mul for Jet {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        let (a, b) = (self, other);
        Self {
            value: a.value * b.value,
            d: a.d * b.value + a.value * b.d,
            t: a.t * b.value + a.value * b.t,
            dd: a.dd * b.value + 2.0 * a.d * b.d + a.value * b.dd,
            dt: a.dt * b.value + a.d * b.t + a.t * b.d + a.value * b.dt,
            tt: a.tt * b.value + 2.0 * a.t * b.t + a.value * b.tt,
        }
    }
}

impl Mul<f64> for Jet {
    type Output = Self;

    fn mul(self, other: f64) -> Self {
        self.chain(self.value * other, other, 0.0)
    }
}

/// The sum of some terms.
pub fn sum(terms: impl Iterator<Item = Jet>) -> Jet {
    terms.fold(Jet::constant(0.0), Add::add)
}
