//! Complex numbers for steady states, which the tests calculate on their own.

use std::ops::{Add, Div, Mul, Neg, Sub};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Complex(pub f64, pub f64);

impl Complex {
    pub fn polar(size: f64, angle: f64) -> Self {
        Self(size * angle.cos(), size * angle.sin())
    }

    pub fn size(self) -> f64 {
        self.0.hypot(self.1)
    }

    pub fn angle(self) -> f64 {
        self.1.atan2(self.0)
    }

    pub fn conjugate(self) -> Self {
        Self(self.0, -self.1)
    }

    /// Two impedances side by side.
    pub fn beside(self, other: Self) -> Self {
        self * other / (self + other)
    }

    /// Value of `size sin(phase + angle)`.
    pub fn at(self, phase: f64) -> f64 {
        self.size() * (phase + self.angle()).sin()
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self(self.0 - other.0, self.1 - other.1)
    }
}

impl Neg for Complex {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0, -self.1)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, other: Self) -> Self {
        Self(self.0 * other.0 - self.1 * other.1, self.0 * other.1 + self.1 * other.0)
    }
}

impl Div for Complex {
    type Output = Self;
    fn div(self, other: Self) -> Self {
        let square = other.0 * other.0 + other.1 * other.1;
        let product = self * other.conjugate();
        Self(product.0 / square, product.1 / square)
    }
}
