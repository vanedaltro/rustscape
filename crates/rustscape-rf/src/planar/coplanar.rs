//! A strip between two planes on the same side of a board.
// Short names as in the publications.
#![allow(clippy::many_single_char_names)]

use std::f64::consts::{FRAC_2_PI, LN_2, PI};

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::strip::thin;
use super::{Guide, Substrate, VACUUM, elliptic, outside, single};
use crate::line::{LIGHT, Line};
use crate::network::Network;

/// A very thin strip between two wide planes, all on one side of a board.
///
/// The formulas come from conformal mapping, as G. Ghione and C. Naldi (1984) give them:
/// exact for a board that fills half of the space, and close for others, whose surface
/// in the slots is taken as if no field passed through it. They hold for waves that are
/// long beside the line. Losses of the metal and its thickness are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Coplanar {
    /// The board. It has air below, or a plane if `backed`.
    pub substrate: Substrate,
    /// The width of the strip in metres.
    pub width: f64,
    /// The width of each slot in metres.
    pub slot: f64,
    /// Whether the other side of the board is a plane.
    pub backed: bool,
}

impl Coplanar {
    /// A strip with a width and slots in metres, without a plane below.
    ///
    /// # Errors
    ///
    /// Fails if a dimension is not above zero, a number of the board has no meaning, or
    /// the metal has a thickness.
    pub fn new(substrate: Substrate, width: f64, slot: f64) -> Result<Self, Diagnostic> {
        substrate.check(&[("width of the strip", width), ("width of the slots", slot)])?;
        if substrate.thickness > 0.0 {
            return Err(crate::unusable("a coplanar line must have no thickness of its metal")
                .help("its formulas are for very thin metal"));
        }
        Ok(Self { substrate, width, slot, backed: false })
    }

    /// The wave on the line at a frequency in Hz.
    #[must_use]
    pub fn at(&self, frequency: f64) -> Guide {
        let own = &self.substrate;
        let (w, s, all) = (self.width, self.slot, self.width + 2.0 * self.slot);
        let above = elliptic(w / all, (4.0 * s * (w + s)).sqrt() / all);
        let turn = 0.5 * PI / own.height;
        let (a, b) = (0.5 * w * turn, 0.5 * all * turn);
        let (sum, difference) = ((w + s) * turn, s * turn);
        // Hyperbolic sines without their growth, which has no limit for thin boards.
        let small = |x: f64| -libm::expm1(-2.0 * x);
        // sinh^2(b) - sinh^2(a) = sinh(b + a) sinh(b - a)
        let rest = (small(sum) * small(difference)).sqrt() / small(b);
        let (impedance, permittivity) = if self.backed {
            let below = if a > 100.0 {
                // `K(k')` is `pi/2` here, and `K(k) = ln(4 / k')`.
                FRAC_2_PI * (a + LN_2 - libm::log(rest))
            } else {
                elliptic(libm::tanh(a) / libm::tanh(b), rest / libm::cosh(a))
            };
            let filled = below / (above + below);
            let e = 1.0 + filled * (own.permittivity - 1.0);
            (0.5 * VACUUM / (above + below) / e.sqrt(), e)
        } else {
            let below = elliptic(libm::exp(a - b) * small(a) / small(b), rest);
            let e = 1.0 + 0.5 * (own.permittivity - 1.0) * below / above;
            (0.25 * VACUUM / above / e.sqrt(), e)
        };
        Guide {
            impedance,
            permittivity,
            conductor: 0.0,
            dielectric: own.dielectric(permittivity, frequency),
        }
    }

    /// The line with the losses of the board, which are exact at `frequency` in Hz.
    ///
    /// # Errors
    ///
    /// Fails if the losses fit no line.
    pub fn line(&self, frequency: f64) -> Result<Line, Diagnostic> {
        single(&self.at(frequency), frequency)
    }

    /// The S-parameters of a piece with a length in metres.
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
        super::sweep(|own| self.line(own), length, frequencies, &references)
    }

    /// What the formulas leave out up to a frequency in Hz.
    #[must_use]
    pub fn warnings(&self, highest: f64) -> Vec<Diagnostic> {
        let mut list = Vec::new();
        thin(&self.substrate, &mut list);
        let wave = LIGHT / (highest * self.substrate.permittivity.sqrt());
        let all = self.width + 2.0 * self.slot;
        if all > 0.1 * wave {
            list.push(outside(format!(
                "at {highest} Hz the line is wider than a tenth of a wavelength in the board, and \
                 dispersion is left out"
            )));
        }
        list
    }
}
