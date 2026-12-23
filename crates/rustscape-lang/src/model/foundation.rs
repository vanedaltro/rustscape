//! The part of the standard library that is built in.
//!
//! The files are this project's own work. They have the names that user files
//! refer to; everything else about them was written for this library.

macro_rules! files {
    ($($path:literal),* $(,)?) => {
        &[$((
            concat!("foundation/", $path),
            include_str!(concat!("../../library/foundation/", $path)),
        )),*]
    };
}

/// The files with their paths.
pub(super) const FILES: &[(&str, &str)] = files![
    "electrical/branch.scape",
    "electrical/electrical.scape",
    "electrical/elements/capacitor.scape",
    "electrical/elements/inductor.scape",
    "electrical/elements/reference.scape",
    "electrical/elements/resistor.scape",
    "electrical/sources/dc_voltage.scape",
    "mechanical/rotational/branch.scape",
    "mechanical/rotational/rotational.scape",
    "mechanical/translational/branch.scape",
    "mechanical/translational/translational.scape",
];

/// The namespace of the library.
pub(super) const ROOT: &str = "foundation";

/// What to do if a network of a domain has no reference. The potentials of the
/// other domains have an absolute meaning, so they need none.
const ADVICE: &[(&str, &str)] = &[
    (
        "foundation.electrical.electrical",
        "connect a `foundation.electrical.elements.reference`, or write `connect(node, *)`",
    ),
    (
        "foundation.mechanical.rotational.rotational",
        "connect a node to the fixed frame, as `connect(node, *)` does",
    ),
    (
        "foundation.mechanical.translational.translational",
        "connect a node to the fixed frame, as `connect(node, *)` does",
    ),
];

/// The advice for a domain, if its networks need a reference.
pub(super) fn reference_advice(domain: &str) -> Option<&'static str> {
    ADVICE.iter().find(|(name, _)| *name == domain).map(|(_, advice)| *advice)
}
