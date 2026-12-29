//! Three-dimensional mechanics of rigid bodies and beams.
//!
//! A [`Mechanism`] describes bodies with their [`MassProperties`], [`Beam`]s
//! that bend, the [`Joint`]s between them, loops, contacts, and one-dimensional
//! ports.
//! [`Mechanism::assemble`] orders the bodies and closes the loops. The
//! [`Assembled`] mechanism computes places, velocities, accelerations and
//! efforts for single moments, and becomes a component of the equation model
//! that runs together with motors, gears, hydraulics and controllers.

mod assemble;
mod assembled;
mod balance;
mod beam;
mod cable;
mod contact;
mod convex;
mod curve;
mod described;
mod drive;
mod dynamics;
mod elastic;
mod equations;
mod inverse;
mod jet;
mod joint;
mod kept;
mod layout;
mod lines;
mod loops;
mod mass;
mod math;
mod mechanism;
mod mesh;
mod mooring;
mod panels;
mod part;
mod polytope;
mod pressure;
mod recording;
mod sea;
mod seen;
mod shape;
mod surface;
mod symbol;
mod urdf;
mod water;
mod words;
mod world;

pub use assembled::{Assembled, Reaction, State};
pub use beam::{Beam, Material, Profile};
pub use cable::Cable;
pub use contact::{Contact, Shape};
pub use curve::Curve;
pub use described::{Drawn, Solids, Vocabulary};
pub use equations::Domains;
pub use inverse::{Reach, Target};
pub use joint::{Joint, Law, Limits};
pub use kept::lacks_water;
pub use lines::{Knot, MooringLine, Rope};
pub use mass::MassProperties;
pub use math::{Frame, Matrix, Scalar, Spatial, Vector};
pub use mechanism::{BeamId, BodyId, JointId, Mechanism, Solid};
pub use mesh::{Files, Mesh};
pub use mooring::{Mooring, MooringTable};
pub use part::Mechanisms;
pub use pressure::Pressure;
pub use recording::Recording;
pub use sea::{Drag, Morison, Waves};
pub use urdf::{Drive, Import, Robot};
pub use water::{AddedMass, Buoyancy, Memory};

/// A length as text, without the digits that rounding leaves.
pub(crate) fn short(x: f64) -> String {
    let rounded = (x * 1e6).round() / 1e6;
    if rounded.is_finite() { rounded.to_string() } else { x.to_string() }
}

/// A small count as a number.
pub(crate) fn float(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::from(u32::MAX), f64::from)
}
