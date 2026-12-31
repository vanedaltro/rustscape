//! The standard normal and Student's t distributions.
//!
//! The functions are those of `libm`, so that an interval has the same bits on every system
//! and in a page.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

fn density(x: f64) -> f64 {
    libm::exp(-x * x / 2.0) / TAU.sqrt()
}

/// The probability of a value below `x`.
pub(crate) fn below(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 0.0 {
        return 1.0 - below(-x);
    }
    let size = -x;
    if size < 3.0 {
        // A series whose terms all have the same sign.
        let (mut term, mut sum, mut k) = (size, size, 1.0);
        while term > 1e-17 * sum {
            k += 2.0;
            term *= size * size / k;
            sum += term;
        }
        return 0.5 - density(size) * sum;
    }
    // A continued fraction, which is quick for large values.
    let rest = (1..=200).rev().fold(size, |rest, k| size + f64::from(k) / rest);
    density(size) / rest
}

/// The value that a part of all values is below.
pub(crate) fn quantile(part: f64) -> f64 {
    if part > 0.5 {
        return -quantile(1.0 - part);
    }
    solve(-39.0, 0.0, |x| libm::log(below(x) / part), |x| density(x) / below(x))
}

/// The zero of an increasing function between two bounds, by Newton's method
/// with bisection where that leaves the bounds.
fn solve(
    mut low: f64,
    mut high: f64,
    value: impl Fn(f64) -> f64,
    slope: impl Fn(f64) -> f64,
) -> f64 {
    let mut x = f64::midpoint(low, high);
    for _ in 0..200 {
        let error = value(x);
        if error < 0.0 {
            low = x;
        } else {
            high = x;
        }
        let newton = x - error / slope(x);
        let inside = newton > low && newton < high;
        let next = if inside { newton } else { f64::midpoint(low, high) };
        if (next - x).abs() <= 4.0 * f64::EPSILON * x.abs().max(1e-300) {
            return next;
        }
        x = next;
    }
    x
}

/// The probability that a value with Student's distribution is between `-t` and
/// `t`, from the finite sums for whole degrees of freedom (Abramowitz and
/// Stegun, 26.7.3 and 26.7.4).
fn student_within(t: f64, freedom: u32) -> f64 {
    let angle = libm::atan(t / f64::from(freedom).sqrt());
    let (sine, cosine) = libm::sincos(angle);
    let square = cosine * cosine;
    let is_odd = freedom % 2 == 1;
    let (mut term, mut k) = if is_odd { (cosine, 1.0) } else { (1.0, 0.0) };
    let mut sum = if freedom == 1 { 0.0 } else { term };
    while k + 3.0 < f64::from(freedom) {
        term *= square * (k + 1.0) / (k + 2.0);
        sum += term;
        k += 2.0;
    }
    if is_odd { (angle + sine * sum) / FRAC_PI_2 } else { sine * sum }
}

/// The size that a value with Student's distribution stays below with a
/// probability. Without a limit of the degrees of freedom this becomes the
/// normal distribution.
pub(crate) fn student(probability: f64, freedom: usize) -> f64 {
    let freedom = u32::try_from(freedom).unwrap_or(u32::MAX);
    let wide = quantile(f64::midpoint(1.0, probability));
    if freedom > 10_000 {
        // The first correction for many degrees of freedom.
        return wide + (wide * wide * wide + wide) / (4.0 * f64::from(freedom));
    }
    if freedom == 0 {
        return f64::INFINITY;
    }
    if freedom == 1 {
        return libm::tan(probability * PI / 2.0);
    }
    let mut high = 2.0 * wide;
    while student_within(high, freedom) < probability && high < 1e12 {
        high *= 2.0;
    }
    let step = |x: f64| 1e-6 * x;
    let slope = |x: f64| {
        let rise = student_within(x + step(x), freedom) - student_within(x - step(x), freedom);
        rise / (2.0 * step(x))
    };
    solve(wide / 2.0, high, |x| student_within(x, freedom) - probability, slope)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: f64, expected: f64, relative: f64) {
        let error = (actual / expected - 1.0).abs();
        assert!(error < relative, "{actual} instead of {expected}");
    }

    #[test]
    fn normal_probabilities_match_published_values() {
        near(below(-1.0), 0.158_655_253_931_457_05, 1e-14);
        near(below(-3.0), 1.349_898_031_630_094_5e-3, 1e-13);
        near(below(-2.999_999), below(-3.0) * (1.0 + 3.283_1e-6), 1e-9);
        near(below(-10.0), 7.619_853_024_160_527e-24, 1e-12);
        near(below(1.96), 0.975_002_104_851_779_7, 1e-14);
        near(quantile(0.975), 1.959_963_984_540_054, 1e-13);
        near(quantile(1e-10), -6.361_340_902_404_056, 1e-12);
        assert!(quantile(0.5).abs() < 1e-15);
    }

    #[test]
    fn student_quantiles_match_published_tables() {
        let table = [
            (1, 12.7062),
            (2, 4.302_65),
            (3, 3.182_45),
            (10, 2.228_14),
            (30, 2.042_27),
            (1000, 1.962_34),
            (100_000, 1.959_99),
        ];
        for (freedom, wanted) in table {
            near(student(0.95, freedom), wanted, 3e-6);
        }
        near(student(0.99, 5), 4.032_14, 3e-6);
        assert_eq!(student(0.95, 0), f64::INFINITY);
        // The functions of the system would change the last digits from one to another.
        let bits = [1, 7, 30].map(|own| student(0.95, own).to_bits());
        let wanted =
            [4_623_342_575_419_149_599, 4_612_507_079_249_189_659, 4_611_781_207_536_611_049];
        assert_eq!(bits, wanted);
    }
}
