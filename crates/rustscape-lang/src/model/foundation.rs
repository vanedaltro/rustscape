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
    "foundation/enum/friction_model.scape",
    "foundation/mechanical/contact_force.scape",
    "foundation/mechanical/mechanisms/gear_box.scape",
    "foundation/mechanical/mechanisms/lever.scape",
    "foundation/mechanical/mechanisms/rack_pinion.scape",
    "foundation/mechanical/mechanisms/wheel_axle.scape",
    "foundation/mechanical/rotational/branch.scape",
    "foundation/mechanical/rotational/damper.scape",
    "foundation/mechanical/rotational/free_end.scape",
    "foundation/mechanical/rotational/friction.scape",
    "foundation/mechanical/rotational/hard_stop.scape",
    "foundation/mechanical/rotational/inertia.scape",
    "foundation/mechanical/rotational/reference.scape",
    "foundation/mechanical/rotational/rotational.scape",
    "foundation/mechanical/rotational/spring.scape",
    "foundation/mechanical/sensors/force.scape",
    "foundation/mechanical/sensors/rotational_motion.scape",
    "foundation/mechanical/sensors/torque.scape",
    "foundation/mechanical/sensors/translational_motion.scape",
    "foundation/mechanical/sliding_friction.scape",
    "foundation/mechanical/smooth_friction.scape",
    "foundation/mechanical/sources/angular_velocity.scape",
    "foundation/mechanical/sources/constant_angular_velocity.scape",
    "foundation/mechanical/sources/constant_force.scape",
    "foundation/mechanical/sources/constant_torque.scape",
    "foundation/mechanical/sources/constant_velocity.scape",
    "foundation/mechanical/sources/force.scape",
    "foundation/mechanical/sources/torque.scape",
    "foundation/mechanical/sources/velocity.scape",
    "foundation/mechanical/translational/branch.scape",
    "foundation/mechanical/translational/damper.scape",
    "foundation/mechanical/translational/free_end.scape",
    "foundation/mechanical/translational/friction.scape",
    "foundation/mechanical/translational/hard_stop.scape",
    "foundation/mechanical/translational/mass.scape",
    "foundation/mechanical/translational/reference.scape",
    "foundation/mechanical/translational/spring.scape",
    "foundation/mechanical/translational/translational.scape",
    "foundation/mechanical/translational/weighted_mass.scape",
    "foundation/rotational/branch.scape",
    "foundation/rotational/damper.scape",
    "foundation/rotational/friction.scape",
    "foundation/rotational/hard_stop.scape",
    "foundation/rotational/inertia.scape",
    "foundation/rotational/initial_angle.scape",
    "foundation/rotational/interface.scape",
    "foundation/rotational/mechanisms/wheel_axle.scape",
    "foundation/rotational/rotational.scape",
    "foundation/rotational/sensors/motion.scape",
    "foundation/rotational/sensors/torque.scape",
    "foundation/rotational/sources/angular_velocity.scape",
    "foundation/rotational/sources/constant_angular_velocity.scape",
    "foundation/rotational/sources/constant_torque.scape",
    "foundation/rotational/sources/torque.scape",
    "foundation/rotational/spacer.scape",
    "foundation/rotational/spring.scape",
    "foundation/rotational/world.scape",
    "foundation/thermal/branch.scape",
    "foundation/thermal/elements/conduction.scape",
    "foundation/thermal/elements/contact.scape",
    "foundation/thermal/elements/convection.scape",
    "foundation/thermal/elements/mass.scape",
    "foundation/thermal/elements/perfect_insulator.scape",
    "foundation/thermal/elements/radiation.scape",
    "foundation/thermal/elements/reference.scape",
    "foundation/thermal/elements/resistance.scape",
    "foundation/thermal/sensors/heat_flow.scape",
    "foundation/thermal/sensors/temperature.scape",
    "foundation/thermal/sources/constant_heat_flow.scape",
    "foundation/thermal/sources/constant_temperature.scape",
    "foundation/thermal/sources/heat_flow.scape",
    "foundation/thermal/sources/temperature.scape",
    "foundation/thermal/thermal.scape",
    "foundation/translational/branch.scape",
    "foundation/translational/damper.scape",
    "foundation/translational/friction.scape",
    "foundation/translational/hard_stop.scape",
    "foundation/translational/initial_length.scape",
    "foundation/translational/interface.scape",
    "foundation/translational/mass.scape",
    "foundation/translational/properties.scape",
    "foundation/translational/sensors/force.scape",
    "foundation/translational/sensors/motion.scape",
    "foundation/translational/sources/constant_force.scape",
    "foundation/translational/sources/constant_velocity.scape",
    "foundation/translational/sources/force.scape",
    "foundation/translational/sources/velocity.scape",
    "foundation/translational/spacer.scape",
    "foundation/translational/spring.scape",
    "foundation/translational/translational.scape",
    "foundation/translational/world.scape",
    "simscape/enum/assert/action.scape",
    "simscape/enum/extrapolation.scape",
    "simscape/enum/hardstop.scape",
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
        "connect a `foundation.mechanical.rotational.reference`, or write `connect(node, *)`",
    ),
    (
        "foundation.mechanical.translational.translational",
        "connect a `foundation.mechanical.translational.reference`, or write `connect(node, *)`",
    ),
];

/// The advice for a domain, if its networks need a reference.
pub(super) fn reference_advice(domain: &str) -> Option<&'static str> {
    ADVICE.iter().find(|(name, _)| *name == domain).map(|(_, advice)| *advice)
}
