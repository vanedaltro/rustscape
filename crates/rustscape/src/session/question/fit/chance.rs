//! How probable it is that one mean square is much larger than another by chance.

/// The logarithm of the gamma function for a positive number, by Stirling's series.
fn log_gamma(mut x: f64) -> f64 {
    let mut before = 0.0;
    while x < 10.0 {
        before += x.ln();
        x += 1.0;
    }
    let square = x * x;
    let rest = (1.0 / 12.0 - (1.0 / 360.0 - 1.0 / (1260.0 * square)) / square) / x;
    (x - 0.5) * x.ln() - x + 0.5 * std::f64::consts::TAU.ln() + rest - before
}

/// The regularised incomplete beta function where `x` is below `a / (a + b)`, by its
/// series, whose terms all have the same sign (Abramowitz and Stegun, 26.5.4).
fn beta(a: f64, b: f64, x: f64) -> f64 {
    let front = log_gamma(a + b) - log_gamma(a) - log_gamma(b) + a * x.ln() + b * (-x).ln_1p();
    let (mut term, mut sum, mut k) = (1.0, 1.0, 0.0);
    while term > 1e-12 * sum {
        term *= x * (a + b + k) / (a + 1.0 + k);
        sum += term;
        k += 1.0;
    }
    (front + f64::ln(sum / a)).exp()
}

/// The probability that the mean square of `new` errors is at least `ratio` times the
/// variance that follows from others with a number of degrees of freedom, if all of them
/// are normal and equally large. The ratio must be above one.
pub(in crate::session) fn of_ratio(ratio: f64, new: f64, freedom: f64) -> f64 {
    beta(freedom / 2.0, new / 2.0, freedom / (freedom + new * ratio))
}

#[cfg(test)]
mod tests {
    use super::of_ratio;

    #[test]
    fn ratios_of_variances_have_their_probabilities() {
        // The last two columns of published tables, and closed forms for two degrees.
        for (ratio, new, freedom, expected) in [
            (161.448, 1.0, 1.0, 0.05),
            (4.964_60, 1.0, 10.0, 0.05),
            (3.325_83, 5.0, 10.0, 0.05),
            (5.636_33, 5.0, 10.0, 0.01),
            (1.840_87, 30.0, 30.0, 0.05),
            (100.0, 2.0, 4.0, (1.0_f64 + 50.0).powi(-2)),
            (1e6, 2.0, 2.0, 1.0 / (1.0 + 1e6)),
        ] {
            let found = of_ratio(ratio, new, freedom);
            assert!((found / expected - 1.0).abs() < 2e-5, "{ratio} {new} {freedom}: {found}");
        }
        assert!(of_ratio(4.0, 1e6, 1e6) < 1e-300 && of_ratio(4.0, 1e6, 1.0) > 0.3);
    }
}
