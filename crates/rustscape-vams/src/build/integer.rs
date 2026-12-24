//! Whole numbers of 32 bits, and what else needs more than one operation.
//!
//! Entries of the graph are floating-point numbers, which hold whole numbers
//! up to 2^53 exactly. Every step here stays below that.

use rustscape_ir::{BinaryOp, UnaryOp};

use super::Lowering;
use super::number::{Num, Truth, WHOLE};
use crate::model::{BinaryOperator as B, MathFunction as M};
use crate::syntax::Place;

/// 2^32.
const TURN: f64 = 4_294_967_296.0;

/// 2^16.
const HALF: f64 = 65536.0;

const fn known(value: f64) -> Num {
    Num::Known(value)
}

/// Two to a power.
fn power_of_two(exponent: u32) -> f64 {
    2.0_f64.powi(exponent.cast_signed())
}

impl Lowering<'_> {
    fn limits(&self, value: Num) -> (f64, f64) {
        self.range(value).unwrap_or(WHOLE)
    }

    /// The number of 32 bits that is left of a larger whole number.
    fn wrap(&mut self, value: Num, (low, high): (f64, f64)) -> Num {
        if low >= WHOLE.0 && high <= WHOLE.1 {
            return self.limited(value, low, high);
        }
        let shifted = self.add(value, known(-WHOLE.0));
        let turns = self.divide(shifted, known(TURN));
        let turns = self.unary(UnaryOp::Floor, turns);
        let away = self.multiply(turns, known(TURN));
        let result = self.subtract(value, away);
        self.limited(result, WHOLE.0, WHOLE.1)
    }

    fn times(&mut self, a: Num, b: Num) -> Num {
        let ((a0, a1), (b0, b1)) = (self.limits(a), self.limits(b));
        let corners = [a0 * b0, a0 * b1, a1 * b0, a1 * b1];
        let low = corners.into_iter().fold(f64::INFINITY, f64::min);
        let high = corners.into_iter().fold(f64::NEG_INFINITY, f64::max);
        if low.abs().max(high.abs()) < 2.0_f64.powi(53) {
            let product = self.multiply(a, b);
            return self.wrap(product, (low, high));
        }
        // The upper and lower half of one factor.
        let upper = self.divide(a, known(HALF));
        let upper = self.unary(UnaryOp::Floor, upper);
        let rest = self.multiply(upper, known(HALF));
        let lower = self.subtract(a, rest);
        let first = self.multiply(upper, b);
        let first = self.modulo(first, HALF);
        let first = self.multiply(first, known(HALF));
        let second = self.multiply(lower, b);
        let sum = self.add(first, second);
        self.wrap(sum, (f64::NEG_INFINITY, f64::INFINITY))
    }

    /// The remainder with the sign of the divisor, for a known positive one.
    fn modulo(&mut self, a: Num, divisor: f64) -> Num {
        if self.range(a).is_some_and(|(low, high)| low >= 0.0 && high < divisor) {
            return a;
        }
        let turns = self.divide(a, known(divisor));
        let turns = self.unary(UnaryOp::Floor, turns);
        let away = self.multiply(turns, known(divisor));
        self.subtract(a, away)
    }

    /// The simulation ends with an error if a number is so far outside the
    /// whole numbers that not even dropping less than `rest` brings it there.
    pub(super) fn demand_whole(&mut self, value: Num, rest: f64, place: Place) {
        let above = self.compare(BinaryOp::Greater, value, known(WHOLE.0 - rest));
        let below = self.compare(BinaryOp::Less, value, known(WHOLE.1 + rest));
        let fits = self.and(above, below);
        self.demand(fits, "a number does not fit into a whole number of 32 bits", place);
    }

    /// Drops what stands after the point.
    pub(super) fn truncate(&mut self, a: Num) -> Num {
        let size = self.unary(UnaryOp::Abs, a);
        let whole = self.unary(UnaryOp::Floor, size);
        self.with_sign(whole, a)
    }

    /// A size with the sign of another number.
    fn with_sign(&mut self, size: Num, of: Num) -> Num {
        let negative = self.compare(BinaryOp::Less, of, known(0.0));
        let turned = self.unary(UnaryOp::Negate, size);
        self.select(negative, turned, size)
    }

    /// The nearest whole number, away from zero in the middle between two.
    pub(super) fn round(&mut self, a: Num) -> Num {
        let size = self.unary(UnaryOp::Abs, a);
        let whole = self.unary(UnaryOp::Floor, size);
        let rest = self.subtract(size, whole);
        let up = self.compare(BinaryOp::GreaterEqual, rest, known(0.5));
        let up = self.number(up);
        let whole = self.add(whole, up);
        let result = self.with_sign(whole, a);
        self.limited(result, WHOLE.0, WHOLE.1)
    }

    /// The bits of a whole number, as a number without a sign.
    fn unsigned(&mut self, a: Num) -> Num {
        if self.limits(a).0 >= 0.0 {
            return a;
        }
        let negative = self.compare(BinaryOp::Less, a, known(0.0));
        let turned = self.add(a, known(TURN));
        self.select(negative, turned, a)
    }

    /// The whole number with some bits.
    fn signed(&mut self, a: Num) -> Num {
        let large = self.compare(BinaryOp::GreaterEqual, a, known(-WHOLE.0));
        let turned = self.subtract(a, known(TURN));
        let result = self.select(large, turned, a);
        self.limited(result, WHOLE.0, WHOLE.1)
    }

    /// One bit of a number without a sign.
    fn bit(&mut self, a: Num, position: u32) -> Num {
        let shifted = self.divide(a, known(power_of_two(position)));
        let shifted = self.unary(UnaryOp::Floor, shifted);
        let half = self.divide(shifted, known(2.0));
        let half = self.unary(UnaryOp::Floor, half);
        let upper = self.multiply(half, known(2.0));
        self.subtract(shifted, upper)
    }

    /// Which bits two numbers have in common.
    fn common_bits(&mut self, a: Num, b: Num) -> Num {
        let most = |own: &Self, value| own.range(value).map_or(TURN, |(_, high)| high);
        let most = most(self, a).min(most(self, b));
        let mut sum = known(0.0);
        for position in 0..32 {
            if power_of_two(position) > most {
                break;
            }
            let right = self.bit(b, position);
            if right.known() == Some(0.0) {
                continue;
            }
            let left = self.bit(a, position);
            let both = self.multiply(left, right);
            let term = self.multiply(both, known(power_of_two(position)));
            sum = self.add(sum, term);
        }
        sum
    }

    /// The bits that a whole number has in common with a known one.
    fn mask(&mut self, a: Num, mask: f64) -> Num {
        let count = (mask + 1.0).log2();
        let common = if count.fract() == 0.0 {
            // The lowest bits are the same in a number with a sign.
            self.modulo(a, mask + 1.0)
        } else {
            let a = self.unsigned(a);
            self.common_bits(a, known(mask))
        };
        self.limited(common, 0.0, mask)
    }

    fn bits(&mut self, operator: B, a: Num, b: Num) -> Num {
        if operator == B::BitAnd {
            match (a.known(), b.known()) {
                (_, Some(mask)) if mask >= 0.0 => return self.mask(a, mask),
                (Some(mask), _) if mask >= 0.0 => return self.mask(b, mask),
                _ => {}
            }
        }
        let (a, b) = (self.unsigned(a), self.unsigned(b));
        // A known number comes second.
        let (a, b) = if a.known().is_some() { (b, a) } else { (a, b) };
        let common = self.common_bits(a, b);
        if operator == B::BitAnd {
            return self.signed(common);
        }
        let sum = self.add(a, b);
        let mut result = self.subtract(sum, common);
        if operator != B::BitOr {
            result = self.subtract(result, common);
        }
        if operator == B::BitXnor {
            result = self.subtract(known(TURN - 1.0), result);
        }
        self.signed(result)
    }

    fn shift_by(&mut self, left: bool, bits: Num, count: u32) -> Num {
        let factor = power_of_two(count);
        let result = if left {
            let kept = self.modulo(bits, TURN / factor);
            self.multiply(kept, known(factor))
        } else {
            let quotient = self.divide(bits, known(factor));
            self.unary(UnaryOp::Floor, quotient)
        };
        self.signed(result)
    }

    fn shift(&mut self, left: bool, a: Num, count: Num) -> Num {
        let bits = self.unsigned(a);
        let mut result = known(0.0);
        for k in 0..32 {
            let this = self.compare(BinaryOp::Equal, count, known(f64::from(k)));
            if this == Truth::Known(false) {
                continue;
            }
            let shifted = self.shift_by(left, bits, k);
            result = self.select(this, shifted, result);
        }
        self.limited(result, WHOLE.0, WHOLE.1)
    }

    fn quotient(&mut self, a: Num, b: Num) -> Num {
        let quotient = self.divide(a, b);
        let whole = self.truncate(quotient);
        let ((a0, a1), (b0, b1)) = (self.limits(a), self.limits(b));
        // Only the smallest number divided by -1 does not fit.
        let fits = a0 > WHOLE.0 || b0 > -1.0 || b1 < -1.0;
        let size = a0.abs().max(a1.abs());
        if fits {
            return self.limited(whole, -size, size);
        }
        self.wrap(whole, (WHOLE.0, -WHOLE.0))
    }

    /// A power of whole numbers by repeated squaring.
    fn power(&mut self, a: Num, b: Num) -> Num {
        let (low, high) = self.limits(b);
        let mut square = a;
        let mut result = known(1.0);
        for position in 0..31 {
            if power_of_two(position) > high {
                break;
            }
            let odd = self.bit(b, position);
            let odd = self.truth(odd);
            if odd != Truth::Known(false) {
                let product = self.times(result, square);
                result = self.select(odd, product, result);
            }
            square = self.times(square, square);
        }
        if low >= 0.0 {
            return self.limited(result, WHOLE.0, WHOLE.1);
        }
        // One divided by a power is zero except for 1 and -1.
        let half = self.divide(b, known(2.0));
        let whole = self.unary(UnaryOp::Floor, half);
        let even = self.compare(BinaryOp::Equal, half, whole);
        let sign = self.select(even, known(1.0), known(-1.0));
        let minus = self.compare(BinaryOp::Equal, a, known(-1.0));
        let small = self.select(minus, sign, known(0.0));
        let one = self.compare(BinaryOp::Equal, a, known(1.0));
        let small = self.select(one, known(1.0), small);
        let negative = self.compare(BinaryOp::Less, b, known(0.0));
        let result = self.select(negative, small, result);
        self.limited(result, WHOLE.0, WHOLE.1)
    }

    /// An operator on two whole numbers. A division by zero must have been
    /// excluded.
    pub(super) fn whole_binary(&mut self, operator: B, a: Num, b: Num) -> Num {
        let ((a0, a1), (b0, b1)) = (self.limits(a), self.limits(b));
        match operator {
            B::Add => {
                let sum = self.add(a, b);
                self.wrap(sum, (a0 + b0, a1 + b1))
            }
            B::Subtract => {
                let difference = self.subtract(a, b);
                self.wrap(difference, (a0 - b1, a1 - b0))
            }
            B::Multiply => self.times(a, b),
            B::Divide => self.quotient(a, b),
            B::Remainder => {
                let quotient = self.divide(a, b);
                let whole = self.truncate(quotient);
                let multiple = self.multiply(whole, b);
                let rest = self.subtract(a, multiple);
                let size = b0.abs().max(b1.abs());
                self.limited(rest, -size, size)
            }
            B::Power => self.power(a, b),
            B::BitAnd | B::BitOr | B::BitXor | B::BitXnor => self.bits(operator, a, b),
            B::ShiftLeft => self.shift(true, a, b),
            B::ShiftRight => self.shift(false, a, b),
            // Comparisons are handled elsewhere.
            _ => known(f64::NAN),
        }
    }

    pub(super) fn whole_negative(&mut self, a: Num) -> Num {
        let (low, high) = self.limits(a);
        let negative = self.unary(UnaryOp::Negate, a);
        self.wrap(negative, (-high, -low))
    }

    pub(super) fn whole_size(&mut self, a: Num) -> Num {
        let (low, high) = self.limits(a);
        if low >= 0.0 {
            return a;
        }
        let size = self.unary(UnaryOp::Abs, a);
        self.wrap(size, (0.0, low.abs().max(high.abs())))
    }

    pub(super) fn bit_not(&mut self, a: Num) -> Num {
        let (low, high) = self.limits(a);
        let result = self.subtract(known(-1.0), a);
        self.limited(result, -1.0 - high, -1.0 - low)
    }

    /// The number of bits that count up to a number.
    pub(super) fn count_bits(&mut self, a: Num) -> Num {
        let bits = self.unsigned(a);
        let mut sum = known(0.0);
        for position in 0..32 {
            let larger = self.compare(BinaryOp::Greater, bits, known(power_of_two(position)));
            let larger = self.number(larger);
            sum = self.add(sum, larger);
        }
        self.limited(sum, 0.0, 32.0)
    }

    /// An operator on two real numbers.
    pub(super) fn real_binary(&mut self, operator: B, a: Num, b: Num) -> Num {
        let op = match operator {
            B::Add => BinaryOp::Add,
            B::Subtract => BinaryOp::Subtract,
            B::Multiply => BinaryOp::Multiply,
            B::Divide => BinaryOp::Divide,
            B::Power => BinaryOp::Power,
            _ => {
                if let (Some(a), Some(b)) = (a.known(), b.known())
                    && b != 0.0
                {
                    return known(a % b);
                }
                // The remainder has the sign of the first number.
                let (left, right) = (self.unary(UnaryOp::Abs, a), self.unary(UnaryOp::Abs, b));
                let rest = self.binary(BinaryOp::Modulo, left, right);
                return self.with_sign(rest, a);
            }
        };
        self.binary(op, a, b)
    }

    /// A mathematical function of real numbers.
    pub(super) fn math(&mut self, function: M, x: Num, y: Num) -> Num {
        let op = match function {
            M::Ln => UnaryOp::Ln,
            M::Log => UnaryOp::Log10,
            M::Exp => UnaryOp::Exp,
            M::Sqrt => UnaryOp::Sqrt,
            M::Abs => UnaryOp::Abs,
            M::Floor => UnaryOp::Floor,
            M::Ceil => UnaryOp::Ceil,
            M::Sin => UnaryOp::Sin,
            M::Cos => UnaryOp::Cos,
            M::Tan => UnaryOp::Tan,
            M::Asin => UnaryOp::Asin,
            M::Acos => UnaryOp::Acos,
            M::Atan => UnaryOp::Atan,
            M::Sinh => UnaryOp::Sinh,
            M::Cosh => UnaryOp::Cosh,
            M::Tanh => UnaryOp::Tanh,
            M::Asinh => UnaryOp::Asinh,
            M::Acosh => UnaryOp::Acosh,
            M::Atanh => UnaryOp::Atanh,
            M::Min => return self.binary(BinaryOp::Minimum, x, y),
            M::Max => return self.binary(BinaryOp::Maximum, x, y),
            M::Pow => return self.binary(BinaryOp::Power, x, y),
            M::Atan2 => return self.binary(BinaryOp::Atan2, x, y),
            M::Hypot => return self.distance(x, y),
            M::Ln1p => return self.ln_1p(x),
            M::Expm1 => return self.exp_m1(x),
        };
        self.unary(op, x)
    }

    fn distance(&mut self, x: Num, y: Num) -> Num {
        if let (Some(x), Some(y)) = (x.known(), y.known()) {
            return known(x.hypot(y));
        }
        let (x, y) = (self.multiply(x, x), self.multiply(y, y));
        let sum = self.add(x, y);
        self.unary(UnaryOp::Sqrt, sum)
    }

    /// `ln(1 + x)`, which is `2 atanh(x / (2 + x))` where `x` is small.
    fn ln_1p(&mut self, x: Num) -> Num {
        if let Some(x) = x.known()
            && x > -1.0
        {
            return known(x.ln_1p());
        }
        let twice = self.add(x, known(2.0));
        let small = self.divide(x, twice);
        let small = self.unary(UnaryOp::Atanh, small);
        let small = self.multiply(small, known(2.0));
        let plain = self.add(x, known(1.0));
        let plain = self.unary(UnaryOp::Ln, plain);
        let size = self.unary(UnaryOp::Abs, x);
        let near = self.compare(BinaryOp::Less, size, known(0.5));
        self.select(near, small, plain)
    }

    /// `exp(x) - 1`, which is `2 sinh(x / 2) exp(x / 2)`.
    fn exp_m1(&mut self, x: Num) -> Num {
        if let Some(x) = x.known().filter(|x| *x < 700.0) {
            return known(x.exp_m1());
        }
        let half = self.divide(x, known(2.0));
        let sine = self.unary(UnaryOp::Sinh, half);
        let growth = self.unary(UnaryOp::Exp, half);
        let product = self.multiply(sine, growth);
        self.multiply(product, known(2.0))
    }

    /// Minimum and maximum of whole numbers, with their limits.
    pub(super) fn whole_extreme(&mut self, function: M, a: Num, b: Num) -> Num {
        let ((a0, a1), (b0, b1)) = (self.limits(a), self.limits(b));
        let result = self.math(function, a, b);
        if function == M::Min {
            self.limited(result, a0.min(b0), a1.min(b1))
        } else {
            self.limited(result, a0.max(b0), a1.max(b1))
        }
    }
}
