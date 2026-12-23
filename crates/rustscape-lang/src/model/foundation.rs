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
    "foundation/electrical/band_limited_amplifier.scape",
    "foundation/electrical/branch.scape",
    "foundation/electrical/electrical.scape",
    "foundation/electrical/elements/band_limited_op_amp.scape",
    "foundation/electrical/elements/capacitor.scape",
    "foundation/electrical/elements/controlled_switch.scape",
    "foundation/electrical/elements/diode.scape",
    "foundation/electrical/elements/exponential_diode.scape",
    "foundation/electrical/elements/gyrator.scape",
    "foundation/electrical/elements/ideal_transformer.scape",
    "foundation/electrical/elements/inductor.scape",
    "foundation/electrical/elements/mutual_inductor.scape",
    "foundation/electrical/elements/op_amp.scape",
    "foundation/electrical/elements/open_circuit.scape",
    "foundation/electrical/elements/phase_splitter.scape",
    "foundation/electrical/elements/potentiometer.scape",
    "foundation/electrical/elements/reference.scape",
    "foundation/electrical/elements/resistor.scape",
    "foundation/electrical/elements/rotational_converter.scape",
    "foundation/electrical/elements/smooth_band_limited_op_amp.scape",
    "foundation/electrical/elements/smooth_controlled_switch.scape",
    "foundation/electrical/elements/three_phase_delta_load.scape",
    "foundation/electrical/elements/three_phase_reference.scape",
    "foundation/electrical/elements/three_phase_star_load.scape",
    "foundation/electrical/elements/translational_converter.scape",
    "foundation/electrical/elements/variable_capacitor.scape",
    "foundation/electrical/elements/variable_inductor.scape",
    "foundation/electrical/elements/variable_resistor.scape",
    "foundation/electrical/pulse_branch.scape",
    "foundation/electrical/sensors/current.scape",
    "foundation/electrical/sensors/three_phase.scape",
    "foundation/electrical/sensors/voltage.scape",
    "foundation/electrical/sources/ac_current.scape",
    "foundation/electrical/sources/ac_voltage.scape",
    "foundation/electrical/sources/controlled_current.scape",
    "foundation/electrical/sources/controlled_voltage.scape",
    "foundation/electrical/sources/current_controlled_current.scape",
    "foundation/electrical/sources/current_controlled_voltage.scape",
    "foundation/electrical/sources/dc_current.scape",
    "foundation/electrical/sources/dc_voltage.scape",
    "foundation/electrical/sources/pulse_current.scape",
    "foundation/electrical/sources/pulse_voltage.scape",
    "foundation/electrical/sources/three_phase_voltage.scape",
    "foundation/electrical/sources/voltage_controlled_current.scape",
    "foundation/electrical/sources/voltage_controlled_voltage.scape",
    "foundation/electrical/three_phase.scape",
    "foundation/electrical/two_port.scape",
    "foundation/magnetic/branch.scape",
    "foundation/magnetic/elements/electromagnetic_converter.scape",
    "foundation/magnetic/elements/fundamental_reluctance.scape",
    "foundation/magnetic/elements/reference.scape",
    "foundation/magnetic/elements/reluctance.scape",
    "foundation/magnetic/elements/reluctance_force_actuator.scape",
    "foundation/magnetic/elements/saturating_reluctance.scape",
    "foundation/magnetic/elements/smooth_reluctance_force_actuator.scape",
    "foundation/magnetic/elements/variable_reluctance.scape",
    "foundation/magnetic/gap_actuator.scape",
    "foundation/magnetic/magnetic.scape",
    "foundation/magnetic/sensors/flux.scape",
    "foundation/magnetic/sensors/mmf.scape",
    "foundation/magnetic/sources/controlled_flux.scape",
    "foundation/magnetic/sources/controlled_mmf.scape",
    "foundation/magnetic/sources/flux.scape",
    "foundation/magnetic/sources/mmf.scape",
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
        "foundation.magnetic.magnetic",
        "connect a `foundation.magnetic.elements.reference`, or write `connect(node, *)`",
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
