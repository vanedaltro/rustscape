//! A strip above a plane.
// Short names as in the publications.
#![allow(clippy::many_single_char_names)]

use std::f64::consts::{E, PI};

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::{Guide, Substrate, VACUUM, single, sweep, width_for, within};
use crate::line::{LIGHT, Line};
use crate::network::Network;

/// A strip on a board above a plane, with air above.
///
/// Impedance, effective permittivity and losses are those of E. Hammerstad and Ø.
/// Jensen (1980): without dispersion, impedances are within 0.03 % and permittivities
/// within 0.2 % of exact ones for widths from 0.01 to 100 heights. How both change
/// with the frequency comes from M. Kirschning and R. H. Jansen (1982 and 1983), with
/// the impedance from power and current.
#[derive(Debug, Clone, PartialEq)]
pub struct Microstrip {
    /// The board.
    pub substrate: Substrate,
    /// The width of the strip in metres.
    pub width: f64,
}

/// The impedance of a very thin strip in air, for its width in heights.
pub(super) fn in_air(u: f64) -> f64 {
    let part = 6.0 + (2.0 * PI - 6.0) * libm::exp(-libm::pow(30.666 / u, 0.7528));
    VACUUM / (2.0 * PI) * libm::log(part / u + (1.0 + 4.0 / (u * u)).sqrt())
}

/// The effective permittivity of a very thin strip.
pub(super) fn effective(u: f64, permittivity: f64) -> f64 {
    let e = permittivity;
    let (u2, u4) = (u / 52.0, u * u * u * u);
    let third = u / 18.1;
    let a = 1.0
        + libm::log((u4 + u2 * u2) / (u4 + 0.432)) / 49.0
        + libm::log(1.0 + third * third * third) / 18.7;
    let b = 0.564 * libm::pow((e - 0.9) / (e + 3.0), 0.053);
    f64::midpoint(e, 1.0) + 0.5 * (e - 1.0) * libm::pow(1.0 + 10.0 / u, -a * b)
}

/// A single strip without losses at a frequency, and at rest.
pub(super) struct Bare {
    pub impedance: f64,
    pub permittivity: f64,
    pub still_permittivity: f64,
    /// The exponent of the change of the impedance.
    pub power: f64,
}

/// How a strip changes with the frequency, for `product` in GHz mm.
pub(super) fn dispersed(u: f64, e: f64, (z0, e0): (f64, f64), product: f64) -> Bare {
    let f = product;
    let p1 = 0.27488 + (0.6315 + 0.525 / libm::pow(1.0 + 0.0157 * f, 20.0)) * u
        - 0.065_683 * libm::exp(-8.7513 * u);
    let p2 = 0.33622 * (1.0 - libm::exp(-0.03442 * e));
    let p3 = 0.0363 * libm::exp(-4.6 * u) * (1.0 - libm::exp(-libm::pow(f / 38.7, 4.97)));
    let p4 = 1.0 + 2.751 * (1.0 - libm::exp(-libm::pow(e / 15.916, 8.0)));
    let p = p1 * p2 * libm::pow((0.1844 + p3 * p4) * f, 1.5763);
    let now = e - (e - e0) / (1.0 + p);

    // R1, R2 and R6 stay below 20, as the authors advise.
    let r1 = (0.03891 * libm::pow(e, 1.4)).min(20.0);
    let r2 = (0.267 * libm::pow(u, 7.0)).min(20.0);
    let r3 = 4.766 * libm::exp(-3.228 * libm::pow(u, 0.641));
    let r4 = 0.016 + libm::pow(0.0514 * e, 4.524);
    let r5 = libm::pow(f / 28.843, 12.0);
    let r6 = (22.20 * libm::pow(u, 1.92)).min(20.0);
    let r7 = 1.206 - 0.3144 * libm::exp(-r1) * (1.0 - libm::exp(-r2));
    let r8 = 1.0
        + 1.275
            * (1.0
                - libm::exp(-0.004_625 * r3 * libm::pow(e, 1.674) * libm::pow(f / 18.365, 2.745)));
    let r9 =
        steep(e) * 5.086 * r4 * r5 / (0.3838 + 0.386 * r4) * libm::exp(-r6) / (1.0 + 1.2992 * r5);
    let r10 = 0.00044 * libm::pow(e, 2.136) + 0.0184;
    let sixth = libm::pow(f / 19.47, 6.0);
    let r11 = sixth / (1.0 + 0.0962 * sixth);
    let r12 = 1.0 / (1.0 + 0.00245 * u * u);
    let r13 = 0.9408 * libm::pow(now, r8) - 0.9603;
    let r14 = (0.9408 - r9) * libm::pow(e0, r8) - 0.9603;
    let r15 = 0.707 * r10 * libm::pow(f / 12.3, 1.097);
    let r16 = 1.0 + 0.0503 * e * e * r11 * (1.0 - libm::exp(-libm::pow(u / 15.0, 6.0)));
    let r17 = r7 * (1.0 - 1.1241 * r12 / r16 * libm::exp(-0.026 * libm::pow(f, 1.15656) - r15));
    Bare {
        impedance: z0 * libm::pow(r13 / r14, r17),
        permittivity: now,
        still_permittivity: e0,
        power: r17,
    }
}

/// `(e - 1)^6 / (1 + 10 (e - 1)^6)`.
pub(super) fn steep(e: f64) -> f64 {
    let sixth = libm::pow(e - 1.0, 6.0);
    sixth / (1.0 + 10.0 * sixth)
}

/// The attenuation by the metal in nepers for each metre. `air` is the impedance that
/// the strip would have in air: currents do not know of the board.
///
/// The factor for their distribution is that of Hammerstad and Jensen. With the
/// impedance in air it agrees within 2 % with the rule of H. A. Wheeler (1942), by
/// which the resistance follows from how the inductance changes if all metal
/// recedes, for strips of a hundredth of the height. With the impedance on the board
/// it would not.
pub(super) fn metal(
    substrate: &Substrate,
    width: f64,
    impedance: f64,
    air: f64,
    frequency: f64,
) -> f64 {
    let spread = libm::exp(-1.2 * libm::pow(air / VACUUM, 0.7));
    substrate.surface(frequency) * spread / (impedance * width)
}

impl Microstrip {
    /// A strip with a width in metres.
    ///
    /// # Errors
    ///
    /// Fails if a dimension is not above zero, or a number of the board has no
    /// meaning.
    pub fn new(substrate: Substrate, width: f64) -> Result<Self, Diagnostic> {
        substrate.check(&[("width of the strip", width)])?;
        Ok(Self { substrate, width })
    }

    /// The strip that has an impedance in ohms at a frequency in Hz.
    ///
    /// # Errors
    ///
    /// Fails if widths from 0.01 to 100 heights do not have it.
    pub fn with_impedance(
        substrate: Substrate,
        impedance: f64,
        frequency: f64,
    ) -> Result<Self, Diagnostic> {
        substrate.check(&[("impedance", impedance)])?;
        let range = (0.01 * substrate.height, 100.0 * substrate.height);
        let of = |width: f64| Self { substrate: substrate.clone(), width }.at(frequency).impedance;
        let width = width_for(impedance, range, of)?;
        Ok(Self { substrate, width })
    }

    /// The width in heights that a very thin strip needs to be like this one, in air
    /// and on the board.
    fn widths(&self) -> (f64, f64) {
        let own = &self.substrate;
        let (u, t) = (self.width / own.height, own.thickness / own.height);
        if t == 0.0 {
            return (u, u);
        }
        let ends = libm::tanh((6.517 * u).sqrt());
        let air = t / PI * libm::log(1.0 + 4.0 * E / t * ends * ends);
        let board = 0.5 * air * (1.0 + 1.0 / libm::cosh((own.permittivity - 1.0).sqrt()));
        (u + air, u + board)
    }

    /// The impedance and the effective permittivity at rest.
    fn still(&self) -> (f64, f64) {
        let (air, board) = self.widths();
        let own = effective(board, self.substrate.permittivity);
        let ratio = in_air(air) / in_air(board);
        (in_air(board) / own.sqrt(), own * ratio * ratio)
    }

    /// The wave on the line at a frequency in Hz.
    #[must_use]
    pub fn at(&self, frequency: f64) -> Guide {
        let own = &self.substrate;
        let (air, board) = self.widths();
        let product = 1e-6 * frequency * own.height;
        let bare = dispersed(board, own.permittivity, self.still(), product);
        Guide {
            impedance: bare.impedance,
            permittivity: bare.permittivity,
            conductor: metal(own, self.width, bare.impedance, in_air(air), frequency),
            dielectric: own.dielectric(bare.permittivity, frequency),
        }
    }

    /// How much longer a line seems that ends open, in metres.
    ///
    /// The formula is that of M. Kirschning, R. H. Jansen and N. H. L. Koster (1981),
    /// within 2.5 % for widths from 0.01 to 100 heights and permittivities up to 50.
    #[must_use]
    pub fn open_end(&self) -> f64 {
        let e = self.substrate.permittivity;
        let u = self.width / self.substrate.height;
        let own = self.still().1;
        let (a, b) = (libm::pow(own, 0.81), libm::pow(u, 0.8544));
        let q1 = 0.434_907 * (a + 0.26) / (a - 0.189) * (b + 0.236) / (b + 0.87);
        let q2 = 1.0 + libm::pow(u, 0.371) / (2.358 * e + 1.0);
        let q3 =
            1.0 + 0.5274 / libm::pow(own, 0.9236) * libm::atan(0.084 * libm::pow(u, 1.9413 / q2));
        let q4 = 1.0
            + 0.0377
                * (6.0 - 5.0 * libm::exp(0.036 * (1.0 - e)))
                * libm::atan(0.067 * libm::pow(u, 1.456));
        let q5 = 1.0 - 0.218 * libm::exp(-7.5 * u);
        self.substrate.height * q1 * q3 * q5 / q4
    }

    /// The line that this one is at a frequency in Hz. Its impedance and speed stay
    /// what they are there, and its losses grow as those of metal and dielectric do.
    /// Use this for runs over time.
    ///
    /// # Errors
    ///
    /// Fails if the losses fit no line.
    pub fn line(&self, frequency: f64) -> Result<Line, Diagnostic> {
        single(&self.at(frequency), frequency)
    }

    /// The S-parameters of a piece with a length in metres, with its dispersion.
    ///
    /// # Errors
    ///
    /// Fails like [`Line::network`].
    pub fn network(
        &self,
        length: f64,
        frequencies: &[f64],
        references: [Complex; 2],
    ) -> Result<Network, Diagnostic> {
        sweep(|own| self.line(own), length, frequencies, &references)
    }

    /// Where the formulas are not known to hold, between two frequencies in Hz.
    #[must_use]
    pub fn warnings(&self, lowest: f64, highest: f64) -> Vec<Diagnostic> {
        let mut list = Vec::new();
        let own = &self.substrate;
        range(own, self.width, highest, &mut list);
        own.skin_warning(lowest, &mut list);
        list
    }
}

/// Checks a strip for the formulas of a single one.
pub(super) fn range(own: &Substrate, width: f64, highest: f64, list: &mut Vec<Diagnostic>) {
    let u = width / own.height;
    let waves = own.height * highest / LIGHT;
    let what = "the width in heights";
    if (0.1..=10.0).contains(&u) || highest <= 0.0 {
        within(list, what, u, (0.01, 100.0), "impedance at rest");
    } else {
        within(list, what, u, (0.1, 10.0), "change of the impedance with the frequency");
    }
    let what = "the permittivity of the board";
    if highest > 0.0 {
        within(
            list,
            what,
            own.permittivity,
            (1.0, 18.0),
            "change of the impedance with the frequency",
        );
    } else {
        within(list, what, own.permittivity, (1.0, 128.0), "effective permittivity");
    }
    let what = "the height of the board in wavelengths of air";
    within(list, what, waves, (0.0, 0.1), "change of the impedance with the frequency");
    let what = "the thickness of the metal in widths of the strip";
    within(list, what, own.thickness / width, (0.0, 0.5), "correction for it");
}
