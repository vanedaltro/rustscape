//! Numbers that know how fast they change.

use std::ops::{Add, Div, Mul, Neg, Sub};

use crate::math::Scalar;

/// A value with its first and second derivative by time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Jet(pub f64, pub f64, pub f64);

impl Jet {
    /// A function of this number, given its value and two derivatives.
    fn through(self, f: f64, slope: f64, bend: f64) -> Self {
        Self(f, slope * self.1, slope * self.2 + bend * self.1 * self.1)
    }
}

impl From<f64> for Jet {
    fn from(value: f64) -> Self {
        Self(value, 0.0, 0.0)
    }
}

impl Add for Jet {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}

impl Sub for Jet {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}

impl Neg for Jet {
    type Output = Self;
    fn neg(self) -> Self {
        Self(-self.0, -self.1, -self.2)
    }
}

impl Mul for Jet {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self(
            self.0 * b.0,
            self.1 * b.0 + self.0 * b.1,
            self.2 * b.0 + 2.0 * self.1 * b.1 + self.0 * b.2,
        )
    }
}

impl Div for Jet {
    type Output = Self;
    fn div(self, b: Self) -> Self {
        let r = b.0.recip();
        self * b.through(r, -r * r, 2.0 * r * r * r)
    }
}

impl Scalar for Jet {
    fn floor(self) -> Self {
        Self::from(self.0.floor())
    }
    fn known(&self) -> Option<f64> {
        Some(self.0)
    }
    fn sin(self) -> Self {
        let (sin, cos) = (Scalar::sin(self.0), Scalar::cos(self.0));
        self.through(sin, cos, -sin)
    }
    fn cos(self) -> Self {
        let (sin, cos) = (Scalar::sin(self.0), Scalar::cos(self.0));
        self.through(cos, -sin, -cos)
    }
    fn exp(self) -> Self {
        let own = Scalar::exp(self.0);
        self.through(own, own, own)
    }
    fn sqrt(self) -> Self {
        let root = self.0.sqrt();
        self.through(root, 0.5 / root, -0.25 / (root * self.0))
    }
    fn atan2(self, cosine: Self) -> Self {
        // d = (c s' - s c') / (c^2 + s^2), and the derivative of that.
        let (s, c) = (self, cosine);
        let size = s.0 * s.0 + c.0 * c.0;
        let top = c.0 * s.1 - s.0 * c.1;
        let slope = top / size;
        let bend =
            (c.0 * s.2 - s.0 * c.2) / size - top * 2.0 * (s.0 * s.1 + c.0 * c.1) / (size * size);
        Self(Scalar::atan2(s.0, c.0), slope, bend)
    }
    fn max(self, other: Self) -> Self {
        if self.0 >= other.0 { self } else { other }
    }
    fn min(self, other: Self) -> Self {
        if self.0 <= other.0 { self } else { other }
    }
    fn if_positive(self, yes: Self, no: Self) -> Self {
        if self.0 > 0.0 { yes } else { no }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compares with difference quotients of the same formula.
    #[test]
    fn derivatives_are_right() {
        fn formula<T: Scalar>(t: T) -> T {
            let a = t.clone().sin() * t.clone() + T::from(2.0);
            let b = (t.clone() * t.clone() + T::from(1.0)).sqrt();
            let angle = a.clone().atan2(b.clone().cos() - T::from(1.5));
            (a / b) * angle * (T::from(-0.3) * t.clone()).exp()
                - t.clone().max(T::from(0.0)) * t.min(T::from(5.0))
        }
        for t in [0.3, 0.9, 2.2] {
            let jet = formula(Jet(t, 1.0, 0.0));
            let h = 1e-4;
            let (left, middle, right) = (formula(t - h), formula(t), formula(t + h));
            assert_eq!(jet.0, middle);
            assert!((jet.1 - (right - left) / (2.0 * h)).abs() < 1e-7);
            assert!((jet.2 - (right - 2.0 * middle + left) / (h * h)).abs() < 1e-6);
        }
    }
}
