//! Lines with one or more conductors above a common return.
//!
//! Everything follows from the equations of the telegraph for each metre,
//! `-dv/dx = Z i` and `-di/dx = Y v`, with
//!
//! ```text
//! Z = R + K (1 + j) sqrt(f) + j w L
//! Y = G + j w (C + D h(f)),  h = b (ln((f2 + j f) / (f1 + j f)) - a)
//! ```
//!
//! `K` is the skin effect: its resistance grows with the root of the frequency, and
//! its reactance is as large. `D` is the dielectric. With `a` and `b` such that
//! `h = -j` at one frequency, its loss there is `w D`, and it grows with the
//! frequency between `f1` = 1 kHz and `f2` = 10 THz. A loss that grows so cannot
//! exist without a capacitance that falls slowly, or an answer would come before its
//! cause; `h` has the one that belongs to it.

mod model;
mod modes;
mod sweep;
mod text;

pub use model::{LineModel, LineOptions};

use std::f64::consts::PI;

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::matrix::{Matrix, number};
use crate::network::Network;
use crate::unusable;
use modes::Real;

/// The speed of light in m/s, which is exact.
pub(crate) const LIGHT: f64 = 299_792_458.0;

/// Between these frequencies in Hz, the loss of a dielectric grows with the
/// frequency.
const RELAXED: (f64, f64) = (1e3, 1e13);

/// Most conductors of a line.
const MOST: usize = 32;

/// A line that is the same everywhere along its length, by its values for each metre.
///
/// It has one conductor or more, and a return that all share. Matrices have a row
/// for each conductor, and are given row by row. Those of the capacitance and the
/// conductance have negative numbers beside their diagonals, as in the equation of
/// currents.
///
/// Networks of a line have two ports for each conductor: 1 and 2 are the near and
/// the far end of the first, 3 and 4 those of the second, and so on.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    inductance: Real,
    capacitance: Real,
    resistance: Real,
    skin: Real,
    conductance: Real,
    /// The capacitance times the loss tangent, and the frequency where it holds.
    loss: Real,
    frequency: f64,
}

impl Line {
    /// A line without losses, from its inductances in H/m and capacitances in F/m.
    ///
    /// # Errors
    ///
    /// Fails if the matrices are not square, of one size, symmetric and positive.
    pub fn new(inductance: &[f64], capacitance: &[f64]) -> Result<Self, Diagnostic> {
        let count = (1..=MOST).find(|own| own * own == inductance.len()).ok_or_else(|| {
            unusable(format!("{} numbers are not a square matrix of a line", inductance.len()))
        })?;
        let zeros = Real::zeros(count);
        let mut own = Self {
            inductance: zeros.clone(),
            capacitance: zeros.clone(),
            resistance: zeros.clone(),
            skin: zeros.clone(),
            conductance: zeros.clone(),
            loss: zeros,
            frequency: 1e9,
        };
        own.inductance = own.matrix("inductance", inductance)?;
        own.capacitance = own.matrix("capacitance", capacitance)?;
        for (what, matrix) in [("inductance", &own.inductance), ("capacitance", &own.capacitance)] {
            if matrix.root().is_none() {
                return Err(unusable(format!("no line has this {what}"))
                    .help("the energy of its field would be negative or zero"));
            }
        }
        Ok(own)
    }

    /// A line with one conductor and no losses, from its impedance in ohms and its
    /// effective permittivity, whose root is the speed of light over that of a wave.
    ///
    /// # Errors
    ///
    /// Fails if one of them is not above zero.
    pub fn single(impedance: f64, permittivity: f64) -> Result<Self, Diagnostic> {
        let (l, c) = values(impedance, permittivity)?;
        Self::new(&[l], &[c])
    }

    /// Two equal conductors without losses, from the impedance and the effective
    /// permittivity of the even mode, with equal voltages, and of the odd mode, with
    /// opposite ones. Each impedance is that of one conductor.
    ///
    /// # Errors
    ///
    /// Fails if a number is not above zero.
    pub fn pair(even: (f64, f64), odd: (f64, f64)) -> Result<Self, Diagnostic> {
        let ((le, ce), (lo, co)) = (values(even.0, even.1)?, values(odd.0, odd.1)?);
        Self::new(&both(le, lo), &both(ce, co))
    }

    /// Checks a matrix for this line.
    fn matrix(&self, what: &str, values: &[f64]) -> Result<Real, Diagnostic> {
        let count = self.conductors();
        if values.len() != count * count {
            let text = format!("the {what} of {count} conductors has {} numbers", values.len());
            return Err(unusable(text));
        }
        let own = Real::from_rows(count, values);
        if !values.iter().all(|own| own.is_finite()) || !own.is_symmetric() {
            return Err(unusable(format!("the {what} is not finite and symmetric")));
        }
        Ok(own)
    }

    fn losses(&self, what: &str, values: &[f64]) -> Result<Real, Diagnostic> {
        let own = self.matrix(what, values)?;
        if own.is_passive() {
            return Ok(own);
        }
        Err(unusable(format!("the {what} would give out power")).help("see its signs"))
    }

    /// The line with these resistances in ohms for each metre, which are the same at
    /// all frequencies. They replace those from before.
    ///
    /// # Errors
    ///
    /// Fails if the matrix does not fit or could give out power.
    pub fn with_resistance(mut self, values: &[f64]) -> Result<Self, Diagnostic> {
        self.resistance = self.losses("resistance", values)?;
        Ok(self)
    }

    /// The line with a skin effect, in ohms for each metre and root of a hertz. A
    /// resistance of `K sqrt(f)` and as much reactance come on top of the others.
    ///
    /// # Errors
    ///
    /// Fails like [`with_resistance`](Self::with_resistance).
    pub fn with_skin(mut self, values: &[f64]) -> Result<Self, Diagnostic> {
        self.skin = self.losses("skin effect", values)?;
        Ok(self)
    }

    /// The line with these conductances in S for each metre, which are the same at
    /// all frequencies.
    ///
    /// # Errors
    ///
    /// Fails like [`with_resistance`](Self::with_resistance).
    pub fn with_conductance(mut self, values: &[f64]) -> Result<Self, Diagnostic> {
        self.conductance = self.losses("conductance", values)?;
        Ok(self)
    }

    /// The line with a dielectric whose loss grows with the frequency. At `frequency`
    /// in Hz, the capacitance is that given before, and the loss is `values`: the
    /// capacitances in F/m times their loss tangents.
    ///
    /// # Errors
    ///
    /// Fails like [`with_resistance`](Self::with_resistance), if the frequency is not
    /// between 10 kHz and 1 THz, or if the loss is so large that no capacitance is
    /// left at high frequencies.
    pub fn with_loss(mut self, values: &[f64], frequency: f64) -> Result<Self, Diagnostic> {
        self.loss = self.losses("loss of the dielectric", values)?;
        if !(1e4..=1e12).contains(&frequency) {
            let text = format!("the loss of a dielectric cannot be given at {frequency} Hz");
            return Err(unusable(text).help("choose a frequency between 10 kHz and 1 THz"));
        }
        self.frequency = frequency;
        let left = self.capacitance.plus(&self.loss, self.relaxation(f64::INFINITY).re);
        if left.root().is_none() {
            return Err(unusable("the dielectric has more loss than its capacitance permits"));
        }
        Ok(self)
    }

    /// The line with one loss tangent for its whole capacitance, at `frequency` in Hz.
    ///
    /// # Errors
    ///
    /// Fails like [`with_loss`](Self::with_loss).
    pub fn with_loss_tangent(self, tangent: f64, frequency: f64) -> Result<Self, Diagnostic> {
        let values: Vec<f64> = self.capacitance.values().iter().map(|own| own * tangent).collect();
        self.with_loss(&values, frequency)
    }

    /// The number of conductors without the return.
    #[must_use]
    pub fn conductors(&self) -> usize {
        self.inductance.count()
    }

    /// Whether nothing turns into heat.
    #[must_use]
    pub fn is_lossless(&self) -> bool {
        [&self.resistance, &self.skin, &self.conductance, &self.loss]
            .iter()
            .all(|own| own.is_zero())
    }

    /// How the capacitance of the dielectric changes, with `-j` where its loss is
    /// given.
    fn relaxation(&self, frequency: f64) -> Complex {
        let own = |f: f64| {
            if f.is_infinite() {
                return Complex::default();
            }
            let part =
                |edge: f64| Complex::new(libm::log(libm::hypot(edge, f)), libm::atan2(f, edge));
            part(RELAXED.1) - part(RELAXED.0)
        };
        let known = own(self.frequency);
        (own(frequency) - Complex::from(known.re)) * (-1.0 / known.im)
    }

    /// `Z` and `Y` for each metre at a frequency in Hz.
    fn immittances(&self, frequency: f64) -> (Matrix, Matrix) {
        let turn = 2.0 * PI * frequency;
        let skin = frequency.sqrt();
        let z = self.resistance.joined(&[
            (&self.skin, Complex::new(skin, skin)),
            (&self.inductance, Complex::new(0.0, turn)),
        ]);
        let relaxed = self.relaxation(frequency) * Complex::new(0.0, turn);
        let y = self
            .conductance
            .joined(&[(&self.capacitance, Complex::new(0.0, turn)), (&self.loss, relaxed)]);
        (z, y)
    }

    /// The real impedance that each conductor has alone without losses.
    fn natural(&self) -> Vec<f64> {
        let one = |k: usize| (self.inductance.at(k, k) / self.capacitance.at(k, k)).sqrt();
        (0..self.conductors()).map(one).collect()
    }

    /// The impedance of a wave in ohms and its propagation constant for each metre at a
    /// frequency in Hz above zero. The real part of the latter is the attenuation in
    /// nepers, the imaginary part the phase in radians.
    ///
    /// # Errors
    ///
    /// Fails for more than one conductor, and if the frequency is not above zero.
    pub fn wave(&self, frequency: f64) -> Result<(Complex, Complex), Diagnostic> {
        if self.conductors() != 1 {
            return Err(unusable("a line with several conductors has several waves")
                .help("use its S-parameters"));
        }
        if !(frequency > 0.0 && frequency.is_finite()) {
            return Err(unusable(format!("a line has no wave at {frequency} Hz")));
        }
        let (z, y) = self.immittances(frequency);
        let (z, y) = (root(z[(0, 0)]), root(y[(0, 0)]));
        Ok((z / y, z * y))
    }

    /// The S-parameters of a piece of the line with a length in metres, exact but for
    /// rounding, at frequencies in Hz. Each conductor has two references, for its near
    /// and its far end.
    ///
    /// # Errors
    ///
    /// Fails like [`Network::new`], or if the length is not above zero.
    pub fn network(
        &self,
        length: f64,
        frequencies: &[f64],
        references: &[Complex],
    ) -> Result<Network, Diagnostic> {
        check_length(length)?;
        if references.len() != 2 * self.conductors() {
            let text =
                format!("a line of {} conductors needs two references for each", self.conductors());
            return Err(unusable(text));
        }
        let natural = self.natural();
        let mut list = Vec::new();
        for frequency in frequencies {
            if !(frequency.is_finite() && *frequency >= 0.0) {
                return Err(unusable(format!("{frequency} Hz is not a frequency")));
            }
            let (z, y) = self.immittances(*frequency);
            let own = sweep::section(&z, &y, length, &natural).ok_or_else(|| {
                unusable(format!("the line cannot be computed at {frequency} Hz"))
            })?;
            list.push(own.whole());
        }
        let own = natural.iter().flat_map(|own| [Complex::from(*own); 2]).collect();
        Network::new(frequencies.to_vec(), own, list)?.renormalised(references)
    }
}

fn check_length(length: f64) -> Result<(), Diagnostic> {
    if length > 0.0 && length.is_finite() {
        return Ok(());
    }
    Err(unusable(format!("a line cannot have a length of {length} m")))
}

/// Inductance and capacitance for each metre.
fn values(impedance: f64, permittivity: f64) -> Result<(f64, f64), Diagnostic> {
    let good = |own: f64| own > 0.0 && own.is_finite();
    if !good(impedance) || !good(permittivity) {
        let text = format!("no line has {impedance} ohms and a permittivity of {permittivity}");
        return Err(unusable(text));
    }
    let slow = permittivity.sqrt() / LIGHT;
    Ok((impedance * slow, slow / impedance))
}

/// The matrix of two equal conductors from the values of the even and the odd mode.
pub(crate) fn both(even: f64, odd: f64) -> [f64; 4] {
    let (own, other) = (f64::midpoint(even, odd), 0.5 * (even - odd));
    [own, other, other, own]
}

/// The root with a real part that is not below zero.
fn root(own: Complex) -> Complex {
    let size = libm::hypot(own.re, own.im);
    if size == 0.0 {
        return Complex::default();
    }
    // The larger part has no cancellation.
    let large = f64::midpoint(size, own.re.abs()).sqrt();
    let small = 0.5 * own.im.abs() / large;
    let (re, im) = if own.re >= 0.0 { (large, small) } else { (small, large) };
    Complex::new(re, if own.im < 0.0 { -im } else { im })
}

/// Evenly spaced numbers from one to another, in steps of equal factors if `wide`.
fn spread(from: f64, to: f64, count: usize, wide: bool) -> impl Iterator<Item = f64> {
    (0..count).map(move |k| {
        let part = number(k) / number(count - 1);
        if wide { from * libm::pow(to / from, part) } else { from + (to - from) * part }
    })
}
