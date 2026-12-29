//! Networks in time: sums of fractions that never give out energy.
//!
//! The poles come from vector fitting (Gustavsen and Semlyen 1999, with the
//! relaxed condition of 2006 and the fast steps of Deschrijver and others 2008).
//! [`passive`](crate::passive) then changes the fractions until they are passive.

use std::fmt::Write as _;

use rustscape_analysis::eigenvalues;
use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::least::{Columns, Triangle, level};
use crate::matrix::{Matrix, ZERO, number, size};
use crate::network::Network;
use crate::{passive, unusable};

/// Most states of a model for which its passivity is shown.
const MOST_STATES: usize = 300;

/// Most frequencies from which poles are found. The error is that of all.
const MOST_SAMPLES: usize = 1000;

/// The largest pole relative to the highest frequency.
const FARTHEST: f64 = 100.0;

/// One fraction of a [`Rational`], or two with opposite imaginary parts.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Pole {
    /// Where it lies, in radians per second. Its real part is below zero. If the
    /// imaginary part is above zero, there is a second pole with the opposite one.
    pub place: Complex,
    /// What it adds to each S-parameter: `residues / (s - place)`.
    pub residues: Matrix,
}

/// How closely a [`Rational`] follows a network.
#[derive(Debug, Clone, PartialEq)]
pub struct RationalOptions {
    /// The largest difference that an S-parameter may have, at least 1e-6.
    pub error: f64,
    /// The most poles. Each needs one state for each port.
    pub poles: usize,
    /// How far above one the gain of the data may be, such as by the noise of a
    /// measurement. With more, the network is active and has no such model.
    pub gain: f64,
}

impl Default for RationalOptions {
    fn default() -> Self {
        Self { error: 0.005, poles: 40, gain: 1e-3 }
    }
}

/// A model of a network for analyses over time. It is causal and passive: at any
/// moment, no more energy has come out than went in.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Rational {
    /// The reference resistance of each port in ohms.
    pub references: Vec<f64>,
    /// The S-parameters at infinite frequency, which are real.
    pub direct: Matrix,
    /// The poles.
    pub poles: Vec<Pole>,
    /// The largest difference between an S-parameter and the network.
    pub error: f64,
    /// The frequency in Hz where it is.
    pub worst: f64,
    /// The lowest and the highest frequency in Hz that the network had. The model
    /// has values beyond them, but nothing supports these.
    pub band: (f64, f64),
}

/// Fractions with frequencies relative to the highest one.
#[derive(Clone)]
pub(crate) struct Fractions {
    /// Poles, of pairs the one with an imaginary part above zero.
    pub poles: Vec<Complex>,
    pub direct: Matrix,
    pub residues: Vec<Matrix>,
}

impl Fractions {
    pub fn at(&self, frequency: f64) -> Matrix {
        let s = Complex::new(0.0, frequency);
        let mut own = self.direct.clone();
        for (pole, residues) in self.poles.iter().zip(&self.residues) {
            for i in 0..own.rows() {
                for j in 0..own.columns() {
                    let r = residues[(i, j)];
                    own[(i, j)] += r / (s - *pole);
                    if pole.im > 0.0 {
                        own[(i, j)] += r.conj() / (s - pole.conj());
                    }
                }
            }
        }
        own
    }

    /// States for each port.
    pub fn order(&self) -> usize {
        order(&self.poles)
    }

    fn error(&self, places: &[f64], wanted: &[Matrix]) -> (f64, usize) {
        let one = |(k, (place, s)): (usize, (&f64, &Matrix))| {
            let left = self.at(*place).minus(s);
            (left.values().iter().map(|own| size(*own)).fold(0.0, f64::max), k)
        };
        places
            .iter()
            .zip(wanted)
            .enumerate()
            .map(one)
            .fold((0.0, 0), |a, b| if b.0 > a.0 || !b.0.is_finite() { b } else { a })
    }
}

fn order(poles: &[Complex]) -> usize {
    poles.iter().map(|own| if own.im > 0.0 { 2 } else { 1 }).sum()
}

/// The fractions of the poles at `s`, as real numbers multiply them: for a pair,
/// the first belongs to the real part of a residue and the second to its
/// imaginary part.
pub(crate) fn basis(poles: &[Complex], s: Complex) -> Vec<Complex> {
    let mut own = Vec::new();
    for pole in poles {
        let first = Complex::from(1.0) / (s - *pole);
        if pole.im > 0.0 {
            let second = Complex::from(1.0) / (s - pole.conj());
            own.push(first + second);
            own.push(Complex::new(0.0, 1.0) * (first - second));
        } else {
            own.push(first);
        }
    }
    own
}

/// Residues from the numbers that belong to [`basis`].
pub(crate) fn residue(poles: &[Complex], numbers: &[f64]) -> Vec<Complex> {
    let mut at = 0;
    let mut next = || {
        at += 1;
        numbers.get(at - 1).copied().unwrap_or(0.0)
    };
    let one = |pole: &Complex| {
        let re = next();
        Complex::new(re, if pole.im > 0.0 { next() } else { 0.0 })
    };
    poles.iter().map(one).collect()
}

/// Data for the search, with frequencies relative to the highest one.
pub(crate) struct Samples {
    pub places: Vec<f64>,
    /// The values of each entry over all places.
    pub entries: Vec<((usize, usize), Vec<Complex>)>,
    pub ports: usize,
    pub symmetric: bool,
}

/// Real parts above imaginary parts.
fn stacked(own: &[Complex]) -> Vec<f64> {
    own.iter().map(|x| x.re).chain(own.iter().map(|x| x.im)).collect()
}

impl Samples {
    fn columns(&self, poles: &[Complex], constant: bool) -> Columns {
        let rows: Vec<Vec<Complex>> =
            self.places.iter().map(|own| basis(poles, Complex::new(0.0, *own))).collect();
        let mut columns: Columns = (0..order(poles))
            .map(|k| stacked(&rows.iter().map(|row| row[k]).collect::<Vec<_>>()))
            .collect();
        if constant {
            columns.push(stacked(&vec![Complex::from(1.0); self.places.len()]));
        }
        columns
    }

    /// Better poles, from those of a common denominator.
    fn relocate(&self, poles: &[Complex]) -> Option<Vec<Complex>> {
        let mut plain = self.columns(poles, true);
        let lengths = level(&mut plain);
        let count = plain.len();
        let triangle = Triangle::new(plain.clone());
        let mut below: Columns = vec![Vec::new(); count];
        for (_, values) in &self.entries {
            // The same columns times the values.
            let half = self.places.len();
            let own: Columns = plain
                .iter()
                .map(|column| {
                    let one = |k: usize| values[k] * Complex::new(column[k], column[k + half]);
                    let product: Vec<Complex> = (0..half).map(one).collect();
                    let mut product = stacked(&product);
                    triangle.turn(&mut product);
                    product.split_off(count.min(2 * half))
                })
                .collect();
            for (column, part) in below.iter_mut().zip(Triangle::new(own).columns()) {
                column.extend_from_slice(part);
            }
        }
        // The denominator has a mean of one, which excludes zero.
        let samples = number(self.places.len());
        let all = self.entries.iter().flat_map(|own| &own.1);
        let weight = all.map(|own| crate::matrix::power(*own)).sum::<f64>().sqrt() / samples;
        let weight = if weight > 0.0 { weight } else { 1.0 };
        for (column, plain) in below.iter_mut().zip(&plain) {
            column.push(weight * plain[..self.places.len()].iter().sum::<f64>());
        }
        let mut right = vec![0.0; below[0].len() - 1];
        right.push(weight * samples);
        let mut found = Triangle::new(below).solve(right);
        found.iter_mut().zip(&lengths).for_each(|(own, length)| *own /= length);
        let constant = found.pop()?;
        let least = 1e-8;
        let constant = if constant.abs() < least { least.copysign(constant) } else { constant };
        // Zeros of the denominator are eigenvalues of a small matrix.
        let mut a = rustscape_analysis::Matrix::zeros(found.len(), found.len());
        let mut at = 0;
        for pole in poles {
            a[(at, at)] = pole.re;
            let input = if pole.im > 0.0 {
                a[(at + 1, at + 1)] = pole.re;
                a[(at, at + 1)] = pole.im;
                a[(at + 1, at)] = -pole.im;
                2.0
            } else {
                1.0
            };
            for (k, own) in found.iter().enumerate() {
                a[(at, k)] -= input * own / constant;
            }
            at += if pole.im > 0.0 { 2 } else { 1 };
        }
        let mut next: Vec<Complex> = eigenvalues(&a)?
            .into_iter()
            .filter(|own| own.im >= 0.0)
            .map(|own| Complex::new(-own.re.abs().max(1e-9), own.im))
            // Far beyond the data, a pole is a constant.
            .map(|own| own * (FARTHEST / size(own)).min(1.0))
            .collect();
        next.sort_by(|a, b| a.im.total_cmp(&b.im).then(a.re.total_cmp(&b.re)));
        next.iter().all(|own| own.is_finite()).then_some(next)
    }

    /// The best fractions with these poles, with a constant part that is given or
    /// found too.
    fn fractions(&self, poles: &[Complex], direct: Option<&Matrix>) -> Fractions {
        let mut columns = self.columns(poles, direct.is_none());
        let lengths = level(&mut columns);
        let triangle = Triangle::new(columns);
        let mut own = Fractions {
            poles: poles.to_vec(),
            direct: direct.cloned().unwrap_or_else(|| Matrix::zeros(self.ports, self.ports)),
            residues: vec![Matrix::zeros(self.ports, self.ports); poles.len()],
        };
        for ((i, j), values) in &self.entries {
            let fixed = direct.map_or(ZERO, |own| own[(*i, *j)]);
            let values: Vec<Complex> = values.iter().map(|own| *own - fixed).collect();
            let mut found = triangle.solve(stacked(&values));
            found.iter_mut().zip(&lengths).for_each(|(own, length)| *own /= length);
            let constant = if direct.is_none() { found.pop() } else { None };
            let list = residue(poles, &found);
            let mut set = |i: usize, j: usize| {
                if let Some(constant) = constant {
                    own.direct[(i, j)] = Complex::from(constant);
                }
                for (matrix, value) in own.residues.iter_mut().zip(&list) {
                    matrix[(i, j)] = *value;
                }
            };
            set(*i, *j);
            if self.symmetric {
                set(*j, *i);
            }
        }
        own
    }

    /// Weakly damped pairs over the whole band.
    fn first_poles(&self, count: usize) -> Vec<Complex> {
        let low = self.places.iter().copied().find(|own| *own > 0.0).unwrap_or(1.0);
        let (pairs, wide) = (count / 2, low < 0.01);
        let place = |k: usize| {
            let part = (number(k) + 0.5) / number(pairs);
            let own = if wide { libm::pow(low, 1.0 - part) } else { low + (1.0 - low) * part };
            Complex::new(-0.01 * own, own)
        };
        let mut own: Vec<Complex> = (0..pairs).map(place).collect();
        if count % 2 == 1 {
            own.insert(0, Complex::from(-0.5));
        }
        own
    }
}

impl Rational {
    /// Finds a model with as few poles as the error allows.
    ///
    /// References with imaginary parts are replaced by their real parts first.
    ///
    /// # Errors
    ///
    /// Fails if the network gives out power, and names the frequency. Fails also
    /// if no passive model is close enough, as for data that are not causal or
    /// that change faster than their frequencies show; then it names the
    /// frequency where the best one is worst.
    pub fn new(network: &Network, options: &RationalOptions) -> Result<Self, Diagnostic> {
        let valid = options.error >= 1e-6
            && options.error.is_finite()
            && (0.0..0.1).contains(&options.gain)
            && options.poles <= 200;
        if !valid {
            return Err(unusable(
                "the error must be at least 1e-6, the gain below 0.1, and there are at most 200 poles",
            ));
        }
        let references: Vec<f64> = network.references().iter().map(|own| own.re).collect();
        let real: Vec<Complex> = references.iter().copied().map(Complex::from).collect();
        let network = network.renormalised(&real)?;
        check_passive(&network, options.gain)?;
        let frequencies = network.frequencies();
        let (Some(first), Some(last)) = (frequencies.first(), frequencies.last()) else {
            return Err(unusable("the network has no frequencies"));
        };
        let highest = if *last > 0.0 { *last } else { 1.0 };
        let places: Vec<f64> = frequencies.iter().map(|own| own / highest).collect();
        let samples = Samples::new(&network, &places);
        let mut best: Option<(Fractions, f64, usize)> = None;
        let ports = network.ports();
        // More unknowns than numbers mean nothing.
        let most = options.poles.min(MOST_STATES / ports).min(samples.places.len());
        for count in (0..=most).step_by(if ports > 4 { 4 } else { 2 }) {
            let Some(found) = samples.search(count, options.error) else { continue };
            let (error, worst) = found.error(&places, network.matrices());
            let better = |best: &Option<(Fractions, f64, usize)>, error: f64| {
                best.as_ref().is_none_or(|own| error < own.1)
            };
            if error > options.error {
                if better(&best, error) {
                    best = Some((found, error, worst));
                }
                continue;
            }
            let good = |own: &Fractions| samples.error(own) <= options.error;
            let Some(own) = passive::enforce(found, samples.symmetric, good) else { continue };
            let (error, worst) = own.error(&places, network.matrices());
            if error <= options.error {
                return Ok(Self::from_fractions(
                    &own,
                    highest,
                    references,
                    (error, frequencies[worst]),
                    (*first, *last),
                ));
            }
            if better(&best, error) {
                best = Some((own, error, worst));
            }
        }
        let mut text = format!(
            "no causal and passive model with {most} poles or less has S-parameters within {} of \
             the data",
            options.error
        );
        if let Some((_, error, worst)) = best {
            let _ =
                write!(text, "; the best one differs by {error:.2e} at {} Hz", frequencies[worst]);
        }
        Err(Diagnostic::error("no-passive-model", text).help(
            "allow a larger error or more poles, or use the file over frequency only; data with \
             long delays, or with too few frequencies for them, have no small model",
        ))
    }

    fn from_fractions(
        own: &Fractions,
        highest: f64,
        references: Vec<f64>,
        (error, worst): (f64, f64),
        band: (f64, f64),
    ) -> Self {
        let scale = std::f64::consts::TAU * highest;
        let pole = |(place, residues): (&Complex, &Matrix)| Pole {
            place: *place * scale,
            residues: residues.clone().scaled(scale),
        };
        Self {
            references,
            direct: own.direct.clone(),
            poles: own.poles.iter().zip(&own.residues).map(pole).collect(),
            error,
            worst,
            band,
        }
    }

    /// The number of ports.
    #[must_use]
    pub fn ports(&self) -> usize {
        self.references.len()
    }

    /// The number of states that the model has in time.
    #[must_use]
    pub fn states(&self) -> usize {
        self.ports()
            * self.poles.iter().map(|own| if own.place.im > 0.0 { 2 } else { 1 }).sum::<usize>()
    }

    /// The S-parameters of the model at frequencies in Hz.
    ///
    /// # Errors
    ///
    /// Fails like [`Network::new`].
    pub fn network(&self, frequencies: &[f64]) -> Result<Network, Diagnostic> {
        let own = Fractions {
            poles: self.poles.iter().map(|own| own.place).collect(),
            direct: self.direct.clone(),
            residues: self.poles.iter().map(|own| own.residues.clone()).collect(),
        };
        let list = frequencies.iter().map(|own_f| own.at(std::f64::consts::TAU * own_f)).collect();
        let references = self.references.iter().copied().map(Complex::from).collect();
        Network::new(frequencies.to_vec(), references, list)
    }
}

/// Fails if data give out power.
fn check_passive(network: &Network, tolerance: f64) -> Result<(), Diagnostic> {
    let gains = network.largest_gains();
    let mut worst = 0;
    for (k, gain) in gains.iter().enumerate() {
        if *gain > gains[worst] {
            worst = k;
        }
    }
    let Some(gain) = gains.get(worst).filter(|own| **own > 1.0 + tolerance) else { return Ok(()) };
    let at = network.frequencies()[worst];
    let above = gains.iter().filter(|own| **own > 1.0 + tolerance).count();
    let text = format!(
        "the network is not passive: at {at} Hz it gives out {:.4} times the power that comes in, \
         and at {above} of {} frequencies more than comes in",
        gain * gain,
        gains.len()
    );
    Err(Diagnostic::error("active-network", text)
        .help("use it over frequency only, or describe the amplifier by its parts"))
}

impl Samples {
    fn new(network: &Network, places: &[f64]) -> Self {
        let count = places.len();
        let step = |k: usize| k * (count - 1) / (MOST_SAMPLES - 1);
        let chosen: Vec<usize> = if count > MOST_SAMPLES {
            (0..MOST_SAMPLES).map(step).collect()
        } else {
            (0..count).collect()
        };
        let ports = network.ports();
        let symmetric = network.asymmetry() < 1e-9;
        let mut entries = Vec::new();
        for i in 0..ports {
            for j in (if symmetric { i } else { 0 })..ports {
                let own = chosen.iter().map(|k| network.matrices()[*k][(i, j)]).collect();
                entries.push(((i, j), own));
            }
        }
        Self { places: chosen.iter().map(|k| places[*k]).collect(), entries, ports, symmetric }
    }

    /// The largest difference from the samples.
    pub fn error(&self, own: &Fractions) -> f64 {
        let mut worst = 0.0_f64;
        for (k, place) in self.places.iter().enumerate() {
            let now = own.at(*place);
            for ((i, j), values) in &self.entries {
                let left = size(now[(*i, *j)] - values[k]);
                worst = if left.is_finite() { worst.max(left) } else { f64::INFINITY };
            }
        }
        worst
    }

    /// The best fractions of an order, as far as the steps lead to them.
    pub fn search(&self, count: usize, wanted: f64) -> Option<Fractions> {
        let settle = |own: Fractions| {
            // At infinite frequency only the constant part is left.
            let gain = own.direct.largest_gain();
            let most = 1.0 - (0.02 * wanted).clamp(4e-7, 1e-4);
            if gain <= most {
                return own;
            }
            let direct = own.direct.clone().scaled(most / gain);
            self.fractions(&own.poles, Some(&direct))
        };
        let mut poles = self.first_poles(count);
        let mut best: Option<(Fractions, f64)> = None;
        let mut idle = 0;
        for _ in 0..25 {
            if count > 0 {
                poles = self.relocate(&poles)?;
            }
            let own = settle(self.fractions(&poles, None));
            let now = self.error(&own);
            if best.as_ref().is_none_or(|own| now < 0.9 * own.1) {
                idle = 0;
                best = Some((own, now));
            } else {
                idle += 1;
            }
            // A margin for the changes that make it passive.
            let good = best.as_ref().is_some_and(|own| own.1 < 0.2 * wanted);
            if good || idle == 4 || count == 0 {
                break;
            }
        }
        best.map(|own| own.0)
    }
}
