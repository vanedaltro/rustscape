//! Seas as sums of waves.

use std::f64::consts::PI;

use rustscape_ir::{Diagnostic, Random};

use crate::coefficients::Coefficients;
use crate::fourier::transform;
use crate::numbers::{Complex, real};
use crate::{Spectrum, unusable, wave_number};

/// One wave of a sea. Its height at the origin is
/// `amplitude*cos(frequency*t + phase)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wave {
    /// The angular frequency in rad/s.
    pub frequency: f64,
    /// Half the height from trough to crest, in metres.
    pub amplitude: f64,
    /// The angle at the time zero in radians.
    pub phase: f64,
    /// The direction in which it travels in radians, from `x` towards `y`.
    pub direction: f64,
}

/// One part of a force: `amplitude*cos(frequency*t + phase)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Harmonic {
    /// The angular frequency in rad/s.
    pub frequency: f64,
    /// The largest force in newtons, or moment in newton metres.
    pub amplitude: f64,
    /// The angle at the time zero in radians.
    pub phase: f64,
}

impl Harmonic {
    /// The sum of parts at a time, without a soft start.
    #[must_use]
    pub fn sum(parts: &[Self], time: f64) -> f64 {
        let one = |own: &Self| own.amplitude * libm::cos(own.frequency * time + own.phase);
        total(parts, &one)
    }
}

/// Adds values as a balanced tree, as Scape does with `sum` in a
/// model, so that both have the same bits.
fn total<T>(list: &[T], one: &impl Fn(&T) -> f64) -> f64 {
    match list {
        [] => 0.0,
        [only] => one(only),
        _ => {
            let (left, right) = list.split_at(list.len() / 2);
            total(left, one) + total(right, one)
        }
    }
}

/// What a sea is made of.
#[derive(Debug, Clone, PartialEq)]
pub struct SeaOptions {
    /// The number of waves of an irregular sea.
    pub waves: usize,
    /// The number from which frequencies, phases and directions are drawn. The
    /// same seed gives the same sea on every computer.
    pub seed: u64,
    /// The direction in which the sea travels in radians.
    pub direction: f64,
    /// The exponent `s` of the spreading `cos(angle/2)^(2*s)` around the
    /// direction. Without it, all waves travel in the same direction, as those of
    /// regular and measured seas always do.
    pub spreading: Option<f64>,
    /// The depth of the water in metres; infinite for deep water.
    pub depth: f64,
    /// Gravity in m/s^2.
    pub gravity: f64,
    /// The time in seconds over which height and forces grow from zero.
    pub soft_start: f64,
    /// The lowest angular frequency of an irregular or measured sea.
    pub lowest: f64,
    /// The highest one. Without it, spectra with a peak end at five times its
    /// frequency.
    pub highest: Option<f64>,
}

impl Default for SeaOptions {
    fn default() -> Self {
        Self {
            waves: 200,
            seed: 1,
            direction: 0.0,
            spreading: None,
            depth: f64::INFINITY,
            gravity: 9.81,
            soft_start: 0.0,
            lowest: 0.0,
            highest: None,
        }
    }
}

impl SeaOptions {
    /// Options for bodies with some coefficients: depth, gravity and the
    /// frequencies at which their wave forces are known.
    #[must_use]
    pub fn of(coefficients: &Coefficients) -> Self {
        Self {
            depth: coefficients.depth,
            gravity: coefficients.gravity,
            lowest: coefficients.frequencies.first().copied().unwrap_or(0.0),
            highest: coefficients.frequencies.last().copied(),
            ..Self::default()
        }
    }
}

/// How much a sea looks like an earlier part of itself.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Returns {
    /// The delay in seconds.
    pub after: f64,
    /// The correlation of the height with that before the delay: one for a sea
    /// that repeats, and close to zero for parts that have nothing in common.
    pub likeness: f64,
}

/// A sum of waves.
#[derive(Debug, Clone, PartialEq)]
pub struct Sea {
    /// The waves, in the order of their frequencies.
    pub waves: Vec<Wave>,
    /// The depth of the water in metres.
    pub depth: f64,
    /// Gravity in m/s^2.
    pub gravity: f64,
    /// The time in seconds over which height and forces grow from zero.
    pub soft_start: f64,
    /// The part of the energy of the spectrum or of the measured heights that lies
    /// outside the frequencies of the sea, from 0 to 1.
    pub left_out: f64,
    repeats: Option<f64>,
}

/// The order of the sequences of random numbers, so that a change of one thing
/// leaves the others as they are.
#[derive(Clone, Copy)]
enum Draw {
    Frequency,
    Phase,
    Direction,
    Order,
}

fn draws(seed: u64, what: Draw) -> Random {
    Random::new(seed, what as u64)
}

impl Sea {
    /// A sea of waves that are known one by one, in water with a depth in metres
    /// and with gravity in m/s^2. It has no soft start.
    #[must_use]
    pub fn of(waves: Vec<Wave>, depth: f64, gravity: f64) -> Self {
        let repeats = if let [only] = waves[..] { Some(2.0 * PI / only.frequency) } else { None };
        Self { waves, depth, gravity, soft_start: 0.0, left_out: 0.0, repeats }
    }

    /// One regular wave with a height from trough to crest in metres and a period
    /// in seconds. It has a crest at the origin at the time zero.
    ///
    /// # Errors
    /// Fails if height, period or options have no meaning.
    pub fn regular(height: f64, period: f64, options: &SeaOptions) -> Result<Self, Diagnostic> {
        options.check()?;
        let good = |own: f64| own > 0.0 && own.is_finite();
        if !(height >= 0.0 && height.is_finite() && good(period)) {
            return Err(unusable("a regular wave needs a height and a period above zero"));
        }
        let wave = Wave {
            frequency: 2.0 * PI / period,
            amplitude: 0.5 * height,
            phase: 0.0,
            direction: options.direction,
        };
        Ok(options.sea(vec![wave], 0.0, Some(period)))
    }

    /// An irregular sea with the energy of a spectrum.
    ///
    /// All waves carry the same energy, so they are close together where the
    /// spectrum is high. Each frequency is drawn at random in its part of the
    /// spectrum, so no two waves have a common period, and the sea does not
    /// repeat, as one with equal steps between its frequencies does. Phases are
    /// drawn too. Amplitudes are not, so that the significant height is that of
    /// the spectrum for every seed.
    ///
    /// # Errors
    /// Fails if options have no meaning, or if the spectrum has no energy between
    /// the lowest and the highest frequency.
    pub fn irregular(spectrum: &Spectrum, options: &SeaOptions) -> Result<Self, Diagnostic> {
        options.check()?;
        if options.waves == 0 || options.waves > 100_000 {
            return Err(unusable("a sea has between 1 and 100000 waves"));
        }
        let highest = options.highest.unwrap_or(f64::INFINITY).min(spectrum.highest());
        if options.lowest >= highest {
            return Err(unusable("the spectrum has no energy at the frequencies of the sea"));
        }
        let (places, energy) = spectrum.growth(options.lowest, highest);
        let whole = energy[energy.len() - 1];
        if whole <= 0.0 {
            return Err(unusable("the spectrum has no energy at the frequencies of the sea"));
        }
        let amplitude = (2.0 * whole / real(options.waves)).sqrt();
        let mut frequencies = draws(options.seed, Draw::Frequency);
        let mut phases = draws(options.seed, Draw::Phase);
        let directions = options.directions();
        let waves = directions.into_iter().enumerate().map(|(k, direction)| {
            let part = (real(k) + frequencies.number()) / real(options.waves) * whole;
            Wave {
                frequency: inverse(&places, &energy, part),
                amplitude,
                phase: 2.0 * PI * phases.number(),
                direction,
            }
        });
        let left_out = (1.0 - whole / spectrum.moment(0)).max(0.0);
        let waves: Vec<Wave> = waves.collect();
        // A single wave is a regular one.
        let repeats = if let [only] = waves[..] { Some(2.0 * PI / only.frequency) } else { None };
        Ok(options.sea(waves, left_out, repeats))
    }

    /// The sea of measured heights in metres at the origin with a time step in
    /// seconds, from the time zero on. Between the measured times it goes on
    /// smoothly, and it repeats after the record. The mean height is taken out.
    ///
    /// # Errors
    /// Fails if there are fewer than four heights, if one is not a number, or if
    /// options have no meaning.
    pub fn measured(step: f64, heights: &[f64], options: &SeaOptions) -> Result<Self, Diagnostic> {
        options.check()?;
        let count = heights.len();
        if count < 4 || !heights.iter().all(|own| own.is_finite()) {
            return Err(unusable("a measured sea needs at least four heights, all numbers"));
        }
        if !(step > 0.0 && step.is_finite()) {
            return Err(unusable("the step between measured heights must be above zero"));
        }
        let list: Vec<Complex> = heights.iter().map(|own| Complex::new(*own, 0.0)).collect();
        let length = real(count) * step;
        let highest = options.highest.unwrap_or(f64::INFINITY);
        let (mut waves, mut inside, mut whole) = (Vec::new(), 0.0, 0.0);
        for (k, own) in transform(&list).iter().enumerate().take(count / 2 + 1).skip(1) {
            // The last frequency of an even count stands for itself only.
            let twice = if 2 * k == count { 1.0 } else { 2.0 };
            let amplitude = twice * own.size() / real(count);
            let energy = amplitude * amplitude / twice;
            let frequency = 2.0 * PI * real(k) / length;
            whole += energy;
            if frequency >= options.lowest && frequency <= highest && amplitude > 0.0 {
                inside += energy;
                let (phase, direction) = (own.angle(), options.direction);
                waves.push(Wave { frequency, amplitude, phase, direction });
            }
        }
        if waves.is_empty() {
            return Err(unusable("the heights have no waves at the frequencies of the sea"));
        }
        Ok(options.sea(waves, (1.0 - inside / whole).max(0.0), Some(length)))
    }

    /// The height in metres at the origin.
    #[must_use]
    pub fn height(&self, time: f64) -> f64 {
        let one = |own: &Wave| own.amplitude * libm::cos(own.frequency * time + own.phase);
        total(&self.waves, &one) * soft_start(time, self.soft_start)
    }

    /// The height in metres at a place.
    #[must_use]
    pub fn height_at(&self, time: f64, x: f64, y: f64) -> f64 {
        let one = |own: &Wave| {
            let number = wave_number(own.frequency, self.depth, self.gravity);
            let (sine, cosine) = libm::sincos(own.direction);
            let way = number * (x * cosine + y * sine);
            own.amplitude * libm::cos(own.frequency * time - way + own.phase)
        };
        total(&self.waves, &one) * soft_start(time, self.soft_start)
    }

    /// The force of the sea along one motion of a body, which `place` names as a
    /// row of the coefficients: a part for each wave. It has to be multiplied by
    /// the [`soft_start`] of the sea.
    ///
    /// # Errors
    /// Fails if a wave has a frequency or a direction that the coefficients do
    /// not have, or if their depth or gravity is another one.
    pub fn force(
        &self,
        coefficients: &Coefficients,
        place: usize,
    ) -> Result<Vec<Harmonic>, Diagnostic> {
        #[allow(clippy::float_cmp)]
        let same = |a: f64, b: f64| a == b || (b.is_finite() && (a - b).abs() <= 1e-3 * b.abs());
        if !same(self.depth, coefficients.depth) || !same(self.gravity, coefficients.gravity) {
            return Err(unusable(format!(
                "the sea has the depth {} m and the gravity {} m/s^2, but the coefficients are \
                 for {} m and {} m/s^2",
                self.depth, self.gravity, coefficients.depth, coefficients.gravity
            )));
        }
        let one = |own: &Wave| {
            let force = coefficients.wave_force(place, own.frequency, own.direction)?;
            Ok(Harmonic {
                frequency: own.frequency,
                amplitude: own.amplitude * force.size(),
                phase: own.phase + force.angle(),
            })
        };
        self.waves.iter().map(one).collect()
    }

    /// The significant height in metres that a very long record of it has.
    #[must_use]
    pub fn significant_height(&self) -> f64 {
        4.0 * (0.5 * self.waves.iter().map(|own| own.amplitude * own.amplitude).sum::<f64>()).sqrt()
    }

    /// The time in seconds after which the sea repeats exactly, or nothing if it
    /// does not. A regular wave repeats after its period, and a measured sea after
    /// the length of the record. See also [`Self::returns`].
    #[must_use]
    pub fn repeats_after(&self) -> Option<f64> {
        self.repeats
    }

    /// The correlation of the height with itself some time later.
    #[must_use]
    pub fn likeness(&self, delay: f64) -> f64 {
        let (mut sum, mut whole) = (0.0, 0.0);
        for own in &self.waves {
            let energy = own.amplitude * own.amplitude;
            sum += energy * libm::cos(own.frequency * delay);
            whole += energy;
        }
        if whole > 0.0 { sum / whole } else { 0.0 }
    }

    /// Where the sea is most like an earlier part of itself, up to a delay. Close
    /// delays do not count: waves are always like those just before them.
    ///
    /// With few waves this is large after a short time, and a long simulation
    /// then sees the same sea again and again.
    ///
    /// The work grows with the delay and with the number of waves.
    #[must_use]
    pub fn returns(&self, until: f64) -> Option<Returns> {
        let highest = self.waves.iter().map(|own| own.frequency).fold(0.0, f64::max);
        if self.waves.len() < 2 || !(until > 0.0 && until.is_finite()) || highest <= 0.0 {
            return self.repeats.map(|after| Returns { after, likeness: 1.0 });
        }
        // The slowest beat that can be seen in the shape of the spectrum.
        let (mut mean, mut square, mut whole) = (0.0, 0.0, 0.0);
        for own in &self.waves {
            let energy = own.amplitude * own.amplitude;
            mean += energy * own.frequency;
            square += energy * own.frequency * own.frequency;
            whole += energy;
        }
        let spread = (square / whole - mean / whole * (mean / whole)).max(0.0).sqrt();
        let step = 0.3 / highest;
        let mut delay = 20.0 / spread.max(1e-6 * highest);
        let mut best: Option<Returns> = None;
        while delay <= until {
            let likeness = self.likeness(delay);
            if best.is_none_or(|own| likeness > own.likeness) {
                best = Some(Returns { after: delay, likeness });
            }
            delay += step;
        }
        best
    }
}

/// The factor by which a sea grows from zero at its start to one after `length`
/// seconds, as half a wave of the cosine.
#[must_use]
pub fn soft_start(time: f64, length: f64) -> f64 {
    if time >= length {
        1.0
    } else if time <= 0.0 {
        0.0
    } else {
        0.5 - 0.5 * libm::cos(PI * time / length)
    }
}

impl SeaOptions {
    fn check(&self) -> Result<(), Diagnostic> {
        if !(self.depth > 0.0 && self.gravity > 0.0 && self.gravity.is_finite()) {
            return Err(unusable("depth and gravity must be above zero"));
        }
        if !(self.soft_start >= 0.0 && self.soft_start.is_finite()) {
            return Err(unusable("the time of the soft start must not be negative"));
        }
        let limit = self.highest.unwrap_or(f64::INFINITY);
        if !(self.lowest >= 0.0 && limit > self.lowest && self.direction.is_finite()) {
            return Err(unusable(
                "frequencies must not be negative, and the highest above the lowest",
            ));
        }
        if self.spreading.is_some_and(|own| !(own > 0.0 && own <= 1000.0)) {
            return Err(unusable("the exponent of the spreading is above 0 and at most 1000"));
        }
        Ok(())
    }

    fn sea(&self, waves: Vec<Wave>, left_out: f64, repeats: Option<f64>) -> Sea {
        let Self { depth, gravity, soft_start, .. } = *self;
        Sea { waves, depth, gravity, soft_start, left_out, repeats }
    }

    /// A direction for each wave. Each part of the spreading gets the same number
    /// of waves, in an order that has nothing to do with their frequencies.
    fn directions(&self) -> Vec<f64> {
        const STEPS: usize = 2000;
        let Some(power) = self.spreading else { return vec![self.direction; self.waves] };
        let places: Vec<f64> =
            (0..=STEPS).map(|k| PI * (2.0 * real(k) / real(STEPS) - 1.0)).collect();
        let density = |own: &f64| libm::pow(libm::cos(0.5 * own).max(0.0), 2.0 * power);
        let mut energy = vec![0.0];
        for own in places.windows(2) {
            energy.push(energy[energy.len() - 1] + density(&own[0]) + density(&own[1]));
        }
        let whole = energy[STEPS];
        let mut draws_of = draws(self.seed, Draw::Direction);
        let mut own: Vec<f64> = (0..self.waves)
            .map(|k| {
                let part = (real(k) + draws_of.number()) / real(self.waves) * whole;
                self.direction + inverse(&places, &energy, part)
            })
            .collect();
        let mut order = draws(self.seed, Draw::Order);
        for k in (1..own.len()).rev() {
            let other = order.bits() % (k as u64 + 1);
            own.swap(k, usize::try_from(other).unwrap_or(0));
        }
        own
    }
}

/// The place at which a growing list reaches a value.
fn inverse(places: &[f64], energy: &[f64], value: f64) -> f64 {
    let above = energy.partition_point(|own| *own <= value).clamp(1, energy.len() - 1);
    let (from, to) = (energy[above - 1], energy[above]);
    let part = if to > from { ((value - from) / (to - from)).clamp(0.0, 1.0) } else { 0.0 };
    places[above - 1] + (places[above] - places[above - 1]) * part
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Four times the standard deviation of the height.
    fn height(sea: &Sea, step: f64, count: usize) -> f64 {
        let list: Vec<f64> = (0..count).map(|k| sea.height(real(k) * step)).collect();
        let mean = list.iter().sum::<f64>() / real(count);
        4.0 * (list.iter().map(|own| (own - mean) * (own - mean)).sum::<f64>() / real(count)).sqrt()
    }

    #[test]
    fn irregular_seas_have_the_height_of_their_spectrum() {
        // The scenario of the specification: a thousand peak periods.
        let period = 8.0;
        for sharpness in [1.0, 3.3] {
            let spectrum = Spectrum::jonswap(2.5, period, sharpness).unwrap();
            for seed in 0..6 {
                let options = SeaOptions { seed, ..SeaOptions::default() };
                let sea = Sea::irregular(&spectrum, &options).unwrap();
                let own = height(&sea, 0.5, 16_000);
                assert!((own / 2.5 - 1.0).abs() < 0.03, "{own}");
                assert!((sea.significant_height() / 2.5 - 1.0).abs() < 0.002);
                assert!(sea.left_out > 0.0 && sea.left_out < 0.0025, "{}", sea.left_out);
            }
        }
    }

    #[test]
    fn the_spectrum_comes_back_from_the_heights() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let options = SeaOptions { waves: 1000, seed: 5, ..SeaOptions::default() };
        let sea = Sea::irregular(&spectrum, &options).unwrap();
        let heights: Vec<f64> = (0..32_768).map(|k| sea.height(0.5 * real(k))).collect();
        let own = Spectrum::from_heights(0.5, &heights, 255).unwrap();
        assert!((own.significant_height() / 2.5 - 1.0).abs() < 0.03);
        assert!((own.energy_period() / spectrum.energy_period() - 1.0).abs() < 0.02);
        assert!((own.crossing_period() / spectrum.crossing_period() - 1.0).abs() < 0.02);
        // The energy in bands, each with several values of the estimate.
        let band = |own: &Spectrum, from: f64, to: f64| own.growth(from, to).1.pop().unwrap();
        for (from, to) in [(0.55, 0.75), (0.75, 0.9), (0.9, 1.1), (1.1, 1.5), (1.5, 2.5)] {
            let ratio = band(&own, from, to) / band(&spectrum, from, to);
            assert!((ratio - 1.0).abs() < 0.12, "{from} {to} {ratio}");
        }
    }

    #[test]
    fn a_seed_gives_one_sea() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let sea = |seed| {
            Sea::irregular(&spectrum, &SeaOptions { seed, ..SeaOptions::default() }).unwrap()
        };
        assert_eq!(sea(7), sea(7));
        assert_ne!(sea(7), sea(8));
        // The bits are the same on every system and in every version.
        assert_eq!(sea(7).height(100.0).to_bits(), 4_599_314_837_273_148_255);
    }

    #[test]
    fn regular_waves() {
        let options = SeaOptions { direction: 0.5, soft_start: 20.0, ..SeaOptions::default() };
        let sea = Sea::regular(2.0, 6.0, &options).unwrap();
        assert_eq!(sea.repeats_after(), Some(6.0));
        assert!((sea.height(60.0) - 1.0).abs() < 1e-12);
        assert!((sea.height(63.0) + 1.0).abs() < 1e-12);
        assert!(
            sea.height(0.0) == 0.0 && (sea.height(12.0) - soft_start(12.0, 20.0)).abs() < 1e-12
        );
        // A crest moves with the speed w/k in the direction of the wave.
        let speed = 2.0 * PI / 6.0 / wave_number(2.0 * PI / 6.0, f64::INFINITY, 9.81);
        let way = speed * 2.0;
        let own = sea.height_at(62.0, way * libm::cos(0.5), way * libm::sin(0.5));
        assert!((own - 1.0).abs() < 1e-9);
    }

    #[test]
    fn measured_heights_come_back() {
        for count in [100_usize, 101] {
            let heights: Vec<f64> =
                (0..count).map(|k| real(k * k % 13) / 13.0 + real(k % 5) / 7.0).collect();
            let mean = heights.iter().sum::<f64>() / real(count);
            let sea = Sea::measured(0.25, &heights, &SeaOptions::default()).unwrap();
            for (k, own) in heights.iter().enumerate() {
                assert!((sea.height(0.25 * real(k)) - (own - mean)).abs() < 1e-11);
            }
            assert_eq!(sea.repeats_after(), Some(0.25 * real(count)));
            assert!(sea.left_out < 1e-12);
            let less = SeaOptions { highest: Some(3.0), ..SeaOptions::default() };
            let less = Sea::measured(0.25, &heights, &less).unwrap();
            assert!(less.left_out > 0.1 && less.left_out < 1.0);
        }
    }

    #[test]
    fn seas_do_not_repeat() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let sea = Sea::irregular(&spectrum, &SeaOptions::default()).unwrap();
        assert_eq!(sea.repeats_after(), None);
        // Three hours.
        let own = sea.returns(10_800.0).unwrap();
        assert!(own.likeness < 0.45, "{own:?}");
        // Five waves are soon like before.
        let few = SeaOptions { waves: 5, ..SeaOptions::default() };
        let few = Sea::irregular(&spectrum, &few).unwrap().returns(10_800.0).unwrap();
        assert!(few.likeness > 0.9, "{few:?}");
        // Equal steps between frequencies repeat after 2*pi/step.
        let mut equal = sea.clone();
        for (k, wave) in equal.waves.iter_mut().enumerate() {
            wave.frequency = 0.4 + 0.01 * real(k);
        }
        let own = equal.returns(1000.0).unwrap();
        assert!(own.likeness > 0.99 && (own.after - 200.0 * PI).abs() < 1.0, "{own:?}");
    }

    #[test]
    fn a_sea_of_one_wave_repeats() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let one = SeaOptions { waves: 1, ..SeaOptions::default() };
        let sea = Sea::irregular(&spectrum, &one).unwrap();
        let period = sea.repeats_after().unwrap();
        assert!((sea.height(3.0 + period) - sea.height(3.0)).abs() < 1e-12);
    }

    #[test]
    fn directions_spread_around_the_sea() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let options = SeaOptions {
            waves: 2000,
            direction: 0.3,
            spreading: Some(10.0),
            ..SeaOptions::default()
        };
        let sea = Sea::irregular(&spectrum, &options).unwrap();
        // The mean of cos(angle) is s/(s + 1) for this spreading.
        let mean = |own: &[Wave]| {
            own.iter().map(|own| libm::cos(own.direction - 0.3)).sum::<f64>() / real(own.len())
        };
        assert!((mean(&sea.waves) - 10.0 / 11.0).abs() < 1e-3);
        // It has nothing to do with the frequency.
        assert!((mean(&sea.waves[..500]) - 10.0 / 11.0).abs() < 0.02);
        let sine: f64 = sea.waves.iter().map(|own| libm::sin(own.direction - 0.3)).sum();
        assert!(sine.abs() / 2000.0 < 1e-3);
    }

    #[test]
    fn options_without_meaning() {
        let spectrum = Spectrum::jonswap(2.5, 8.0, 3.3).unwrap();
        let bad = |change: &dyn Fn(&mut SeaOptions)| {
            let mut own = SeaOptions::default();
            change(&mut own);
            assert!(Sea::irregular(&spectrum, &own).is_err());
        };
        bad(&|own| own.waves = 0);
        bad(&|own| own.depth = 0.0);
        bad(&|own| own.gravity = f64::NAN);
        bad(&|own| own.soft_start = -1.0);
        bad(&|own| own.spreading = Some(0.0));
        bad(&|own| own.lowest = 9.0);
        bad(&|own| own.highest = Some(0.0));
        assert!(Sea::regular(1.0, 0.0, &SeaOptions::default()).is_err());
        assert!(Sea::measured(0.1, &[1.0, f64::NAN, 0.0, 0.0], &SeaOptions::default()).is_err());
    }
}
