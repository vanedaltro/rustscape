//! How the energy of a sea is spread over frequencies.

use std::f64::consts::PI;

use rustscape_ir::Diagnostic;

use crate::coefficients::between;
use crate::fourier::transform;
use crate::numbers::{Complex, real};
use crate::unusable;

/// The density of the energy of waves over the angular frequency.
///
/// It has one side, so its integral over all positive frequencies is the
/// variance of the height `m0`, and the significant height is `4*sqrt(m0)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Spectrum {
    shape: Shape,
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// A peak with a tail that falls with the fifth power of the frequency.
    Peak {
        height: f64,
        /// The angular frequency of the peak.
        peak: f64,
        /// How much higher the peak is than that of a fully grown sea.
        sharpness: f64,
        /// What makes the significant height exact.
        factor: f64,
    },
    Table {
        frequencies: Vec<f64>,
        densities: Vec<f64>,
    },
}

/// The end of the range over which peaks are integrated, as the logarithm of
/// the frequency over that of the peak. The rest is known exactly.
const END: f64 = 4.0;

impl Spectrum {
    /// The spectrum of Pierson and Moskowitz for a fully grown sea, given by its
    /// significant height in metres and the period of its peak in seconds.
    ///
    /// # Errors
    /// Fails if one of them is not a number above zero.
    pub fn pierson_moskowitz(height: f64, period: f64) -> Result<Self, Diagnostic> {
        Self::jonswap(height, period, 1.0)
    }

    /// The JONSWAP spectrum for a sea that still grows. `sharpness` is its factor
    /// gamma, usually 3.3, and 1 gives the spectrum of Pierson and Moskowitz.
    ///
    /// The spectrum is scaled so that its significant height is `height`. The
    /// usual formula does that only nearly.
    ///
    /// # Errors
    /// Fails if height or period are not above zero, or `sharpness` is not
    /// between 1 and 20.
    pub fn jonswap(height: f64, period: f64, sharpness: f64) -> Result<Self, Diagnostic> {
        let good = |own: f64| own > 0.0 && own.is_finite();
        if !good(height) || !good(period) {
            return Err(unusable("significant height and peak period must be above zero"));
        }
        if !(1.0..=20.0).contains(&sharpness) {
            return Err(unusable("the factor gamma of a JONSWAP spectrum is between 1 and 20"));
        }
        let peak = 2.0 * PI / period;
        let shape = |factor| Shape::Peak { height, peak, sharpness, factor };
        let own = Self { shape: shape(1.0) };
        let factor = if sharpness > 1.0 { height * height / 16.0 / own.moment(0) } else { 1.0 };
        Ok(Self { shape: shape(factor) })
    }

    /// A spectrum from densities in m^2/(rad/s) at angular frequencies in rad/s.
    /// It is a straight line between them, and zero outside.
    ///
    /// # Errors
    /// Fails if the frequencies do not grow from zero or above, or a density is
    /// negative.
    pub fn table(frequencies: &[f64], densities: &[f64]) -> Result<Self, Diagnostic> {
        if frequencies.len() != densities.len() || frequencies.len() < 2 {
            return Err(unusable(
                "a spectrum needs as many densities as frequencies, at least two",
            ));
        }
        let grows = frequencies.windows(2).all(|own| own[0] < own[1]);
        if !grows || frequencies[0] < 0.0 || !frequencies[frequencies.len() - 1].is_finite() {
            return Err(unusable("the frequencies of a spectrum must grow from zero or above"));
        }
        if !densities.iter().all(|own| *own >= 0.0 && own.is_finite()) {
            return Err(unusable("the densities of a spectrum must not be negative"));
        }
        if densities.iter().all(|own| *own == 0.0) {
            return Err(unusable("the spectrum has no energy"));
        }
        let (frequencies, densities) = (frequencies.to_vec(), densities.to_vec());
        Ok(Self { shape: Shape::Table { frequencies, densities } })
    }

    /// The spectrum of measured heights in metres with a time step in seconds.
    ///
    /// The heights are cut into `pieces` that overlap by half, and the mean of
    /// their spectra is taken (Welch). More pieces give a smoother spectrum with
    /// fewer frequencies.
    ///
    /// # Errors
    /// Fails if there are fewer than eight heights in a piece, or a height is not
    /// a number.
    pub fn from_heights(step: f64, heights: &[f64], pieces: usize) -> Result<Self, Diagnostic> {
        let length = 2 * heights.len() / pieces.saturating_add(1);
        if pieces == 0 || length < 8 {
            return Err(unusable("each piece needs at least eight heights"));
        }
        if !(step > 0.0 && step.is_finite() && heights.iter().all(|own| own.is_finite())) {
            return Err(unusable(
                "heights and their step must be numbers, and the step above zero",
            ));
        }
        let window: Vec<f64> =
            (0..length).map(|n| 0.5 - 0.5 * libm::cos(2.0 * PI * real(n) / real(length))).collect();
        let whole: f64 = window.iter().map(|own| own * own).sum();
        let last = length / 2;
        let mut densities = vec![0.0; last + 1];
        for piece in 0..pieces {
            let part = &heights[piece * (length / 2)..][..length];
            let mean = part.iter().sum::<f64>() / real(length);
            let weighted: Vec<Complex> = part
                .iter()
                .zip(&window)
                .map(|(own, weight)| Complex::new((own - mean) * weight, 0.0))
                .collect();
            for (own, value) in densities.iter_mut().zip(transform(&weighted)) {
                *own += value.square() * step / (PI * whole * real(pieces));
            }
        }
        // The window mixes the mean into the first value.
        densities[0] = 0.0;
        let frequencies: Vec<f64> =
            (0..=last).map(|k| 2.0 * PI * real(k) / (real(length) * step)).collect();
        Self::table(&frequencies, &densities)
    }

    /// The density in m^2/(rad/s) at an angular frequency.
    #[must_use]
    pub fn density(&self, frequency: f64) -> f64 {
        match &self.shape {
            Shape::Peak { height, peak, .. } => {
                height * height / 16.0 / peak * self.form(frequency / peak)
            }
            Shape::Table { frequencies, densities } => match between(frequencies, frequency) {
                Some((low, 0.0)) => densities[low],
                Some((low, part)) => densities[low] * (1.0 - part) + densities[low + 1] * part,
                None => 0.0,
            },
        }
    }

    /// A peak at one whose integral is one.
    fn form(&self, place: f64) -> f64 {
        let Shape::Peak { sharpness, factor, .. } = &self.shape else { return 0.0 };
        if place <= 0.0 {
            return 0.0;
        }
        let square = 1.0 / (place * place);
        let fall = square * square;
        let mut own = 5.0 * fall / place * libm::exp(-1.25 * fall) * factor;
        if *sharpness > 1.0 {
            let width = if place > 1.0 { 0.09 } else { 0.07 };
            let away = (place - 1.0) / width;
            own *= libm::pow(*sharpness, libm::exp(-0.5 * away * away));
        }
        own
    }

    /// The integral of the density times a power of the frequency over all
    /// frequencies. Powers above three have none for spectra with a peak, whose
    /// tail is too strong, and give infinity.
    #[must_use]
    pub fn moment(&self, power: i32) -> f64 {
        let raise = |own: f64| libm::pow(own, f64::from(power));
        match &self.shape {
            Shape::Peak { height, peak, factor, .. } => {
                if power > 3 {
                    return f64::INFINITY;
                }
                let inside = |own: f64| {
                    let place = libm::exp(own);
                    self.form(place) * raise(place) * place
                };
                // Below, the spectrum is zero. The widths differ on both sides of
                // the peak.
                let sum = simpson(-1.6, 0.0, 1600, inside) + simpson(0.0, END, 4000, inside);
                let rest =
                    5.0 * factor * libm::exp((f64::from(power) - 4.0) * END) / f64::from(4 - power);
                (sum + rest) * height * height / 16.0 * raise(*peak)
            }
            Shape::Table { frequencies, .. } => frequencies
                .windows(2)
                .map(|own| {
                    // A negative power of zero has no value.
                    let from = if power < 0 { own[0].max(1e-9 * own[1]) } else { own[0] };
                    simpson(from, own[1], 16, |own| self.density(own) * raise(own))
                })
                .sum(),
        }
    }

    /// The significant height in metres, `4*sqrt(m0)`.
    #[must_use]
    pub fn significant_height(&self) -> f64 {
        4.0 * self.moment(0).sqrt()
    }

    /// The period in seconds of a regular wave with the same height and power in
    /// deep water, `2*pi*m(-1)/m(0)`.
    #[must_use]
    pub fn energy_period(&self) -> f64 {
        2.0 * PI * self.moment(-1) / self.moment(0)
    }

    /// The mean time in seconds between two upward crossings of the mean level,
    /// `2*pi*sqrt(m(0)/m(2))`.
    #[must_use]
    pub fn crossing_period(&self) -> f64 {
        2.0 * PI * (self.moment(0) / self.moment(2)).sqrt()
    }

    /// The period in seconds with the largest density.
    #[must_use]
    pub fn peak_period(&self) -> f64 {
        let peak = match &self.shape {
            Shape::Peak { peak, .. } => *peak,
            Shape::Table { frequencies, densities } => {
                let mut most = 0;
                for (k, own) in densities.iter().enumerate() {
                    if *own > densities[most] {
                        most = k;
                    }
                }
                frequencies[most]
            }
        };
        2.0 * PI / peak
    }

    /// The highest frequency that a sea needs: that of a table, or five times
    /// that of the peak, above which there is 0.2 percent of the energy.
    pub(crate) fn highest(&self) -> f64 {
        match &self.shape {
            Shape::Peak { peak, .. } => 5.0 * peak,
            Shape::Table { frequencies, .. } => frequencies[frequencies.len() - 1],
        }
    }

    /// Places between two frequencies, and the energy up to each of them.
    pub(crate) fn growth(&self, from: f64, to: f64) -> (Vec<f64>, Vec<f64>) {
        const STEPS: usize = 4000;
        let mut places: Vec<f64> =
            (0..=STEPS).map(|k| from + (to - from) * real(k) / real(STEPS)).collect();
        if let Shape::Table { frequencies, .. } = &self.shape {
            places.extend(frequencies.iter().filter(|own| from < **own && **own < to));
            places.sort_by(f64::total_cmp);
            places.dedup();
        }
        let mut sum = 0.0;
        let mut energy = vec![0.0];
        for own in places.windows(2) {
            sum += simpson(own[0], own[1], 2, |own| self.density(own));
            energy.push(sum);
        }
        (places, energy)
    }
}

/// The integral by parabolas through an even number of steps.
fn simpson(from: f64, to: f64, steps: usize, own: impl Fn(f64) -> f64) -> f64 {
    let step = (to - from) / real(steps);
    let mut sum = own(from) + own(to);
    for k in 1..steps {
        sum += own(from + step * real(k)) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    sum * step / 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a} {b}");
    }

    #[test]
    fn moments_of_a_fully_grown_sea() {
        // Exact integrals of the formula, with gamma(3/4), gamma(5/4) and
        // gamma(1/2).
        let own = Spectrum::pierson_moskowitz(2.5, 8.0).unwrap();
        let peak = 2.0 * PI / 8.0;
        let energy = 2.5 * 2.5 / 16.0;
        near(own.moment(0), energy, 1e-10);
        near(own.significant_height(), 2.5, 1e-10);
        let root = 1.25_f64.sqrt();
        near(own.moment(2), energy * peak * peak * root * PI.sqrt(), 1e-9);
        near(own.moment(1), energy * peak * root.sqrt() * 1.225_416_702_465_177_6, 1e-9);
        near(own.moment(-1), energy / peak / root.sqrt() * 0.906_402_477_055_477, 1e-9);
        assert!(own.moment(4).is_infinite());
        // The well-known ratios of the periods.
        near(own.energy_period() / own.peak_period(), 0.857, 1e-3);
        near(own.crossing_period() / own.peak_period(), 0.710, 1e-3);
    }

    #[test]
    fn a_growing_sea_has_its_height() {
        for sharpness in [1.0, 2.0, 3.3, 7.0] {
            let own = Spectrum::jonswap(4.0, 10.0, sharpness).unwrap();
            near(own.significant_height(), 4.0, 1e-10);
            let peak = own.density(2.0 * PI / 10.0);
            assert!(own.density(0.6) < peak && own.density(0.66) < peak);
            // The usual approximation of the factor.
            let usual = 1.0 - 0.287 * libm::log(sharpness);
            let shape = own.density(2.0 * PI / 10.0)
                / Spectrum::pierson_moskowitz(4.0, 10.0).unwrap().density(2.0 * PI / 10.0)
                / sharpness;
            near(shape, usual, 0.02);
        }
    }

    #[test]
    fn a_table_has_the_moments_of_its_lines() {
        let own = Spectrum::table(&[1.0, 2.0, 3.0], &[0.0, 1.0, 0.0]).unwrap();
        near(own.moment(0), 1.0, 1e-14);
        near(own.moment(1), 2.0, 1e-14);
        near(own.moment(2), 4.0 + 1.0 / 6.0, 1e-14);
        assert!(own.density(0.5) == 0.0 && own.density(3.5) == 0.0);
        near(own.peak_period(), PI, 1e-15);
    }

    #[test]
    fn arguments_without_meaning() {
        assert!(Spectrum::pierson_moskowitz(0.0, 8.0).is_err());
        assert!(Spectrum::pierson_moskowitz(1.0, f64::NAN).is_err());
        assert!(Spectrum::jonswap(1.0, 8.0, 0.5).is_err());
        assert!(Spectrum::table(&[1.0, 1.0], &[1.0, 1.0]).is_err());
        assert!(Spectrum::table(&[1.0, 2.0], &[1.0, -1.0]).is_err());
        assert!(Spectrum::table(&[1.0, 2.0], &[0.0, 0.0]).is_err());
        assert!(Spectrum::from_heights(0.1, &[0.0; 10], 3).is_err());
        assert!(Spectrum::from_heights(0.1, &[0.0; 10], usize::MAX).is_err());
    }
}
