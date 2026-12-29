//! Radio circuits as networks with waves at their ports.
//!
//! A [`Network`] has the S-parameters of a circuit over frequency, for any
//! number of ports and any reference impedances. It gives the forms Z, Y and
//! ABCD, the [stability](Stability) of an amplifier, its largest gain and the
//! delay of groups. [`NoiseParameters`] say how much noise a two-port adds.
//! [`Touchstone`] reads and writes the files that most programs and measuring
//! devices share, and [`Rational`] is a model of such a file in time that never
//! gives out more energy than it got.
//!
//! A [`Line`] has one or more conductors with losses. It gives a network over
//! frequency, and with [`LineModel`] a component over time. [`Microstrip`],
//! [`Stripline`] and others find the line from its dimensions.
//!
//! Nothing here depends on a model. All numbers are in SI units, frequencies in
//! Hz, and they have the same bits on every computer.
//!
//! # The waves
//!
//! These are the power waves of K. Kurokawa (1965). At a port with the voltage
//! `v`, the current `i` into the network and the reference impedance `Z`, whose
//! real part is above zero:
//!
//! ```text
//! a = (v + Z i) / (2 sqrt(Re Z))          what comes in
//! b = (v - conj(Z) i) / (2 sqrt(Re Z))    what goes out
//! ```
//!
//! `v` and `i` are effective values here, so `|a|^2 - |b|^2` is the power into
//! the port. `S(to, from)` is `b` at one port for `a` at another, while the
//! others get nothing. For real references these are the usual waves of lines.
//! With complex ones, other programs may use another definition, and then have
//! other numbers.

mod fit;
mod least;
mod line;
mod matrix;
mod network;
mod noise;
mod passive;
mod planar;
mod stability;
mod text;
mod touchstone;

pub use fit::{Pole, Rational, RationalOptions};
pub use line::{Line, LineModel, LineOptions};
pub use matrix::Matrix;
pub use network::{Beyond, Network, Place};
pub use noise::{NoiseParameters, T0, cascade_noise, thermal_waves};
pub use planar::{
    Coplanar, CoupledMicrostrip, CoupledStripline, Guide, Microstrip, Stripline, Substrate,
};
pub use rustscape_solve::Complex;
pub use stability::Stability;
pub use touchstone::{Format, FrequencyUnit, Parameter, Touchstone, Version, WriteOptions};

use rustscape_ir::Diagnostic;

/// The error for arguments that have no meaning.
fn unusable(why: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-argument", why)
}
