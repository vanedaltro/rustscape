//! Strips in the middle between two planes.
// Short names as in the publications.
#![allow(clippy::many_single_char_names)]

use std::f64::consts::PI;

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::{Guide, Substrate, VACUUM, elliptic, outside, pair, single, width_for, within};
use crate::line::{LIGHT, Line};
use crate::network::Network;

/// A strip in the middle of a board between two planes. Its waves have the speed that
/// the board gives them, at all frequencies.
///
/// A very thin strip has the exact impedance of S. B. Cohn (1954). For others it is
/// that of H. A. Wheeler (1978), within 0.5 % for strips that are not wider than ten
/// times the space between the planes.
#[derive(Debug, Clone, PartialEq)]
pub struct Stripline {
    /// The board, whose height is the distance between the planes.
    pub substrate: Substrate,
    /// The width of the strip in metres.
    pub width: f64,
}

/// The widest strip in distances of the planes. Far beyond, the modulus of the elliptic
/// integrals is smaller than any number.
const WIDEST: f64 = 100.0;

/// The impedance in air for a width `w`, a thickness `t` and a distance `b`.
fn in_air(w: f64, t: f64, b: f64) -> f64 {
    if t == 0.0 {
        let angle = 0.5 * PI * w / b;
        return 0.25 * VACUUM * elliptic(1.0 / libm::cosh(angle), libm::tanh(angle));
    }
    let (x, u) = (t / b, w / b);
    let m = 6.0 / (3.0 + 2.0 * x / (1.0 - x));
    let ends = libm::pow(x / (2.0 - x), 2.0) + libm::pow(0.0796 * x / (u + 1.1 * x), m);
    let wider = x / (PI * (1.0 - x)) * (1.0 - 0.5 * libm::log(ends));
    let c = 8.0 / (PI * (u / (1.0 - x) + wider));
    VACUUM / (4.0 * PI) * libm::log(1.0 + 0.5 * c * (c + (c * c + 6.27).sqrt()))
}

impl Stripline {
    /// A strip with a width in metres.
    ///
    /// # Errors
    ///
    /// Fails if a dimension is not above zero, a number of the board has no meaning, or
    /// the strip fills the space between the planes or is wider than 100 times that space.
    pub fn new(substrate: Substrate, width: f64) -> Result<Self, Diagnostic> {
        check(&substrate, width, &[("width of the strip", width)])?;
        Ok(Self { substrate, width })
    }

    /// The strip that has an impedance in ohms.
    ///
    /// # Errors
    ///
    /// Fails if widths from 0.01 to 100 distances of the planes do not have it.
    pub fn with_impedance(substrate: Substrate, impedance: f64) -> Result<Self, Diagnostic> {
        check(&substrate, 0.0, &[("impedance", impedance)])?;
        let range = (0.01 * substrate.height, WIDEST * substrate.height);
        let slow = substrate.permittivity.sqrt();
        let of = |width: f64| in_air(width, substrate.thickness, substrate.height) / slow;
        let width = width_for(impedance, range, of)?;
        Ok(Self { substrate, width })
    }

    /// The wave on the line at a frequency in Hz.
    ///
    /// The losses of the metal follow by the rule of H. A. Wheeler (1942) from how the
    /// inductance changes if all metal recedes. They need a thickness of the metal, and
    /// are zero without one.
    #[must_use]
    pub fn at(&self, frequency: f64) -> Guide {
        let own = &self.substrate;
        let (w, t, b) = (self.width, own.thickness, own.height);
        let impedance = in_air(w, t, b) / own.permittivity.sqrt();
        let resistance = if t == 0.0 {
            0.0
        } else {
            let step = 1e-4 * t.min(w);
            let moved = |by: f64| in_air(w - 2.0 * by, t - 2.0 * by, b + 2.0 * by);
            own.surface(frequency) * (moved(step) - moved(-step)) / (2.0 * step * VACUUM)
        };
        Guide {
            impedance,
            permittivity: own.permittivity,
            conductor: 0.5 * resistance / impedance,
            dielectric: own.dielectric(own.permittivity, frequency),
        }
    }

    /// The line with its losses. `frequency` in Hz is where those of the dielectric and
    /// of a rough metal are exact.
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

    /// Where the formulas are not known to hold, between two frequencies in Hz.
    #[must_use]
    pub fn warnings(&self, lowest: f64, highest: f64) -> Vec<Diagnostic> {
        let mut list = Vec::new();
        let own = &self.substrate;
        if own.thickness > 0.0 {
            let what = "the width in distances of the planes";
            within(
                &mut list,
                what,
                self.width / own.height,
                (0.0, 10.0),
                "formula for thick strips",
            );
            own.skin_warning(lowest, &mut list);
        } else {
            thin(own, &mut list);
        }
        other_waves(own, self.width, highest, &mut list);
        list
    }
}

/// Warns if metal without a thickness should have losses.
pub(super) fn thin(own: &Substrate, list: &mut Vec<Diagnostic>) {
    if own.conductivity.is_finite() {
        list.push(outside(
            "the losses of the metal are left out, as it has no thickness".to_owned(),
        ));
    }
}

/// Warns if waves can also travel in other ways between the planes.
fn other_waves(own: &Substrate, width: f64, highest: f64, list: &mut Vec<Diagnostic>) {
    let slow = own.permittivity.sqrt();
    let half = 0.5 * LIGHT / slow / (width + 0.25 * PI * own.height);
    if highest > half {
        list.push(outside(format!(
            "above about {half:.3e} Hz a strip of this width carries other waves too"
        )));
    }
}

fn check(own: &Substrate, width: f64, strip: &[(&str, f64)]) -> Result<(), Diagnostic> {
    own.check(strip)?;
    if own.thickness >= own.height {
        return Err(crate::unusable("the strip is thicker than the space between the planes"));
    }
    if width > WIDEST * own.height {
        let text = format!("a strip cannot be wider than {WIDEST} distances of the planes");
        return Err(crate::unusable(text).help("it is a plate, whose edges do not matter"));
    }
    Ok(())
}

/// Two equal, very thin strips beside each other in the middle between two planes, with
/// the exact impedances of S. B. Cohn (1955). Losses of the metal are left out.
#[derive(Debug, Clone, PartialEq)]
pub struct CoupledStripline {
    /// The board, whose height is the distance between the planes.
    pub substrate: Substrate,
    /// The width of each strip in metres.
    pub width: f64,
    /// The gap between them in metres.
    pub gap: f64,
}

impl CoupledStripline {
    /// Two strips with a width and a gap in metres.
    ///
    /// # Errors
    ///
    /// Fails if a dimension is not above zero, a number of the board has no meaning, a
    /// strip is wider than 100 distances of the planes, or the metal has a thickness.
    pub fn new(substrate: Substrate, width: f64, gap: f64) -> Result<Self, Diagnostic> {
        let strips = [("width of the strips", width), ("gap between the strips", gap)];
        check(&substrate, width, &strips)?;
        if substrate.thickness > 0.0 {
            return Err(crate::unusable("two strips between planes must have no thickness")
                .help("their exact impedances are known for very thin metal only"));
        }
        Ok(Self { substrate, width, gap })
    }

    /// The even and the odd mode at a frequency in Hz.
    #[must_use]
    pub fn at(&self, frequency: f64) -> (Guide, Guide) {
        let own = &self.substrate;
        let e = own.permittivity;
        let turn = 0.5 * PI / own.height;
        let (one, both) =
            (libm::tanh(turn * self.width), libm::tanh(turn * (self.width + self.gap)));
        let guide = |k: f64, other: f64| Guide {
            impedance: 0.25 * VACUUM / e.sqrt() * elliptic(other, k),
            permittivity: e,
            conductor: 0.0,
            dielectric: own.dielectric(e, frequency),
        };
        // 1 - k^2 from the sizes of both factors, without a difference of equal numbers.
        let (even, odd) = (one * both, one / both);
        let sech = |x: f64| 1.0 / libm::cosh(turn * x);
        let (a, c) = (sech(self.width), sech(self.width + self.gap));
        let even_other = (a * a + c * c - a * a * c * c).sqrt();
        // cosh^2(x) - cosh^2(y) = sinh(x + y) sinh(x - y), with hyperbolic sines without
        // their growth, which has no limit for wide gaps.
        let small = |x: f64| -libm::expm1(-2.0 * turn * x);
        let odd_other = a * (small(2.0 * self.width + self.gap) * small(self.gap)).sqrt()
            / small(self.width + self.gap);
        (guide(even, even_other), guide(odd, odd_other))
    }

    /// The line with the losses of the board, which are exact at `frequency` in Hz.
    ///
    /// # Errors
    ///
    /// Fails if the losses fit no line.
    pub fn line(&self, frequency: f64) -> Result<Line, Diagnostic> {
        let (even, odd) = self.at(frequency);
        pair(&even, &odd, frequency)
    }

    /// The S-parameters of a piece with a length in metres. Ports 1 and 2 are the ends of
    /// the first strip, 3 and 4 those of the second.
    ///
    /// # Errors
    ///
    /// Fails like [`Line::network`].
    pub fn network(
        &self,
        length: f64,
        frequencies: &[f64],
        references: [Complex; 4],
    ) -> Result<Network, Diagnostic> {
        super::sweep(|own| self.line(own), length, frequencies, &references)
    }

    /// What the formulas leave out up to a frequency in Hz.
    #[must_use]
    pub fn warnings(&self, highest: f64) -> Vec<Diagnostic> {
        let mut list = Vec::new();
        thin(&self.substrate, &mut list);
        other_waves(&self.substrate, 2.0 * self.width + self.gap, highest, &mut list);
        list
    }
}
