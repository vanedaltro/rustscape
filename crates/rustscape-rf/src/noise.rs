//! How much noise a two-port adds.

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::matrix::{Matrix, ZERO, power};
use crate::unusable;

/// The temperature in K for which noise figures are defined.
pub const T0: f64 = 290.0;

/// The constant of Boltzmann in J/K, which is exact.
const BOLTZMANN: f64 = 1.380_649e-23;

/// The noise of a two-port at one frequency, for any source at its input.
///
/// With a source of the admittance `Ys` at 290 K, the noise factor is
/// `minimum + resistance / Re(Ys) * |Ys - best_source|^2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseParameters {
    /// The least noise factor, as a ratio.
    pub minimum: f64,
    /// The source that gives it, as the wave that it sends back for one of size
    /// one from the input, for the reference `reference`.
    pub best_source: Complex,
    /// The equivalent noise resistance in ohms.
    pub resistance: f64,
    /// The reference impedance of the input in ohms.
    pub reference: Complex,
}

impl NoiseParameters {
    /// Finds the parameters from the S-parameters of a two-port and the noise
    /// waves that leave its ports while none come in. `waves` has the mean of
    /// `c(i) conj(c(j))` for positive frequencies in W/Hz.
    ///
    /// # Errors
    ///
    /// Fails if nothing passes from port 1 to port 2, or if sizes do not fit.
    pub fn from_waves(
        s: &Matrix,
        waves: &Matrix,
        reference: Complex,
    ) -> Result<Self, Diagnostic> {
        let fits = |own: &Matrix| (own.rows(), own.columns()) == (2, 2) && own.is_finite();
        if !(fits(s) && fits(waves) && reference.re > 0.0 && reference.is_finite()) {
            return Err(unusable("noise parameters need two ports with finite numbers"));
        }
        let through = s[(1, 0)];
        if through == ZERO {
            return Err(Diagnostic::error("no-noise-figure", "nothing passes the two-port"));
        }
        // A voltage u in series with port 1 and a current j across it cause the
        // same waves, as linear terms of c(1) and c(2).
        let part = reference.re.sqrt();
        let alpha = [ZERO, -(Complex::from(1.0) / through)];
        let beta = [Complex::from(1.0), -(s[(0, 0)] / through)];
        let term = |a: Complex, b: Complex| {
            [0, 1].map(|k| (a * alpha[k] + b * beta[k]) * (1.0 / part))
        };
        let u = term(reference.conj(), reference);
        let j = term(Complex::from(1.0), Complex::from(-1.0));
        let mean = |x: &[Complex; 2], y: &[Complex; 2]| {
            let mut sum = ZERO;
            for (a, x) in x.iter().enumerate() {
                for (b, y) in y.iter().enumerate() {
                    sum += *x * waves[(a, b)] * y.conj();
                }
            }
            sum
        };
        let unit = 4.0 * BOLTZMANN * T0;
        let (uu, jj) = (mean(&u, &u).re.max(0.0) / unit, mean(&j, &j).re.max(0.0) / unit);
        let uj = mean(&u, &j) * (1.0 / unit);
        if uu <= 1e-15 * reference.re {
            // Only a current: a source without resistance hides it.
            let best_source = Complex::from(-1.0) * (reference / reference.conj());
            return Ok(Self { minimum: 1.0, best_source, resistance: uu, reference });
        }
        let b = uj.im / uu;
        let g = (jj / uu - b * b).max(0.0).sqrt();
        let minimum = 1.0 + 2.0 * (uu * g + uj.re);
        let best = Complex::new(g, b);
        let one = Complex::from(1.0);
        let best_source = (one - best * reference) / (one + best * reference.conj());
        Ok(Self { minimum: minimum.max(1.0), best_source, resistance: uu, reference })
    }

    /// The admittance in 1/ohm of the source that gives the least noise. It is
    /// not finite for a source without resistance.
    #[must_use]
    pub fn best_admittance(&self) -> Complex {
        let one = Complex::from(1.0);
        (one - self.best_source)
            / (self.reference + self.reference.conj() * self.best_source)
    }

    /// The noise factor for a source that sends back this part of a wave, as a
    /// ratio. It is infinite for a source without resistance.
    #[must_use]
    pub fn factor(&self, source: Complex) -> f64 {
        // |Ys - Yopt|^2 / Re(Ys) in terms of the waves.
        let z = self.reference;
        let below = power(z + z.conj() * self.best_source) * (1.0 - power(source));
        let above = 4.0 * z.re * power(source - self.best_source);
        if above == 0.0 || self.resistance == 0.0 {
            return self.minimum;
        }
        if below <= 0.0 {
            return f64::INFINITY;
        }
        self.minimum + self.resistance * above / below
    }

    /// The noise figure in decibels for a source with the reference impedance.
    #[must_use]
    pub fn figure(&self) -> f64 {
        10.0 * libm::log10(self.factor(ZERO))
    }

    /// The least noise figure in decibels.
    #[must_use]
    pub fn minimum_figure(&self) -> f64 {
        10.0 * libm::log10(self.minimum)
    }

    /// Whether a circuit can have these parameters: the least noise factor less one
    /// is at most four times `resistance` times the conductance of the best source,
    /// or the noise of some sources would be below zero.
    #[must_use]
    pub fn is_possible(&self) -> bool {
        let best = self.best_admittance();
        let most = 4.0 * self.resistance * best.re;
        let good = self.minimum >= 1.0 && self.resistance >= 0.0;
        good && (!best.is_finite() || self.minimum - 1.0 <= most * (1.0 + 1e-6) + 1e-9)
    }

    /// The same two-port for another reference impedance of its input.
    #[must_use]
    pub fn renormalised(&self, reference: Complex) -> Self {
        let best = self.best_admittance();
        let one = Complex::from(1.0);
        let best_source = if best.is_finite() {
            (one - best * reference) / (one + best * reference.conj())
        } else {
            Complex::from(-1.0) * (reference / reference.conj())
        };
        Self { best_source, reference, ..*self }
    }

    /// The noise waves that leave a two-port with these S-parameters, for the
    /// reference of its input: the opposite of [`from_waves`](Self::from_waves).
    #[must_use]
    pub fn waves(&self, s: &Matrix) -> Matrix {
        let unit = 4.0 * BOLTZMANN * T0;
        let best = self.best_admittance();
        let uu = self.resistance;
        let (jj, uj) = if best.is_finite() && uu > 0.0 {
            let real = 0.5 * (self.minimum - 1.0) - uu * best.re;
            (uu * power(best), Complex::new(real, uu * best.im))
        } else {
            (0.0, ZERO)
        };
        let part = 0.5 / self.reference.re.sqrt();
        // alpha = (u + Z j)/(2 sqrt(R)) and beta = (u - conj(Z) j)/(2 sqrt(R)).
        let z = self.reference;
        let one = Complex::from(1.0);
        let alpha = [one * part, z * part];
        let beta = [one * part, z.conj() * -part];
        let first = [0, 1].map(|k| beta[k] - s[(0, 0)] * alpha[k]);
        let second = [0, 1].map(|k| -(s[(1, 0)] * alpha[k]));
        let own = [[Complex::from(uu), uj], [uj.conj(), Complex::from(jj)]];
        let mut waves = Matrix::zeros(2, 2);
        for (row, x) in [first, second].iter().enumerate() {
            for (column, y) in [first, second].iter().enumerate() {
                for a in 0..2 {
                    for b in 0..2 {
                        waves[(row, column)] += x[a] * own[a][b] * y[b].conj() * unit;
                    }
                }
            }
        }
        waves
    }
}

/// The noise factor of stages one after the other, by the formula of H. T.
/// Friis (1944). Each stage has its noise factor for the output of the one
/// before as its source, and its available gain with that source, both as ratios.
#[must_use]
pub fn cascade_noise(stages: &[(f64, f64)]) -> f64 {
    let (mut sum, mut gain) = (1.0, 1.0);
    for (factor, own) in stages {
        sum += (factor - 1.0) / gain;
        gain *= own;
    }
    sum
}

/// The power in W for each hertz that a warm part gives to a matched one.
pub(crate) fn thermal(temperature: f64) -> f64 {
    BOLTZMANN * temperature
}

/// The noise waves that leave a passive network whose parts all have one
/// temperature in K, as the mean of `c(i) conj(c(j))` in W/Hz: `k T (1 - S S*)`,
/// by the theorem of H. Bosma (1967). `s` are its S-parameters.
///
/// Where the S-parameters give out power there is no such noise, and entries of
/// the diagonal can be below zero.
#[must_use]
pub fn thermal_waves(s: &Matrix, temperature: f64) -> Matrix {
    let one = Matrix::diagonal(&vec![Complex::from(1.0); s.rows()]);
    one.minus(&s.times(&s.adjoint())).scaled(thermal(temperature))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_waves_and_parameters_say_the_same() {
        let c = Complex::new;
        let s = [c(0.3, -0.4), c(0.02, 0.05), c(-2.5, 1.5), c(0.4, 0.1)];
        let s = Matrix::from_rows(2, 2, s.to_vec()).unwrap();
        for reference in [c(50.0, 0.0), c(30.0, -25.0)] {
            let own = NoiseParameters {
                minimum: 1.4,
                best_source: c(0.3, 0.35),
                resistance: 12.0,
                reference,
            };
            let back = NoiseParameters::from_waves(&s, &own.waves(&s), reference).unwrap();
            assert!((back.minimum - 1.4).abs() < 1e-13, "{back:?}");
            assert!((back.resistance - 12.0).abs() < 1e-12, "{back:?}");
            assert!((back.best_source - own.best_source).abs() < 1e-13, "{back:?}");
            // The definition with admittances.
            let source = c(-0.2, 0.5);
            let ys = (c(1.0, 0.0) - source) / (reference + reference.conj() * source);
            let far = power(ys - own.best_admittance());
            let wanted = 1.4 + 12.0 / ys.re * far;
            assert!((own.factor(source) - wanted).abs() < 1e-12);
            // Port 2 gets this much more than a source of the reference alone gives.
            let more = own.waves(&s)[(1, 1)].re / (thermal(T0) * power(s[(1, 0)]));
            assert!((own.factor(ZERO) - 1.0 - more).abs() < 1e-12);
            let moved = own.renormalised(c(75.0, 10.0));
            assert!((moved.best_admittance() - own.best_admittance()).abs() < 1e-15);
        }
    }

    #[test]
    fn the_first_stage_counts_most() {
        // 3 dB and 20 dB of gain, then 10 dB: 1.995 + 9/100.
        let both = cascade_noise(&[(1.995, 100.0), (10.0, 10.0)]);
        assert!((both - 2.085).abs() < 1e-12);
        assert_eq!(cascade_noise(&[]), 1.0);
    }
}
