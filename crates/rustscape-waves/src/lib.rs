//! Waves, and what water does to floating bodies.
//!
//! [`Coefficients`] hold what a solver for potential flow has computed for
//! bodies in waves: added mass, damping and wave forces for each frequency.
//! [`open`] reads them from the files of WEC-Sim, Capytaine, NEMOH, WAMIT and
//! Aqwa, and [`Coefficients::check`] reports values that no body can have.
//! [`Memory`] turns the damping into equations that never give out energy. A
//! [`Sea`] is a sum of waves, from a [`Spectrum`] or from measured heights,
//! [`Heave`] writes a body that moves along one line as a component in
//! Scape, and [`Floating`] writes bodies that move freely as a mechanism. A
//! [`Catenary`] is a mooring line at rest, and [`Holding`] what several of them do
//! to a body.
//!
//! Nothing here depends on a solver of the engine. All numbers are in SI units
//! and angles in radians, and they have the same bits on every computer.
//!
//! # Conventions
//!
//! The axis `z` points up from the surface at rest. A wave with the amplitude
//! `a` that travels in the direction `b`, counted from `x` towards `y`, has the
//! height `a*cos(w*t - k*(x*cos(b) + y*sin(b)) + phase)`. The complex wave force
//! `X` of a wave that has its crest at the origin at the time zero stands for the
//! force `a*Re(X*exp(i*w*t))`. Motions are surge, sway, heave, roll, pitch and
//! yaw, and moments are about the [reference point](Body::reference) of each
//! body. Readers convert what a program does in another way.

mod catenary;
mod check;
mod coefficients;
mod dispersion;
mod fit;
mod floating;
mod fourier;
mod kernel;
mod memory;
mod moor;
mod numbers;
mod read;
mod replace;
mod sea;
mod spectrum;
mod write;

pub use catenary::{Catenary, Hanging, Holding, MooredLine};
pub use check::{Band, Finding, Kind, Repair};
pub use coefficients::{Body, Coefficients, MOTIONS, Motion};
pub use dispersion::wave_number;
pub use floating::{Floating, Hull};
pub use kernel::Kernel;
pub use memory::{Errors, FitOptions, Memory};
pub use moor::LineTable;
pub use numbers::{Complex, Matrix};
pub use read::{Nemoh, ReadOptions, open, read_aqwa, read_capytaine, read_wamit, read_wec_sim};
pub use sea::{Harmonic, Returns, Sea, SeaOptions, Wave, soft_start};
pub use spectrum::Spectrum;
pub use write::Heave;

use rustscape_ir::Diagnostic;

/// The error for arguments that have no meaning.
fn unusable(why: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-argument", why)
}
