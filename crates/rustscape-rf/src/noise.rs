//! How much noise a two-port adds.

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::matrix::{Matrix, ZERO, power, size};
use crate::unusable;

/// The temperature in K for which noise figures are defined.
pub const T0: f64 = 290.0;

/// The constant of Boltzmann in J/K, which is exact.
const BOLTZMANN: f64 = 1.380_649e-23;

/// The noise of a two-port at one frequency, for any source at its input.
///
/// A source is described by the wave `g` that it sends back for one of size one
/// from the input. At 290 K, the noise factor with it is
/// `minimum + growth * |g - best_source|^2 / (1 - |g|^2)`. This is the same as the
/// usual `minimum + resistance / Re(Y) * |Y - best_admittance|^2` with admittances,
/// but it also exists for a two-port that only adds a current, whose resistance is
/// zero and whose best source is a short circuit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseParameters {
    /// The least noise factor, as a ratio.
    pub minimum: f64,
    /// The wave that the source with the least noise sends back, for `reference`.
    pub best_source: Complex,
    /// How fast the noise factor grows away from the best source.
    pub growth: f64,
    /// The reference impedance of the input in ohms.
    pub reference: Complex,
}

impl NoiseParameters {
    /// The parameters with the equivalent noise resistance in ohms, as files and
    /// data sheets have them.
    ///
    /// # Errors
    ///
    /// Fails if a number is not possible, or if the best source is a short circuit,
    /// for which a resistance says nothing.
    pub fn new(
        minimum: f64,
        best_source: Complex,
        resistance: f64,
        reference: Complex,
    ) -> Result<Self, Diagnostic> {
        let below = power(reference + reference.conj() * best_source);
        let growth = 4.0 * reference.re * resistance / below;
        let good = minimum >= 1.0
            && resistance >= 0.0
            && reference.re > 0.0
            && power(best_source) <= 1.0 + 1e-12
            && [minimum, growth, reference.im, best_source.im].iter().all(|own| own.is_finite());
        if !good {
            return Err(unusable("these noise parameters are not possible").help(
                "the least factor is at least 1, the resistance at least 0, and the best source \
                 passive and no short circuit",
            ));
        }
        Ok(Self { minimum, best_source, growth, reference })
    }

    /// Finds the parameters from the S-parameters of a two-port and the noise
    /// waves that leave its ports while none come in. `waves` has the mean of
    /// `c(i) conj(c(j))` for positive frequencies in W/Hz.
    ///
    /// # Errors
    ///
    /// Fails if nothing passes from port 1 to port 2, or if sizes do not fit.
    pub fn from_waves(s: &Matrix, waves: &Matrix, reference: Complex) -> Result<Self, Diagnostic> {
        let fits = |own: &Matrix| (own.rows(), own.columns()) == (2, 2) && own.is_finite();
        if !(fits(s) && fits(waves) && reference.re > 0.0 && reference.is_finite()) {
            return Err(unusable("noise parameters need two ports with finite numbers"));
        }
        let through = s[(1, 0)];
        if through == ZERO {
            return Err(Diagnostic::error("no-noise-figure", "nothing passes the two-port"));
        }
        // The same two-port without noise needs a wave `x` into port 1 and one `y`
        // out of it: c2 = -S21 x and c1 = y - S11 x.
        let x = [ZERO, -(Complex::from(1.0) / through)];
        let y = [Complex::from(1.0), -(s[(0, 0)] / through)];
        let mean = |x: &[Complex; 2], y: &[Complex; 2]| {
            let mut sum = ZERO;
            for (a, x) in x.iter().enumerate() {
                for (b, y) in y.iter().enumerate() {
                    sum += *x * waves[(a, b)] * y.conj();
                }
            }
            sum * (1.0 / thermal(T0))
        };
        // F - 1 = <|x - g y|^2> / (1 - |g|^2), whose least value is a root.
        let (xx, yy, xy) = (mean(&x, &x).re, mean(&y, &y).re, mean(&x, &y));
        let (both, cross) = (xx + yy, 2.0 * size(xy));
        let root = ((both - cross) * (both + cross)).max(0.0).sqrt();
        let growth = f64::midpoint(both, root);
        let best_source = if growth > 0.0 { xy * (1.0 / growth) } else { ZERO };
        let minimum = 1.0 + f64::midpoint(xx - yy, root).max(0.0);
        let own = Self { minimum, best_source, growth, reference };
        if own.minimum.is_finite() && own.growth.is_finite() && best_source.is_finite() {
            return Ok(own);
        }
        Err(Diagnostic::error("no-noise-figure", "almost nothing passes the two-port"))
    }

    /// The equivalent noise resistance in ohms.
    #[must_use]
    pub fn resistance(&self) -> f64 {
        let z = self.reference;
        self.growth * power(z + z.conj() * self.best_source) / (4.0 * z.re)
    }

    /// The admittance in 1/ohm of the source that gives the least noise. It is
    /// not finite for a short circuit.
    #[must_use]
    pub fn best_admittance(&self) -> Complex {
        let z = self.reference;
        (Complex::from(1.0) - self.best_source) / (z + z.conj() * self.best_source)
    }

    /// The noise factor for a source that sends back this part of a wave, as a
    /// ratio. It is infinite for a source without resistance.
    #[must_use]
    pub fn factor(&self, source: Complex) -> f64 {
        let above = self.growth * power(source - self.best_source);
        let below = 1.0 - power(source);
        if above == 0.0 {
            self.minimum
        } else if below > 0.0 {
            self.minimum + above / below
        } else {
            f64::INFINITY
        }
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
    /// is at most four times the resistance times the conductance of the best
    /// source, or the noise with some sources would be below zero.
    #[must_use]
    pub fn is_possible(&self) -> bool {
        let most = self.growth * (1.0 - power(self.best_source));
        self.minimum >= 1.0 && self.minimum - 1.0 <= most + 1e-6 * (1.0 + self.growth)
    }

    /// The same two-port for another reference impedance of its input.
    #[must_use]
    pub fn renormalised(&self, reference: Complex) -> Self {
        let z = self.reference;
        if z == reference {
            return *self;
        }
        let above = Complex::from(1.0) - self.best_source;
        let below = z + z.conj() * self.best_source;
        let far = below + above * reference.conj();
        Self {
            best_source: (below - above * reference) / far,
            growth: self.growth * power(far) / (4.0 * z.re * reference.re),
            reference,
            ..*self
        }
    }

    /// The noise waves that leave a two-port with these S-parameters, for the
    /// reference of its input: the opposite of [`from_waves`](Self::from_waves).
    #[must_use]
    pub fn waves(&self, s: &Matrix) -> Matrix {
        let least = self.minimum - 1.0;
        let xx = Complex::from(self.growth * power(self.best_source) + least);
        let yy = Complex::from(self.growth - least);
        let xy = self.best_source * self.growth;
        let (s11, s21) = (s[(0, 0)], s[(1, 0)]);
        let (one, zero) = (Complex::from(1.0), ZERO);
        // Both waves as sums of x and y.
        let waves = [[-s11, one], [-s21, zero]];
        let own = [[xx, xy], [xy.conj(), yy]];
        let mut found = Matrix::zeros(2, 2);
        for (row, p) in waves.iter().enumerate() {
            for (column, q) in waves.iter().enumerate() {
                for a in 0..2 {
                    for b in 0..2 {
                        found[(row, column)] += p[a] * own[a][b] * q[b].conj() * thermal(T0);
                    }
                }
            }
        }
        found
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
            let best = c(0.3, 0.35);
            let own = NoiseParameters::new(1.4, best, 12.0, reference).unwrap();
            assert!(own.is_possible() && (own.resistance() - 12.0).abs() < 1e-13);
            let back = NoiseParameters::from_waves(&s, &own.waves(&s), reference).unwrap();
            assert!((back.minimum - 1.4).abs() < 1e-13, "{back:?}");
            assert!((back.resistance() - 12.0).abs() < 1e-12, "{back:?}");
            assert!((back.best_source - best).abs() < 1e-13, "{back:?}");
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
            assert!((moved.resistance() - 12.0).abs() < 1e-12);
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
