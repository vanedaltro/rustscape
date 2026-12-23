//! Functions the standard library lacks.

use std::f64::consts::PI;

/// Bound on the terms of a series; far more than any argument needs.
const TERMS: u32 = 1000;

/// The error function, from its series with positive terms only
/// (Abramowitz and Stegun, 7.1.6).
pub(crate) fn erf(x: f64) -> f64 {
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
    2.0 / PI.sqrt() * (-x * x).exp() * sum
}

/// One minus the error function, accurate also where it is tiny.
pub(crate) fn erfc(x: f64) -> f64 {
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
    (-x * x).exp() / (PI.sqrt() * tail)
}
