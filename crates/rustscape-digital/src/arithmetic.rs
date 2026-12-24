//! Operators on vectors with four states.
//!
//! Operands of an operator with a common width have it already. Bits that are
//! `z` count as `x` everywhere except in a comparison with `===`.

use std::cmp::Ordering;

use crate::bits::{Bit, Bits, MAX_WIDTH, words};

/// An operator between two vectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Binary {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`, towards zero; `x` for a zero divisor.
    Divide {
        /// Whether both operands have a sign.
        signed: bool,
    },
    /// `%`, with the sign of the first operand.
    Remainder {
        /// Whether both operands have a sign.
        signed: bool,
    },
    /// `**`; the exponent can have another width.
    Power {
        /// Whether the base has a sign.
        base: bool,
        /// Whether the exponent has a sign.
        exponent: bool,
    },
    /// `&`
    And,
    /// `|`
    Or,
    /// `^`
    Xor,
    /// `~^`
    Xnor,
    /// `==`
    Equal,
    /// `!=`
    Unequal,
    /// `===`
    Same,
    /// `!==`
    Different,
    /// Equal where the second operand is not `z` and the first neither: `casez`.
    MatchZ,
    /// Equal where both operands are known: `casex`.
    MatchX,
    /// `<`
    Less {
        /// Whether both operands have a sign.
        signed: bool,
    },
    /// `<=`
    LessOrEqual {
        /// Whether both operands have a sign.
        signed: bool,
    },
    /// `&&`; each operand can have its own width.
    Both,
    /// `||`; each operand can have its own width.
    Either,
    /// `<<`; the count can have another width.
    ShiftLeft,
    /// `>>`, filled with zeros.
    ShiftRight,
    /// `>>>` of a vector with a sign, which fills it.
    ShiftSigned,
}

/// An operator with one vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Unary {
    /// `-`
    Negate,
    /// `~`
    Not,
    /// `!`
    False,
    /// Whether it is true.
    True,
    /// `&` of all bits.
    All,
    /// `~&` of all bits.
    NotAll,
    /// `|` of all bits.
    Any,
    /// `~|` of all bits.
    None,
    /// `^` of all bits.
    Odd,
    /// `~^` of all bits.
    Even,
}

fn truth(value: Option<bool>) -> Bits {
    value.map_or_else(|| Bits::unknown(1), Bits::truth)
}

impl Unary {
    /// The result for a vector.
    #[must_use]
    pub fn apply(self, a: &Bits) -> Bits {
        let inverted = |value: Option<bool>| truth(value.map(|value| !value));
        match self {
            Self::Negate => negate(a),
            Self::Not => not(a),
            Self::True => truth(a.is_true()),
            Self::False => inverted(a.is_true()),
            Self::All => inverted(not(a).is_true()),
            Self::NotAll => truth(not(a).is_true()),
            Self::Any => truth(a.is_true()),
            Self::None => inverted(a.is_true()),
            Self::Odd => truth(odd(a)),
            Self::Even => inverted(odd(a)),
        }
    }
}

impl Binary {
    /// The result for two vectors.
    #[must_use]
    pub fn apply(self, a: &Bits, b: &Bits) -> Bits {
        match self {
            Self::And => and(a, b),
            Self::Or => not(&and(&not(a), &not(b))),
            Self::Xor => xor(a, b),
            Self::Xnor => not(&xor(a, b)),
            Self::Equal => truth(equal(a, b)),
            Self::Unequal => truth(equal(a, b).map(|equal| !equal)),
            Self::Same => Bits::truth(a == b),
            Self::Different => Bits::truth(a != b),
            Self::MatchZ => Bits::truth(matches(a, b, |[value, unknown]| unknown & !value)),
            Self::MatchX => Bits::truth(matches(a, b, |[_, unknown]| unknown)),
            Self::Both => truth(match (a.is_true(), b.is_true()) {
                (Some(false), _) | (_, Some(false)) => Some(false),
                (Some(true), Some(true)) => Some(true),
                _ => None,
            }),
            Self::Either => truth(match (a.is_true(), b.is_true()) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            }),
            Self::ShiftLeft => shift(a, b, false, true),
            Self::ShiftRight => shift(a, b, false, false),
            Self::ShiftSigned => shift(a, b, true, false),
            Self::Power { base, exponent } => power(a, b, base, exponent),
            Self::Less { .. } | Self::LessOrEqual { .. } if !(a.is_known() && b.is_known()) => {
                Bits::unknown(1)
            }
            Self::Less { signed } => Bits::truth(compare(a, b, signed).is_lt()),
            Self::LessOrEqual { signed } => Bits::truth(compare(a, b, signed).is_le()),
            _ if !(a.is_known() && b.is_known()) => Bits::unknown(a.width()),
            Self::Add => add(a, b, false),
            Self::Subtract => add(a, b, true),
            Self::Multiply => multiply(a, b),
            Self::Divide { signed } => divide(a, b, signed).0,
            Self::Remainder { signed } => divide(a, b, signed).1,
        }
    }

    /// How long it takes, in steps of the machine.
    pub(crate) fn effort(self, a: &Bits, b: &Bits) -> u64 {
        let size = |bits: &Bits| u64::from(bits.width().div_ceil(64));
        match self {
            Self::Multiply => size(a) * size(b) / 16,
            Self::Divide { .. } | Self::Remainder { .. } if size(a) > 1 => size(a) * size(a) * 8,
            Self::Power { .. } => size(a) * size(a) * u64::from(b.width().min(64)),
            _ => size(a) / 16,
        }
    }
}

/// The value of `a ? b : c` if `a` is not known: the bits in which both agree.
#[must_use]
pub fn merge(a: &Bits, b: &Bits) -> Bits {
    Bits::build(a.width().max(b.width()), |index| {
        let (a, b) = (a.word(index), b.word(index));
        let doubt = a[1] | b[1] | (a[0] ^ b[0]);
        [a[0] | doubt, doubt]
    })
}

fn not(a: &Bits) -> Bits {
    Bits::build(a.width(), |index| {
        let [value, unknown] = a.word(index);
        [!value | unknown, unknown]
    })
}

fn and(a: &Bits, b: &Bits) -> Bits {
    Bits::build(a.width(), |index| {
        let (a, b) = (a.word(index), b.word(index));
        let zero = !(a[0] | a[1]) | !(b[0] | b[1]);
        let one = a[0] & !a[1] & b[0] & !b[1];
        [!zero, !(zero | one)]
    })
}

fn xor(a: &Bits, b: &Bits) -> Bits {
    Bits::build(a.width(), |index| {
        let (a, b) = (a.word(index), b.word(index));
        let unknown = a[1] | b[1];
        [a[0] ^ b[0] | unknown, unknown]
    })
}

fn odd(a: &Bits) -> Option<bool> {
    let ones: u32 = a.words().iter().map(|word| word[0].count_ones()).sum();
    a.is_known().then_some(ones % 2 == 1)
}

/// Different bits decide, also if others are not known.
fn equal(a: &Bits, b: &Bits) -> Option<bool> {
    let pairs = || a.words().iter().zip(b.words());
    if pairs().any(|(a, b)| (a[0] ^ b[0]) & !a[1] & !b[1] != 0) {
        return Some(false);
    }
    (a.is_known() && b.is_known()).then_some(true)
}

fn matches(a: &Bits, b: &Bits, ignored: impl Fn([u64; 2]) -> u64) -> bool {
    a.words().iter().zip(b.words()).all(|(a, b)| {
        let ignored = ignored(*a) | ignored(*b);
        (a[0] ^ b[0] | a[1] ^ b[1]) & !ignored == 0
    })
}

fn compare(a: &Bits, b: &Bits, signed: bool) -> Ordering {
    if signed && a.is_negative() != b.is_negative() {
        return if a.is_negative() { Ordering::Less } else { Ordering::Greater };
    }
    a.words().iter().rev().map(|word| word[0]).cmp(b.words().iter().rev().map(|word| word[0]))
}

/// `a + b` or `a - b` of known vectors.
fn add(a: &Bits, b: &Bits, subtract: bool) -> Bits {
    let mut carry = subtract;
    Bits::build(a.width(), |index| {
        let b = b.word(index)[0] ^ if subtract { u64::MAX } else { 0 };
        let (sum, first) = a.word(index)[0].overflowing_add(b);
        let (sum, second) = sum.overflowing_add(u64::from(carry));
        carry = first || second;
        [sum, 0]
    })
}

fn negate(a: &Bits) -> Bits {
    if a.is_known() { add(&Bits::zero(a.width()), a, true) } else { Bits::unknown(a.width()) }
}

#[expect(clippy::cast_possible_truncation, reason = "both halves are taken")]
const fn halves(number: u128) -> (u64, u64) {
    (number as u64, (number >> 64) as u64)
}

fn multiply(a: &Bits, b: &Bits) -> Bits {
    if a.width() <= 64 {
        return Bits::from_u64(a.width(), a.word(0)[0].wrapping_mul(b.word(0)[0]));
    }
    let size = words(a.width());
    let mut result = vec![0_u64; size];
    for (shift, left) in a.words().iter().enumerate().filter(|(_, word)| word[0] != 0) {
        let mut carry = 0;
        for (place, right) in result[shift..].iter_mut().zip(b.words()) {
            let product = u128::from(left[0]) * u128::from(right[0]);
            let (low, high) = halves(product + u128::from(*place) + u128::from(carry));
            *place = low;
            carry = high;
        }
    }
    Bits::build(a.width(), |index| [result[index], 0])
}

/// Quotient and remainder.
fn divide(a: &Bits, b: &Bits, signed: bool) -> (Bits, Bits) {
    let width = a.width();
    if b.is_zero() {
        return (Bits::unknown(width), Bits::unknown(width));
    }
    let (minus_a, minus_b) = (signed && a.is_negative(), signed && b.is_negative());
    let size = |value: &Bits, minus| if minus { negate(value) } else { value.clone() };
    let (quotient, remainder) = divide_unsigned(&size(a, minus_a), &size(b, minus_b));
    (size(&quotient, minus_a != minus_b), size(&remainder, minus_a))
}

fn divide_unsigned(a: &Bits, b: &Bits) -> (Bits, Bits) {
    let width = a.width();
    if let Some(divisor) = b.to_u64() {
        let (mut quotient, rest) = (vec![0; words(width)], short_divide(a.words(), divisor));
        quotient.copy_from_slice(&rest.0);
        let quotient = Bits::build(width, |index| [quotient[index], 0]);
        return (quotient, Bits::from_u64(width, rest.1));
    }
    // One bit after the other. One more bit keeps the doubled remainder.
    let wide = b.resize(width + 1, false);
    let mut remainder = Bits::zero(width + 1);
    let mut quotient = Bits::zero(width);
    for index in (0..width).rev() {
        let mut above = 0;
        remainder = Bits::build(width + 1, |place| {
            let word = remainder.word(place)[0];
            let result = word << 1 | above;
            above = word >> 63;
            [result, 0]
        });
        remainder.set(0, a.get(index));
        if compare(&remainder, &wide, false).is_ge() {
            remainder = add(&remainder, &wide, true);
            quotient.set(index, Bit::One);
        }
    }
    (quotient, remainder.resize(width, false))
}

/// Divides by a number that is not zero.
fn short_divide(words: &[[u64; 2]], divisor: u64) -> (Vec<u64>, u64) {
    let mut result = vec![0; words.len()];
    let mut rest = 0;
    for (place, word) in result.iter_mut().zip(words).rev() {
        let number = u128::from(rest) << 64 | u128::from(word[0]);
        *place = halves(number / u128::from(divisor)).0;
        rest = halves(number % u128::from(divisor)).0;
    }
    (result, rest)
}

fn power(a: &Bits, b: &Bits, base_signed: bool, exponent_signed: bool) -> Bits {
    let width = a.width();
    if !(a.is_known() && b.is_known()) {
        return Bits::unknown(width);
    }
    let one = Bits::from_u64(width, 1);
    if exponent_signed && b.is_negative() {
        let minus_one = base_signed && *a == Bits::from_i64(width, -1);
        return match () {
            () if a.is_zero() => Bits::unknown(width),
            () if *a == one => one,
            () if minus_one && b.get(0) == Bit::One => a.clone(),
            () if minus_one => one,
            () => Bits::zero(width),
        };
    }
    let mut result = one;
    let mut square = a.clone();
    let last = (0..b.width()).rev().find(|index| b.get(*index) == Bit::One);
    for index in 0..last.map_or(0, |last| last + 1) {
        if b.get(index) == Bit::One {
            result = multiply(&result, &square);
        }
        // After as many squares as there are bits, zero remains of an even
        // number and one of an odd one, so a long exponent costs little.
        if square.is_zero() || square == Bits::from_u64(width, 1) {
            let later = (index + 1..b.width()).any(|index| b.get(index) == Bit::One);
            return if later { multiply(&result, &square) } else { result };
        }
        square = multiply(&square, &square);
    }
    result
}

fn shift(a: &Bits, count: &Bits, signed: bool, left: bool) -> Bits {
    let width = a.width();
    if !count.is_known() {
        return Bits::unknown(width);
    }
    let fill = match a.get(width - 1) {
        Bit::Zero => Bit::Zero,
        sign if signed => sign,
        _ => Bit::Zero,
    };
    let mut result = Bits::filled(width, fill);
    let Some(count) = count.to_u64().filter(|count| *count < u64::from(width)) else {
        return result;
    };
    let count = i64::try_from(count).unwrap_or(i64::from(MAX_WIDTH));
    result.splice(if left { count } else { -count }, a);
    result
}

/// The number of bits that a counter needs for so many states.
#[must_use]
pub fn clog2(a: &Bits) -> Bits {
    if !a.is_known() {
        return Bits::unknown(32);
    }
    let ones: u32 = a.words().iter().map(|word| word[0].count_ones()).sum();
    let highest = (0..a.width()).rev().find(|index| a.get(*index) == Bit::One);
    Bits::from_u64(32, highest.map_or(0, |top| u64::from(top) + u64::from(ones > 1)))
}

/// The vector with zeros for unknown bits.
pub(crate) fn known(a: &Bits) -> Bits {
    Bits::build(a.width(), |index| {
        let [value, unknown] = a.word(index);
        [value & !unknown, 0]
    })
}

/// A vector as a real number. Unknown bits count as zero.
#[must_use]
pub fn to_real(a: &Bits, signed: bool) -> f64 {
    let known = known(a);
    let minus = signed && known.is_negative();
    let size = if minus { negate(&known) } else { known };
    let Some(top) = (0..size.width()).rev().find(|index| size.get(*index) == Bit::One) else {
        return 0.0;
    };
    // 64 bits with a mark for lower ones are rounded once by the conversion.
    let shift = top.saturating_sub(63);
    let [mut head, _] = size.slice(i64::from(shift), (top - shift + 1).min(64)).word(0);
    if (0..shift).any(|index| size.get(index) == Bit::One) {
        head |= 1;
    }
    #[expect(clippy::cast_precision_loss, reason = "the nearest number is wanted")]
    let value = head as f64 * 2_f64.powi(i32::try_from(shift).unwrap_or(i32::MAX));
    if minus { -value } else { value }
}

/// The nearest whole number, away from zero in the middle between two; `x` for
/// what is no number. Higher bits are dropped.
#[must_use]
pub fn from_real(value: f64, width: u32) -> Bits {
    if !value.is_finite() {
        return Bits::unknown(width);
    }
    let size = value.abs().round();
    let raw = size.to_bits();
    let exponent = i64::try_from(raw >> 52 & 0x7ff).unwrap_or(0) - 1075;
    let digits = raw & ((1 << 52) - 1) | 1 << 52;
    let mut result = Bits::zero(width);
    if size >= 1.0 {
        if exponent < 0 {
            result = Bits::from_u64(width, digits >> -exponent);
        } else {
            result.splice(exponent, &Bits::from_u64(53, digits));
        }
    }
    if value < 0.0 { negate(&result) } else { result }
}

/// The decimal digits of a known vector without its sign, and whether it is
/// negative.
pub(crate) fn decimal(a: &Bits, signed: bool) -> (bool, String) {
    const GROUP: u64 = 10_000_000_000_000_000_000;
    let minus = signed && a.is_negative();
    let size = if minus { negate(a) } else { a.clone() };
    if let Some(small) = size.to_u64() {
        return (minus, small.to_string());
    }
    let mut groups = Vec::new();
    let mut rest: Vec<[u64; 2]> = size.words().to_vec();
    while !rest.is_empty() {
        let (quotient, group) = short_divide(&rest, GROUP);
        groups.push(group);
        rest = quotient.into_iter().map(|word| [word, 0]).collect();
        while rest.last() == Some(&[0, 0]) {
            rest.pop();
        }
    }
    let mut text = groups.pop().unwrap_or(0).to_string();
    for group in groups.iter().rev() {
        text += &format!("{group:019}");
    }
    (minus, text)
}

/// The number with some decimal digits, with as many bits as it needs.
/// Nothing if something else is there or it needs more than [`MAX_WIDTH`] bits.
#[must_use]
pub fn from_decimal(digits: &str) -> Option<Bits> {
    let mut result: Vec<u64> = vec![0];
    for digit in digits.chars() {
        let mut carry = u64::from(digit.to_digit(10)?);
        for word in &mut result {
            let (low, high) = halves(u128::from(*word) * 10 + u128::from(carry));
            *word = low;
            carry = high;
        }
        if carry > 0 {
            result.push(carry);
        }
        if result.len() > words(MAX_WIDTH) {
            return None;
        }
    }
    let width = u32::try_from(result.len() * 64).ok()?;
    let all = Bits::build(width, |index| [result[index], 0]);
    let top = (0..width).rev().find(|index| all.get(*index) == Bit::One).unwrap_or(0);
    (!digits.is_empty()).then(|| all.resize(top + 1, false))
}

#[cfg(test)]
mod tests;
