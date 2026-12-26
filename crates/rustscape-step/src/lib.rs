//! Solids from STEP files, for bodies of mechanisms.
//!
//! A [`Model`] is what a file has: [`Part`]s with their [`Solid`]s, and where
//! the parts are in assemblies. A solid gives its
//! [`MassProperties`](rustscape_multibody::MassProperties) from exact
//! integrals over its faces, a closed [`Mesh`](rustscape_multibody::Mesh), and
//! [`Frame`](rustscape_multibody::Frame)s on its [`Feature`]s.
//!
//! Files may come from anywhere. Reading one ends with an answer or an error,
//! never with a crash, and keeps to the [`Limits`].

mod body;
mod bridge;
mod curve;
mod features;
mod mass;
mod mesh;
mod model;
mod records;
mod shapes;
mod solid;
mod spline;
mod surface;
mod tree;
mod vector;

pub use features::{Feature, FeatureKind};
pub use model::{Limits, Model, Part, Placed};
pub use solid::{Face, Solid};

/// How messages write a place.
pub(crate) fn place(own: rustscape_multibody::Vector) -> String {
    let [x, y, z] = own.map(|x| (x * 1e6).round() / 1e3 + 0.0);
    format!("({x}, {y}, {z}) mm")
}
