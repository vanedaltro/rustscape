//! Conversions between sizes and floating-point numbers.

/// Integers up to this size are exact in floating point.
const EXACT: f64 = 9_007_199_254_740_992.0;

/// A size as a number. Sizes are far below the limit of exact integers.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn from_size(size: usize) -> f64 {
    size as f64
}

/// The largest power of two that is not above the size of any number given,
/// or one. Dividing by it keeps squares in range and does not round.
pub(crate) fn magnitude(numbers: &[f64]) -> f64 {
    let largest = numbers.iter().fold(0.0_f64, |largest, x| largest.max(x.abs()));
    let power = largest.log2().floor().exp2();
    if power.is_normal() { power } else { 1.0 }
}

/// A whole number as a size: negative numbers become zero, and sizes that
/// cannot exist become the largest one. `None` unless it is a whole number.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn to_size(value: f64) -> Option<usize> {
    (value.is_finite() && value.fract() == 0.0).then_some(value as usize)
}

/// A whole number that is exact in floating point.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn to_integer(value: f64) -> Option<i64> {
    (value.fract() == 0.0 && value.abs() <= EXACT).then_some(value as i64)
}
