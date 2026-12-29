//! A piece of a line over time.
//!
//! Each mode of the line is a two-port that looks the same from both ends. With a
//! reference `Z` close to its impedance and its travel time `T`, two numbers say all:
//!
//! ```text
//! S11 = A - D exp(-2 s T)     what comes back: at once, and from the far end
//! S21 = B exp(-s T)           what arrives
//! ```
//!
//! `A`, `B` and `D` are smooth, so a few fractions with common poles follow them.
//! They have no loops, so their poles alone make the model stable. Taking the delay
//! out before a fit is the idea of the model of lines by A. Morched, B. Gustavsen and
//! M. Tartibi (1999). That one describes waves and their impedance, whose small errors
//! grow without limit towards constant voltages; these S-parameters have no such place.

use std::f64::consts::{PI, TAU};

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::modes::{Modes, Real};
use super::{Line, check_length, root, spread};
use crate::fit::{Fractions, Samples};
use crate::matrix::{Matrix, ONE, ZERO, size};
use crate::network::{Ends, Network};
use crate::unusable;

/// Points of the search for one mode with equal factors and with equal steps.
const POINTS: (usize, usize) = (200, 400);

/// How often a constant voltage counts in the search, since cables carry supplies.
const REST: usize = 200;

/// The most angles that a check of one mode looks at.
const MOST_ANGLES: f64 = 60_000.0;

/// The most waves on a line for which a wider search is worth its time.
const MOST_TURNS: f64 = 8.0;

/// How closely a [`LineModel`] follows a line.
#[derive(Debug, Clone, PartialEq)]
pub struct LineOptions {
    /// The highest frequency in Hz that matters. The model has values beyond it, but
    /// they are only like those of the line.
    pub highest: f64,
    /// The largest difference that an S-parameter may have up to there, at least 1e-6,
    /// for ports with the impedances of the conductors.
    pub error: f64,
    /// The most poles of each mode. Each needs a state at both ends.
    pub poles: usize,
}

impl LineOptions {
    /// The usual error of 0.001 up to a frequency in Hz, with up to 30 poles.
    #[must_use]
    pub fn up_to(highest: f64) -> Self {
        Self { highest, error: 1e-3, poles: 30 }
    }
}

/// A piece of a line for analyses over time, with delays. It is causal and passive.
/// Without losses it is exact.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct LineModel {
    /// The largest difference between an S-parameter and the line.
    pub error: f64,
    /// The frequency in Hz where it is.
    pub worst: f64,
    /// The highest frequency in Hz for which the error counts.
    pub highest: f64,
    /// The delay in seconds of each mode, between two ends.
    pub delays: Vec<f64>,
    pub(super) modes: Modes,
    pub(super) parts: Vec<Part>,
    natural: Vec<f64>,
}

/// One mode over time.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Part {
    pub impedance: f64,
    pub delay: f64,
    /// Poles in radians per second, of pairs the one with an imaginary part above zero.
    pub poles: Vec<Complex>,
    /// The residues of `A`, `B` and `D` for each pole, and what they are at infinity.
    pub residues: Vec<[Complex; 3]>,
    pub direct: [f64; 3],
}

/// One mode at one frequency.
struct Values {
    turn: f64,
    /// What comes back and what arrives.
    back: Complex,
    through: Complex,
}

impl Part {
    /// `A`, `B` and `D` at an angular frequency.
    fn smooth(&self, turn: f64) -> [Complex; 3] {
        let s = Complex::new(0.0, turn);
        let mut own = self.direct.map(Complex::from);
        for (pole, residues) in self.poles.iter().zip(&self.residues) {
            for (sum, r) in own.iter_mut().zip(residues) {
                *sum += *r / (s - *pole);
                if pole.im > 0.0 {
                    *sum += r.conj() / (s - pole.conj());
                }
            }
        }
        own
    }

    fn joined([a, b, d]: [Complex; 3], angle: f64) -> (Complex, Complex) {
        let lag = turned(angle);
        (a - d * lag * lag, b * lag)
    }

    /// What comes back and what arrives.
    fn at(&self, turn: f64) -> (Complex, Complex) {
        Self::joined(self.smooth(turn), turn * self.delay)
    }

    /// The largest gain at all frequencies, where `known` are those that matter.
    fn largest(&self, known: &[Values]) -> f64 {
        let gain =
            |(back, through): (Complex, Complex)| size(back + through).max(size(back - through));
        let within: Vec<f64> = known.iter().map(|own| own.turn).collect();
        let within = highest(&within, &|turn| gain(self.at(turn)));
        // Beyond, the angle of the delay turns so fast that every one occurs. Half a
        // turn is enough, since the sum and the difference change places.
        let angles: Vec<f64> = (0..=32).map(|k| PI * f64::from(k) / 32.0).collect();
        let every =
            |smooth: [Complex; 3]| highest(&angles, &|angle| gain(Self::joined(smooth, angle)));
        let top = known.last().map_or(1.0, |own| own.turn);
        let beyond: Vec<f64> = spread(top, 1e4 * top, 400, true).collect();
        let beyond = highest(&beyond, &|turn| every(self.smooth(turn)));
        within.max(beyond).max(every(self.direct.map(Complex::from)))
    }

    /// The largest difference from a mode, and where.
    fn error(&self, known: &[Values]) -> (f64, f64) {
        let one = |own: &Values| {
            let (back, through) = self.at(own.turn);
            (size(back - own.back).max(size(through - own.through)), own.turn)
        };
        known.iter().map(one).fold((0.0, 0.0), |a, b| if b.0 > a.0 || b.0.is_nan() { b } else { a })
    }

    fn scaled(mut self, factor: f64) -> Self {
        self.direct = self.direct.map(|own| own * factor);
        self.residues.iter_mut().flatten().for_each(|own| *own = *own * factor);
        self
    }
}

/// The largest value of a function, from its values at places so close that it has one
/// peak between three of them. Peaks that could be the largest are followed to their
/// tops.
fn highest(places: &[f64], of: &dyn Fn(f64) -> f64) -> f64 {
    let values: Vec<f64> = places.iter().map(|own| of(*own)).collect();
    let most = values.iter().copied().fold(0.0, f64::max);
    let mut top = most;
    for k in 0..places.len() {
        let (before, after) = (k.saturating_sub(1), (k + 1).min(places.len() - 1));
        if values[k] < 0.99 * most || values[k] < values[before] || values[k] < values[after] {
            continue;
        }
        let (mut low, mut high) = (places[before], places[after]);
        for _ in 0..24 {
            let third = (high - low) / 3.0;
            let (a, b) = (of(low + third), of(high - third));
            top = top.max(a).max(b);
            if a < b { low += third } else { high -= third }
        }
    }
    top
}

/// `exp(-j angle)`.
fn turned(angle: f64) -> Complex {
    Complex::new(libm::cos(angle), -libm::sin(angle))
}

/// `tanh(own) / own`.
fn flat(own: Complex) -> Complex {
    if size(own) < 1e-2 {
        let x = own * own;
        return ONE
            + x * (Complex::from(-1.0 / 3.0)
                + x * (Complex::from(2.0 / 15.0) - x * (17.0 / 315.0)));
    }
    let back = (own * -2.0).exp();
    (ONE - back) / (ONE + back) / own
}

/// A mode of a piece of a line, from its values for each metre.
struct Mode<'a> {
    of: Box<dyn Fn(f64) -> (Complex, Complex) + 'a>,
    length: f64,
}

impl Mode<'_> {
    /// Half of `gamma l`, and the wave admittance.
    fn wave(&self, frequency: f64) -> (Complex, Complex) {
        let (z, y) = (self.of)(frequency);
        let (z, y) = (root(z), root(y));
        (z * y * (0.5 * self.length), y / z)
    }

    fn values(&self, frequency: f64, impedance: f64) -> Values {
        let (z, y) = (self.of)(frequency);
        let factor = flat(root(z) * root(y) * (0.5 * self.length)) * (0.5 * self.length);
        let (open, short) = (y * factor * impedance, z * factor * (1.0 / impedance));
        let (even, odd) = ((ONE - open) / (ONE + open), (short - ONE) / (short + ONE));
        let (back, through) = ((even + odd) * 0.5, (even - odd) * 0.5);
        Values { turn: TAU * frequency, back, through }
    }

    /// Fractions for this mode, or the smallest error that was found.
    ///
    /// A line that is short even for the shortest wave hardly shows its delay, so the
    /// search may find nothing that is passive. Following it further helps then, and what
    /// is good there is good below.
    fn follow(&self, options: &LineOptions) -> Result<Part, (f64, f64)> {
        let mut own = options.clone();
        let mut first = None;
        loop {
            match self.fit(&own) {
                Ok(part) => return Ok(part),
                Err(best) => first = first.or(Some(best)),
            }
            own.highest *= 4.0;
            if self.wave(own.highest).0.im > PI * MOST_TURNS {
                return Err(first.unwrap_or((f64::INFINITY, options.highest)));
            }
        }
    }

    /// Fractions up to the highest frequency.
    fn fit(&self, options: &LineOptions) -> Result<Part, (f64, f64)> {
        let highest = options.highest;
        let (top, admittance) = self.wave(highest);
        let impedance = 1.0 / size(admittance);
        let full = TAU * highest;
        // The angle at the highest frequency, and the loss there, which delays too.
        let (angle, loss) = (2.0 * top.im, 2.0 * top.re);
        let (z, _) = (self.of)(0.0);
        let slow = angle / full;
        // Below this, a line is only its resistance and its capacitance.
        let corner = 0.03 * z.re * self.length / (impedance * slow);
        let mut low = 0.01 / slow;
        if corner > 0.0 {
            low = low.min(corner);
        }
        let low = low.clamp(1e-9 * full, 0.01 * full) / TAU;
        let mut frequencies = vec![0.0];
        frequencies.extend(spread(low, highest, POINTS.0, true));
        let (from, count) = (highest / crate::matrix::number(POINTS.1), POINTS.1);
        frequencies.extend(spread(from, highest, count, false));
        frequencies.sort_by(f64::total_cmp);
        frequencies.dedup();
        let known: Vec<Values> =
            frequencies.iter().map(|own| self.values(*own, impedance)).collect();
        // The check sees every ripple of the echoes.
        let steps = (angle * 16.0).clamp(1000.0, MOST_ANGLES);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps as usize;
        let mut all = frequencies.clone();
        all.extend(spread(low * 1e-4, low, 40, true));
        all.extend(spread(highest / crate::matrix::number(steps), highest, steps, false));
        all.sort_by(f64::total_cmp);
        let all: Vec<Values> = all.iter().map(|own| self.values(*own, impedance)).collect();
        let mut best = (f64::INFINITY, highest);
        for count in (2..=options.poles).step_by(2) {
            // How much of the angle belongs to the losses depends on their kind.
            for share in [1.0, 2.0, 0.0, 3.0] {
                let delay = slow - share * loss / full;
                if delay <= 0.2 * slow {
                    continue;
                }
                let samples = self.samples(&frequencies, &known, impedance, delay);
                let Some(found) = samples.search(count, options.error) else { continue };
                if samples.error(&found) > options.error {
                    continue;
                }
                let part = part(&found, impedance, delay, full);
                let gain = part.largest(&all);
                let part = if gain > 1.0 { part.scaled((1.0 - 1e-9) / gain) } else { part };
                let (error, worst) = part.error(&all);
                if error <= options.error {
                    return Ok(part);
                }
                if error < best.0 {
                    best = (error, worst / TAU);
                }
            }
        }
        Err(best)
    }

    /// `A`, `B` and `D` at all frequencies, with those relative to the highest.
    fn samples(
        &self,
        frequencies: &[f64],
        known: &[Values],
        impedance: f64,
        delay: f64,
    ) -> Samples {
        let highest = frequencies.last().copied().unwrap_or(1.0);
        let mut list: [Vec<Complex>; 3] = Default::default();
        let mut places = Vec::new();
        for (frequency, own) in frequencies.iter().zip(known) {
            // Echoes make what comes back for constant voltages. The part from the far end
            // takes it over, and leaves nothing sharp to the near one.
            let near = if *frequency == 0.0 {
                ZERO
            } else {
                let y = self.wave(*frequency).1 * impedance;
                let step = (ONE - y) / (ONE + y);
                let late = Complex::new(1.0, own.turn * delay);
                step * (ONE - turned(2.0 * own.turn * delay) / (late * late * late))
            };
            let ahead = turned(-own.turn * delay);
            let numbers = [near, own.through * ahead, (near - own.back) * ahead * ahead];
            for _ in 0..if *frequency == 0.0 { REST } else { 1 } {
                places.push(frequency / highest);
                list.iter_mut().zip(numbers).for_each(|(own, number)| own.push(number));
            }
        }
        let entries = list.into_iter().enumerate().map(|(k, own)| ((0, k), own)).collect();
        Samples { places, entries, ports: 3, symmetric: false }
    }
}

fn part(own: &Fractions, impedance: f64, delay: f64, full: f64) -> Part {
    let numbers = |own: &Matrix, scale: f64| [0, 1, 2].map(|k| own[(0, k)] * scale);
    Part {
        impedance,
        delay,
        poles: own.poles.iter().map(|own| *own * full).collect(),
        residues: own.residues.iter().map(|own| numbers(own, full)).collect(),
        direct: numbers(&own.direct, 1.0).map(|own| own.re),
    }
}

impl Line {
    /// The numbers in which losses couple the modes, which only the exact line has, at
    /// the highest frequency.
    fn modes(&self, highest: f64) -> Option<Modes> {
        let (z, y) = self.immittances(highest);
        let turn = TAU * highest;
        let count = self.conductors();
        let part = |own: &Matrix, value: fn(Complex) -> f64, scale: f64| {
            let values: Vec<f64> = own.values().iter().map(|own| value(*own) / scale).collect();
            Real::from_rows(count, &values)
        };
        let (l, c) = (part(&z, |own| own.im, turn), part(&y, |own| own.im, turn));
        Modes::new(&l, &c, &part(&z, |own| own.re, 1.0))
    }

    /// A model of a piece of the line over time, with a length in metres.
    ///
    /// # Errors
    ///
    /// Fails if no model with so few poles is close enough, and names the frequency
    /// where the best one is worst; this happens for lines that are very long for the
    /// highest frequency. Fails also if losses couple the modes of several conductors
    /// more than the error allows.
    pub fn over_time(&self, length: f64, options: &LineOptions) -> Result<LineModel, Diagnostic> {
        check_length(length)?;
        let good = options.highest > 0.0
            && options.highest.is_finite()
            && options.error >= 1e-6
            && options.error.is_finite()
            && options.poles <= 100;
        if !good {
            return Err(unusable(
                "a line over time needs a highest frequency, an error of at least 1e-6 and at \
                 most 100 poles",
            ));
        }
        let modes = self.modes(options.highest).ok_or_else(|| unusable("the line has no modes"))?;
        // Some of the error is left for the sum of the modes, and for other references than
        // those of the search.
        let mut share = if self.conductors() > 1 { 0.5 } else { 1.0 };
        let mut own = self.with_modes(length, options, &modes, share)?;
        while own.error > options.error && share > 0.2 && !self.is_lossless() {
            share *= 0.5;
            match self.with_modes(length, options, &modes, share) {
                Ok(next) if next.error < own.error => own = next,
                _ => break,
            }
        }
        if own.error <= options.error {
            return Ok(own);
        }
        Err(if self.is_coupled(&modes, options.highest) {
            let text = format!(
                "the losses of the line couple its modes, which this model leaves out; it differs \
                 by {:.2e} at {} Hz",
                own.error, own.worst
            );
            Diagnostic::error("no-passive-model", text)
                .help("allow a larger error, or use the line over frequency only")
        } else {
            too_far(options, (own.error, own.worst))
        })
    }

    /// Whether losses let the modes change each other.
    fn is_coupled(&self, modes: &Modes, highest: f64) -> bool {
        [0.0, highest].iter().any(|frequency| {
            let (z, y) = self.immittances(*frequency);
            modes.mix(&z, &y) > 1e-9
        })
    }

    /// The model whose modes each have a share of the error.
    fn with_modes(
        &self,
        length: f64,
        options: &LineOptions,
        modes: &Modes,
        share: f64,
    ) -> Result<LineModel, Diagnostic> {
        let mut parts = Vec::new();
        for k in 0..self.conductors() {
            let of = |frequency: f64| {
                let (z, y) = self.immittances(frequency);
                (modes.impedances(&z)[k], modes.admittances(&y)[k])
            };
            let mode = Mode { of: Box::new(of), length };
            if self.is_lossless() {
                let (half, admittance) = mode.wave(options.highest);
                parts.push(Part {
                    impedance: 1.0 / admittance.re,
                    delay: 2.0 * half.im / (TAU * options.highest),
                    poles: Vec::new(),
                    residues: Vec::new(),
                    direct: [0.0, 1.0, 0.0],
                });
                continue;
            }
            let wanted =
                LineOptions { error: (options.error * share).max(1e-6), ..options.clone() };
            parts.push(mode.follow(&wanted).map_err(|best| too_far(options, best))?);
        }
        let mut own = LineModel {
            error: 0.0,
            worst: 0.0,
            highest: options.highest,
            delays: parts.iter().map(|own| own.delay).collect(),
            modes: modes.clone(),
            parts,
            natural: self.natural(),
        };
        own.compare(self, length)?;
        Ok(own)
    }
}

/// Says that fractions do not follow a line, with the error of the best ones and where
/// it is.
fn too_far(options: &LineOptions, (error, worst): (f64, f64)) -> Diagnostic {
    let mut text = format!(
        "no model with {} poles or less follows the line within {}",
        options.poles, options.error
    );
    if error.is_finite() {
        text = format!("{text}; the best one differs by {error:.2e} at {worst} Hz");
    }
    Diagnostic::error("no-passive-model", text).help(
        "allow a larger error or more poles, lower the highest frequency, or divide the line \
         into shorter pieces",
    )
}

impl LineModel {
    /// Finds the largest difference from the line.
    fn compare(&mut self, line: &Line, length: f64) -> Result<(), Diagnostic> {
        let highest = self.highest;
        let mut frequencies = vec![0.0];
        frequencies.extend(spread(1e-6 * highest, highest, 300, true));
        frequencies.extend(spread(highest / 700.0, highest, 700, false));
        frequencies.sort_by(f64::total_cmp);
        frequencies.dedup();
        let references = self.references();
        let (own, exact) = (
            self.network(&frequencies, &references)?,
            line.network(length, &frequencies, &references)?,
        );
        for ((a, b), frequency) in own.matrices().iter().zip(exact.matrices()).zip(&frequencies) {
            let left = a.minus(b);
            let error = left.values().iter().map(|own| size(*own)).fold(0.0, f64::max);
            if error > self.error {
                (self.error, self.worst) = (error, *frequency);
            }
        }
        Ok(())
    }

    /// The impedances of the conductors, for both ends of each.
    fn references(&self) -> Vec<Complex> {
        self.natural.iter().flat_map(|own| [Complex::from(*own); 2]).collect()
    }

    /// The number of conductors.
    #[must_use]
    pub fn conductors(&self) -> usize {
        self.natural.len()
    }

    /// The number of states that the model has in time, beside its delays.
    #[must_use]
    pub fn states(&self) -> usize {
        let one = |own: &Part| {
            own.poles.iter().map(|own| if own.im > 0.0 { 4 } else { 2 }).sum::<usize>()
        };
        self.parts.iter().map(one).sum()
    }

    /// The S-parameters of the model at frequencies in Hz, with two references for each
    /// conductor.
    ///
    /// # Errors
    ///
    /// Fails like [`Network::new`].
    pub fn network(
        &self,
        frequencies: &[f64],
        references: &[Complex],
    ) -> Result<Network, Diagnostic> {
        let count = self.conductors();
        if references.len() != 2 * count {
            return Err(unusable(format!("{count} conductors need two references for each")));
        }
        let currents = self.modes.inverse.transposed();
        let ends = |frequency: &f64| {
            // One case for a wave into each mode at each end.
            let (mut v, mut i) =
                (Matrix::zeros(2 * count, 2 * count), Matrix::zeros(2 * count, 2 * count));
            for (mode, part) in self.parts.iter().enumerate() {
                let (back, through) = part.at(TAU * frequency);
                for from in 0..2 {
                    for to in 0..2 {
                        let (came, left) = if from == to { (ONE, back) } else { (ZERO, through) };
                        let (volt, ampere) = (came + left, (came - left) * (1.0 / part.impedance));
                        for k in 0..count {
                            let place = (2 * k + to, 2 * mode + from);
                            v[place] = volt * self.modes.voltages.at(k, mode);
                            i[place] = ampere * currents.at(k, mode);
                        }
                    }
                }
            }
            Ends { v, i }
        };
        let list: Vec<Ends> = frequencies.iter().map(ends).collect();
        Network::from_ends(frequencies.to_vec(), references.to_vec(), &list)
    }
}
