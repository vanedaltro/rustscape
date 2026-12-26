//! Functions the standard library lacks.

use std::f64::consts::{FRAC_2_SQRT_PI, PI};

/// Bound on the terms of a series; far more than any argument needs.
const TERMS: u32 = 1000;

/// The error function, from its series with positive terms only
/// (Abramowitz and Stegun, 7.1.6).
#[must_use]
pub fn erf(x: f64) -> f64 {
    if x.abs() >= 2.0 {
        return x.signum() * (1.0 - upper(x.abs()));
    }
    let mut term = x;
    let mut sum = x;
    for n in 1..TERMS {
        term *= 2.0 * x * x / f64::from(2 * n + 1);
        sum += term;
        if term.abs() <= f64::EPSILON * 0.1 * sum.abs() {
            break;
        }
    }
    FRAC_2_SQRT_PI * libm::exp(-x * x) * sum
}

/// One minus the error function, accurate also where it is tiny.
#[must_use]
pub fn erfc(x: f64) -> f64 {
    if x >= 1.0 { upper(x) } else { 1.0 - erf(x) }
}

/// `erfc` for arguments of at least one, from its continued fraction
/// (Abramowitz and Stegun, 7.1.14), evaluated from the far end.
fn upper(x: f64) -> f64 {
    if x.is_nan() || x > 30.0 {
        // Below the smallest number that can be represented.
        return if x.is_nan() { x } else { 0.0 };
    }
    let mut tail = x;
    for k in (1..200_u32).rev() {
        tail = x + f64::from(k) / 2.0 / tail;
    }
    libm::exp(-x * x) / (PI.sqrt() * tail)
}

/// The remainder of a division with the sign of the first number.
///
/// It is exact, except that a multiple of a fraction such as 0.1, which is
/// itself rounded, has no remainder.
#[must_use]
pub fn remainder(a: f64, b: f64) -> f64 {
    let quotient = a / b;
    let whole = quotient.round();
    let multiple = b.fract() != 0.0
        && whole != 0.0
        && (quotient - whole).abs() <= f64::EPSILON * quotient.abs();
    if multiple { 0.0 } else { a % b }
}

/// The remainder with the sign of the divisor; the first number if the divisor
/// is zero.
#[must_use]
pub fn modulo(a: f64, b: f64) -> f64 {
    if b == 0.0 {
        return a;
    }
    let remainder = remainder(a, b);
    if remainder != 0.0 && (remainder < 0.0) != (b < 0.0) { remainder + b } else { remainder }
}
