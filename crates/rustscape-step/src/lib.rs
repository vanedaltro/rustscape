//! Solids from STEP files, for bodies of mechanisms.
//!
//! A [`Model`] is what a file has: [`Part`]s with their [`Solid`]s, and where
//! the parts are in assemblies. A solid gives its
//! [`MassProperties`](rustscape_multibody::MassProperties) from exact
//! integrals over its faces, a closed [`Mesh`](rustscape_multibody::Mesh), and
//! [`Frame`](rustscape_multibody::Frame)s on its [`Feature`]s.
//!
//! An [`Assembly`] becomes a mechanism in the language Scape. It proposes
//! joints, and brings the text up to date when the file has changed. The
//! [`Vocabulary`] lets such texts name parts of STEP files.
//!
//! Files may come from anywhere. Reading one ends with an answer or an error,
//! never with a crash, and keeps to the [`Limits`].

mod accept;
mod assembly;
mod body;
mod bridge;
mod contacts;
mod curve;
mod features;
mod mass;
mod mesh;
mod model;
mod patches;
mod propose;
mod records;
mod shapes;
mod solid;
mod spline;
mod spots;
mod surface;
mod text;
mod tree;
mod update;
mod vector;
mod vocabulary;
mod write;

pub use accept::Chosen;
pub use assembly::{Assembly, Placement, name_like};
pub use features::{Feature, FeatureKind, Site, SiteKind};
pub use model::{Limits, Model, Part, Placed};
pub use patches::Patch;
pub use propose::{Confidence, JointKind, Proposal, Proposals, Side};
pub use solid::{Face, Solid};
pub use spots::Spot;
pub use update::{Change, Updated, Updating};
pub use vocabulary::Vocabulary;
pub use write::{Mass, Writing, Written};

/// How messages write a place.
pub(crate) fn place(own: rustscape_multibody::Vector) -> String {
    let [x, y, z] = own.map(|x| (x * 1e6).round() / 1e3 + 0.0);
    format!("({x}, {y}, {z}) mm")
}
