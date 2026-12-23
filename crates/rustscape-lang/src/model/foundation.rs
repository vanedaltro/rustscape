//! The part of the standard library that is built in.
//!
//! The files are this project's own work. They have the names that user files
//! refer to; everything else about them was written for this library.

macro_rules! files {
    ($($path:literal),* $(,)?) => {
        &[$((
            $path,
            include_str!(concat!("../../library/", $path)),
        )),*]
    };
}

/// The files with their paths.
pub(super) const FILES: &[(&str, &str)] = files![
    "foundation/electrical/branch.scape",
    "foundation/electrical/electrical.scape",
    "foundation/electrical/elements/capacitor.scape",
    "foundation/electrical/elements/inductor.scape",
    "foundation/electrical/elements/reference.scape",
    "foundation/electrical/elements/resistor.scape",
    "foundation/electrical/sources/dc_voltage.scape",
    "foundation/mechanical/rotational/branch.scape",
    "foundation/mechanical/rotational/rotational.scape",
    "foundation/mechanical/translational/branch.scape",
    "foundation/mechanical/translational/translational.scape",
    "simscape/enum/assert/action.scape",
    "simscape/enum/extrapolation.scape",
    "simscape/enum/interpolation.scape",
    "simscape/fault/triggertype.scape",
];

/// The namespace of domains and components.
pub(super) const ROOT: &str = "foundation";

/// The namespace of enumerations for options of the language.
pub(super) const OPTIONS: &str = "simscape";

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
