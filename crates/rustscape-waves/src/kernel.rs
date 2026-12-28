//! The memory of water as a function of time.

use crate::coefficients::{Coefficients, between};
use crate::numbers::{Matrix, real};

/// The number of values above the table, up to eight times its last frequency.
const TAIL: usize = 60;

/// The force after a short push: `K(t) = 2/pi * integral of B(w)*cos(w*t) dw`.
///
/// The force on a body with the velocity `v` is then the convolution
/// `-integral of K(t - s)*v(s) ds`, together with that of the added mass at
/// infinite frequency (Cummins). Between its frequencies the damping is taken
/// along straight lines, for which the integral is exact. It is zero at zero, and
/// falls with the third power of the frequency above the last one: a table that
/// just ended there would make a force that swings on for a long time.
#[derive(Debug, Clone, PartialEq)]
pub struct Kernel {
    frequencies: Vec<f64>,
    damping: Vec<Matrix>,
}

impl Kernel {
    /// The kernel for some motions, of which `places` has the rows.
    ///
    /// # Panics
    /// Panics if there is no such row.
    #[must_use]
    pub fn new(coefficients: &Coefficients, places: &[usize]) -> Self {
        let mut frequencies = vec![0.0];
        frequencies.extend(&coefficients.frequencies);
        let mut damping = vec![Matrix::zeros(places.len(), places.len())];
        damping.extend(coefficients.damping.iter().map(|own| own.pick(places)));
        let (last, rest) = (frequencies[frequencies.len() - 1], damping[damping.len() - 1].clone());
        for k in 1..=TAIL {
            let factor = libm::exp2(3.0 * real(k) / real(TAIL));
            frequencies.push(last * factor);
            damping.push(rest.scaled(1.0 / (factor * factor * factor)));
        }
        Self { frequencies, damping }
    }

    /// The value at a time in seconds, which is not negative.
    #[must_use]
    pub fn at(&self, time: f64) -> Matrix {
        let count = self.damping[0].rows();
        let mut own = Matrix::zeros(count, count);
        for (w, b) in self.frequencies.windows(2).zip(self.damping.windows(2)) {
            let [first, second] = weights(w[0], w[1], time);
            for (k, value) in own.values_mut().iter_mut().enumerate() {
                *value += first * b[0].values()[k] + second * b[1].values()[k];
            }
        }
        own.scaled(2.0 / std::f64::consts::PI)
    }

    /// The damping at a frequency.
    #[must_use]
    pub fn damping(&self, frequency: f64) -> Option<Matrix> {
        let (low, part) = between(&self.frequencies, frequency)?;
        let mut own = self.damping[low].scaled(1.0 - part);
        if part > 0.0 {
            own.add(&self.damping[low + 1], part);
        }
        Some(own)
    }
}

/// The factors of the two ends in the integral of a straight line times
/// `cos(w*time)`.
fn weights(from: f64, to: f64, time: f64) -> [f64; 2] {
    let (half, middle) = (0.5 * (to - from), f64::midpoint(to, from));
    let (sine, cosine) = libm::sincos(middle * time);
    let angle = half * time;
    // Integrals of cos and of u*sin over the interval from -1 to 1.
    let (even, odd) = if angle < 0.05 {
        let square = angle * angle;
        (
            1.0 - square / 6.0 * (1.0 - square / 20.0),
            angle / 3.0 * (1.0 - square / 10.0 * (1.0 - square / 28.0)),
        )
    } else {
        let (sine, cosine) = libm::sincos(angle);
        (sine / angle, (sine / angle - cosine) / angle)
    };
    [half * (cosine * even + sine * odd), half * (cosine * even - sine * odd)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_agree_with_a_sum() {
        for (from, to, time) in
            [(0.3, 0.7, 0.0), (0.3, 0.7, 0.24), (1.0, 1.5, 0.21), (2.0, 2.4, 9.0)]
        {
            let count = 20_000;
            let mut sum = [0.0; 2];
            for k in 0..count {
                let part = (f64::from(k) + 0.5) / f64::from(count);
                let value = libm::cos((from + (to - from) * part) * time);
                sum[0] += (1.0 - part) * value * (to - from) / f64::from(count);
                sum[1] += part * value * (to - from) / f64::from(count);
            }
            for (a, b) in weights(from, to, time).iter().zip(sum) {
                assert!((a - b).abs() < 1e-9, "{a} {b}");
            }
        }
    }
}
