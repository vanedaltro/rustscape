//! Lines on boards, from their dimensions.
//!
//! All formulas come from publications, which `docs/references.md` names. Each holds
//! within a range, and the `warnings` of a line say where it is left. Lengths are in
//! metres.

mod coplanar;
mod coupled;
mod microstrip;
mod strip;

pub use coplanar::Coplanar;
pub use coupled::CoupledMicrostrip;
pub use microstrip::Microstrip;
pub use strip::{CoupledStripline, Stripline};

use std::f64::consts::{FRAC_2_PI, PI};

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::line::{LIGHT, Line, both};
use crate::matrix::Matrix;
use crate::network::Network;
use crate::unusable;

/// The permeability of vacuum in H/m, as it was exact until 2019.
const MU0: f64 = 4e-7 * PI;

/// The impedance of waves in vacuum in ohms.
const VACUUM: f64 = MU0 * LIGHT;

/// The board below or around a strip.
#[derive(Debug, Clone, PartialEq)]
pub struct Substrate {
    /// The relative permittivity, one or more.
    pub permittivity: f64,
    /// The thickness in metres. For strip lines, this is the distance between both
    /// planes.
    pub height: f64,
    /// The thickness of the strips in metres. Zero stands for very thin.
    pub thickness: f64,
    /// The loss tangent of the board.
    pub loss_tangent: f64,
    /// The conductivity of the metal in S/m, infinite for no losses.
    pub conductivity: f64,
    /// The roughness of the metal in metres, as its effective value.
    pub roughness: f64,
}

impl Substrate {
    /// A board without losses and with very thin strips.
    #[must_use]
    pub fn new(permittivity: f64, height: f64) -> Self {
        Self {
            permittivity,
            height,
            thickness: 0.0,
            loss_tangent: 0.0,
            conductivity: f64::INFINITY,
            roughness: 0.0,
        }
    }

    /// Fails if a number has no meaning, among them those of a strip, which are above
    /// zero.
    fn check(&self, strip: &[(&str, f64)]) -> Result<(), Diagnostic> {
        let above = |own: f64| own > 0.0 && own.is_finite();
        let least = |own: f64| own >= 0.0 && own.is_finite();
        let mut list = vec![
            ("height of the board", self.height, above(self.height)),
            ("permittivity", self.permittivity, least(self.permittivity - 1.0)),
            ("thickness of the metal", self.thickness, least(self.thickness)),
            ("loss tangent", self.loss_tangent, least(self.loss_tangent)),
            ("conductivity", self.conductivity, self.conductivity > 0.0),
            ("roughness", self.roughness, least(self.roughness)),
        ];
        list.extend(strip.iter().map(|(name, own)| (*name, *own, above(*own))));
        match list.iter().find(|own| !own.2) {
            Some((name, own, _)) => Err(unusable(format!("the {name} cannot be {own}"))),
            None => Ok(()),
        }
    }

    /// The depth of the skin effect in metres.
    fn skin_depth(&self, frequency: f64) -> f64 {
        (1.0 / (PI * frequency * MU0 * self.conductivity)).sqrt()
    }

    /// The resistance of a square of the surface in ohms, with that of its roughness.
    fn surface(&self, frequency: f64) -> f64 {
        if self.conductivity.is_infinite() || frequency <= 0.0 {
            return 0.0;
        }
        let depth = self.skin_depth(frequency);
        let ratio = self.roughness / depth;
        (1.0 + FRAC_2_PI * libm::atan(1.4 * ratio * ratio)) / (self.conductivity * depth)
    }

    /// The attenuation by the board in nepers for each metre, where the effective
    /// permittivity of a line says how much of the field is in it.
    fn dielectric(&self, effective: f64, frequency: f64) -> f64 {
        let filled = if self.permittivity > 1.0 + 1e-9 {
            (effective - 1.0) / (self.permittivity - 1.0)
        } else {
            1.0
        };
        PI * frequency / LIGHT * self.permittivity * filled * self.loss_tangent / effective.sqrt()
    }

    /// Warns if the skin effect is not the whole loss of the metal.
    fn skin_warning(&self, lowest: f64, list: &mut Vec<Diagnostic>) {
        if self.conductivity.is_infinite() {
            return;
        }
        // At rest, the depth has no limit, and the resistance of the metal is left out.
        if self.thickness < 3.0 * self.skin_depth(lowest.max(0.0)) {
            list.push(outside(format!(
                "at {lowest} Hz the metal is thinner than three skin depths, so its losses are higher \
                 than those given"
            )));
        }
    }
}

/// A warning that a formula is used where nobody has shown that it holds.
fn outside(text: String) -> Diagnostic {
    Diagnostic::warning("outside-formula", text)
}

/// Adds a warning if a number is not within the range of a formula.
fn within(list: &mut Vec<Diagnostic>, what: &str, own: f64, (from, to): (f64, f64), of: &str) {
    if !(from * (1.0 - 1e-9)..=to * (1.0 + 1e-9)).contains(&own) {
        list.push(outside(format!("{what} is {own:.4}, and the {of} holds from {from} to {to}")));
    }
}

/// What a wave on a line does at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Guide {
    /// The impedance in ohms, without losses.
    pub impedance: f64,
    /// The effective permittivity: the square of the speed of light over that of the
    /// wave.
    pub permittivity: f64,
    /// The attenuation by the metal in nepers for each metre. One neper is 8.686 dB.
    pub conductor: f64,
    /// The attenuation by the board in nepers for each metre.
    pub dielectric: f64,
}

impl Guide {
    /// The length of a wave in metres at a frequency in Hz.
    #[must_use]
    pub fn wavelength(&self, frequency: f64) -> f64 {
        LIGHT / (frequency * self.permittivity.sqrt())
    }

    /// The skin effect and the loss of the dielectric that give these attenuations.
    fn losses(&self, frequency: f64) -> (f64, f64) {
        if frequency <= 0.0 {
            return (0.0, 0.0);
        }
        let skin = 2.0 * self.conductor * self.impedance / frequency.sqrt();
        (skin, self.dielectric / (PI * frequency * self.impedance))
    }
}

/// The nearest frequency for which the loss of a dielectric can be given.
fn known(frequency: f64) -> f64 {
    frequency.clamp(1e4, 1e12)
}

/// A line of one conductor that is like a guide at a frequency.
fn single(own: &Guide, frequency: f64) -> Result<Line, Diagnostic> {
    let (skin, loss) = own.losses(frequency);
    Line::single(own.impedance, own.permittivity)?
        .with_skin(&[skin])?
        .with_loss(&[loss], known(frequency))
}

/// Two equal conductors with an even and an odd mode.
fn pair(even: &Guide, odd: &Guide, frequency: f64) -> Result<Line, Diagnostic> {
    let (e, o) = (even.losses(frequency), odd.losses(frequency));
    Line::pair((even.impedance, even.permittivity), (odd.impedance, odd.permittivity))?
        .with_skin(&both(e.0, o.0))?
        .with_loss(&both(e.1, o.1), known(frequency))
}

/// The network of a line whose values change with the frequency.
fn sweep(
    line: impl Fn(f64) -> Result<Line, Diagnostic>,
    length: f64,
    frequencies: &[f64],
    references: &[Complex],
) -> Result<Network, Diagnostic> {
    let mut list: Vec<Matrix> = Vec::new();
    for frequency in frequencies {
        let own = line(*frequency)?.network(length, &[*frequency], references)?;
        list.extend(own.matrices().iter().cloned());
    }
    Network::new(frequencies.to_vec(), references.to_vec(), list)
}

/// The ratio `K(k) / K(k')` of complete elliptic integrals of the first kind, by
/// the arithmetic-geometric mean of C. F. Gauss. Both moduli are given, since one of
/// them can be so close to one that the other could not follow from it.
fn elliptic(k: f64, other: f64) -> f64 {
    let mean = |own: f64| {
        let (mut a, mut b) = (1.0_f64, own);
        while (a - b).abs() > 1e-15 * a {
            (a, b) = (f64::midpoint(a, b), (a * b).sqrt());
        }
        // Not `a`, which would hide that `own` is not a number.
        f64::midpoint(a, b)
    };
    mean(k) / mean(other)
}

/// The width between two others for which a falling function has a value.
fn width_for(
    wanted: f64,
    (mut low, mut high): (f64, f64),
    impedance: impl Fn(f64) -> f64,
) -> Result<f64, Diagnostic> {
    if !(impedance(high)..=impedance(low)).contains(&wanted) {
        let text = format!(
            "{wanted} ohms are not between {:.1} and {:.1}, which this board permits",
            impedance(high),
            impedance(low)
        );
        return Err(unusable(text));
    }
    for _ in 0..80 {
        let middle = (low * high).sqrt();
        if impedance(middle) > wanted { low = middle } else { high = middle }
    }
    Ok((low * high).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elliptic_integrals() {
        // Equal moduli, and the values of K at 0 and 0.8 in tables: 1.5707963 and
        // 1.9953028, with 1.7507538 at 0.6.
        let half = 0.5_f64.sqrt();
        assert!((elliptic(half, half) - 1.0).abs() < 1e-15);
        assert!((elliptic(0.8, 0.6) - 1.995_302_8 / 1.750_753_8).abs() < 1e-7);
        // For a very small modulus, K' is ln(4/k).
        let k: f64 = 1e-6;
        let wanted = 0.5 * PI / libm::log(4.0 / k);
        assert!((elliptic(k, (1.0 - k * k).sqrt()) / wanted - 1.0).abs() < 1e-9);
    }
}
