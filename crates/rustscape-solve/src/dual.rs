//! Numbers that carry their slope in one direction.

use rustscape_ir::{BinaryOp, Number, UnaryOp};

/// A value and how fast it changes when everything it depends on moves in a
/// chosen direction.
///
/// The rules are those of [`Graph::differentiate`](rustscape_ir::Graph).
/// Something that does not change has no slope, whatever the slope of the
/// function applied to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Dual {
    pub value: f64,
    pub slope: f64,
}

/// A product in which nothing times infinity is nothing.
fn times(slope: f64, factor: f64) -> f64 {
    if slope == 0.0 { 0.0 } else { slope * factor }
}

/// The derivative of a function of one value `a`, whose result is `value`.
fn outer(op: UnaryOp, a: f64, value: f64) -> f64 {
    match op {
        UnaryOp::Quiet => 1.0,
        UnaryOp::Negate => -1.0,
        UnaryOp::Not | UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil => 0.0,
        UnaryOp::Abs => a.unary(UnaryOp::Sign),
        UnaryOp::Sqrt => 0.5 / value,
        UnaryOp::Exp => value,
        UnaryOp::Ln => a.recip(),
        UnaryOp::Log10 => std::f64::consts::LOG10_E / a,
        UnaryOp::Sin => a.unary(UnaryOp::Cos),
        UnaryOp::Cos => -a.unary(UnaryOp::Sin),
        UnaryOp::Tan => 1.0 + value * value,
        UnaryOp::Tanh => 1.0 - value * value,
        UnaryOp::Erf => std::f64::consts::FRAC_2_SQRT_PI * (-a * a).unary(UnaryOp::Exp),
        UnaryOp::Erfc => -std::f64::consts::FRAC_2_SQRT_PI * (-a * a).unary(UnaryOp::Exp),
        UnaryOp::Sinh => a.unary(UnaryOp::Cosh),
        UnaryOp::Cosh => a.unary(UnaryOp::Sinh),
        UnaryOp::Atan => (1.0 + a * a).recip(),
        UnaryOp::Atanh => (1.0 - a * a).recip(),
        UnaryOp::Asin => (1.0 - a * a).sqrt().recip(),
        UnaryOp::Acos => -(1.0 - a * a).sqrt().recip(),
        UnaryOp::Asinh => (a * a + 1.0).sqrt().recip(),
        UnaryOp::Acosh => (a * a - 1.0).sqrt().recip(),
    }
}

impl Number for Dual {
    fn from_f64(value: f64) -> Self {
        Self { value, slope: 0.0 }
    }

    fn real(self) -> f64 {
        self.value
    }

    fn unary(self, op: UnaryOp) -> Self {
        let value = self.value.unary(op);
        let slope = if self.slope == 0.0 { 0.0 } else { outer(op, self.value, value) * self.slope };
        Self { value, slope }
    }

    fn binary(self, op: BinaryOp, other: Self) -> Self {
        let (a, da, b, db) = (self.value, self.slope, other.value, other.slope);
        let value = a.binary(op, b);
        if da == 0.0 && db == 0.0 {
            return Self::from_f64(value);
        }
        let slope = match op {
            BinaryOp::Add => da + db,
            BinaryOp::Subtract => da - db,
            BinaryOp::Multiply => times(da, b) + times(db, a),
            BinaryOp::Divide => (da - times(db, value)) / b,
            BinaryOp::Power => {
                // The slope of `a^0` is zero even at `a = 0`.
                let from_base = if da == 0.0 || (b == 0.0 && db == 0.0) {
                    0.0
                } else {
                    da * b * a.binary(BinaryOp::Power, b - 1.0)
                };
                from_base + if db == 0.0 { 0.0 } else { db * value * a.unary(UnaryOp::Ln) }
            }
            BinaryOp::Atan2 => (times(da, b) - times(db, a)) / (a * a + b * b),
            BinaryOp::Minimum => {
                if a <= b {
                    da
                } else {
                    db
                }
            }
            BinaryOp::Maximum => {
                if a < b {
                    db
                } else {
                    da
                }
            }
            BinaryOp::Modulo if b == 0.0 => da,
            BinaryOp::Modulo => da - times(db, (a / b).floor()),
            _ => 0.0,
        };
        Self { value, slope }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_match_differences() {
        use BinaryOp::{Add, Atan2, Divide, Maximum, Minimum, Modulo, Multiply, Power, Subtract};
        let step = 1e-6;
        let unary = [
            UnaryOp::Quiet,
            UnaryOp::Negate,
            UnaryOp::Abs,
            UnaryOp::Sqrt,
            UnaryOp::Exp,
            UnaryOp::Ln,
            UnaryOp::Log10,
            UnaryOp::Sin,
            UnaryOp::Cos,
            UnaryOp::Tan,
            UnaryOp::Asin,
            UnaryOp::Acos,
            UnaryOp::Atan,
            UnaryOp::Sinh,
            UnaryOp::Cosh,
            UnaryOp::Tanh,
            UnaryOp::Erf,
            UnaryOp::Erfc,
            UnaryOp::Asinh,
            UnaryOp::Atanh,
            UnaryOp::Sign,
            UnaryOp::Floor,
            UnaryOp::Ceil,
            UnaryOp::Not,
        ];
        for (op, at) in unary.map(|op| (op, 0.4)).into_iter().chain([(UnaryOp::Acosh, 1.7)]) {
            let slope = Dual { value: at, slope: 2.0 }.unary(op).slope;
            let wanted = ((at + step).unary(op) - (at - step).unary(op)) / step;
            assert!(
                (slope - wanted).abs() < 1e-8 * (1.0 + wanted.abs()),
                "{op:?}: {slope} {wanted}"
            );
        }
        for op in [Add, Subtract, Multiply, Divide, Power, Atan2, Minimum, Maximum, Modulo] {
            for (a, b) in [(1.3, 0.4), (0.4, 1.3), (1.3, -0.4), (-1.3, 0.4)] {
                if op == Power && a < 0.0 {
                    continue;
                }
                let slope =
                    Dual { value: a, slope: 1.0 }.binary(op, Dual { value: b, slope: -2.0 }).slope;
                let at = |t: f64| (a + t).binary(op, b - 2.0 * t);
                let wanted = (at(step) - at(-step)) / (2.0 * step);
                assert!((slope - wanted).abs() < 1e-8 * (1.0 + wanted.abs()), "{op:?}");
            }
        }
    }

    #[test]
    fn what_does_not_change_has_no_slope() {
        let zero = Dual::from_f64(0.0);
        assert_eq!(zero.unary(UnaryOp::Sqrt).slope, 0.0);
        assert_eq!(zero.binary(BinaryOp::Power, Dual::from_f64(0.5)).slope, 0.0);
        let moving = Dual { value: 0.0, slope: 1.0 };
        assert_eq!(moving.binary(BinaryOp::Power, zero).slope, 0.0);
        assert_eq!(moving.binary(BinaryOp::Power, Dual::from_f64(1.0)).slope, 1.0);
    }
}
