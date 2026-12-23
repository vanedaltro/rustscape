//! Parameters outside their range are refused when a model is compiled.

use crate::bench::try_compile;

/// Component, parameters, and what the message says.
const WRONG: &[(&str, &str, &str)] = &[
    ("mechanical.translational.mass", "mass = {-1, 'kg'}", "mass must be greater than 0 kg"),
    (
        "mechanical.translational.weighted_mass",
        "mass = {0, 'kg'}",
        "mass must be greater than 0 kg",
    ),
    (
        "mechanical.translational.weighted_mass",
        "gravity = {-1, 'm/s^2'}",
        "gravity must be 0 m/s^2 or",
    ),
    (
        "mechanical.translational.spring",
        "spr_rate = {0, 'N/m'}",
        "spr_rate must be greater than 0 N/m",
    ),
    ("mechanical.translational.damper", "D = {-1, 'N*s/m'}", "D must be 0 N*s/m or greater"),
    ("mechanical.translational.friction", "Col_frc = {-1, 'N'}", "Col_frc must be 0 N or greater"),
    (
        "mechanical.translational.friction",
        "brkwy_frc = {1, 'N'}",
        "brkwy_frc must be Col_frc or greater",
    ),
    (
        "mechanical.translational.friction",
        "brkwy_vel = {0, 'm/s'}",
        "brkwy_vel must be greater than 0 m/s",
    ),
    (
        "mechanical.translational.friction",
        "visc_coef = {-1, 'N*s/m'}",
        "visc_coef must be 0 N*s/m or",
    ),
    (
        "mechanical.translational.hard_stop",
        "upper_bnd = {-1, 'm'}",
        "upper_bnd must be greater than lower_bnd",
    ),
    (
        "mechanical.translational.hard_stop",
        "stiff_up = {0, 'N/m'}",
        "stiff_up must be greater than 0 N/m",
    ),
    (
        "mechanical.translational.hard_stop",
        "stiff_low = {0, 'N/m'}",
        "stiff_low must be greater than 0 N/m",
    ),
    (
        "mechanical.translational.hard_stop",
        "D_up = {-1, 'N*s/m'}",
        "D_up must be 0 N*s/m or greater",
    ),
    (
        "mechanical.translational.hard_stop",
        "D_low = {-1, 'N*s/m'}",
        "D_low must be 0 N*s/m or greater",
    ),
    (
        "mechanical.translational.hard_stop",
        "transition = {0, 'm'}",
        "transition must be greater than 0 m",
    ),
    ("mechanical.translational.hard_stop", "rest_up = 1.1", "rest_up must be between 0 and 1"),
    ("mechanical.translational.hard_stop", "rest_low = -0.1", "rest_low must be between 0 and 1"),
    (
        "mechanical.translational.hard_stop",
        "contact_vel = {0, 'm/s'}",
        "contact_vel must be greater than 0",
    ),
    ("mechanical.translational.hard_stop", "rel_frc = {-1, 'N'}", "rel_frc must be 0 N or greater"),
    (
        "mechanical.rotational.inertia",
        "inertia = {-1, 'kg*m^2'}",
        "inertia must be greater than 0 kg*m^2",
    ),
    (
        "mechanical.rotational.spring",
        "spr_rate = {-1, 'N*m/rad'}",
        "spr_rate must be greater than 0",
    ),
    ("mechanical.rotational.damper", "D = {-1, 'N*m*s/rad'}", "D must be 0 N*m*s/rad or greater"),
    (
        "mechanical.rotational.friction",
        "brkwy_trq = {1, 'N*m'}",
        "brkwy_trq must be Col_trq or greater",
    ),
    ("mechanical.rotational.hard_stop", "rest_up = 2", "rest_up must be between 0 and 1"),
    ("mechanical.mechanisms.gear_box", "ratio = 0", "ratio must not be 0"),
    ("mechanical.mechanisms.lever", "AC = {-1, 'm'}", "AC must be greater than 0 m"),
    ("mechanical.mechanisms.lever", "BC = {0, 'm'}", "BC must be greater than 0 m"),
    ("mechanical.mechanisms.wheel_axle", "radius = {0, 'm'}", "radius must be greater than 0 m"),
    ("mechanical.mechanisms.rack_pinion", "radius = {-1, 'm'}", "radius must be greater than 0 m"),
    ("translational.mass", "mass = {-1, 'kg'}", "mass must be greater than 0 kg"),
    ("translational.properties", "gravity = {-1, 'm/s^2'}", "gravity must be 0 m/s^2 or greater"),
    ("translational.spring", "spr_rate = {-1, 'N/m'}", "spr_rate must be greater than 0 N/m"),
    ("translational.damper", "D = {-1, 'N*s/m'}", "D must be 0 N*s/m or greater"),
    ("translational.friction", "brkwy_frc = {1, 'N'}", "brkwy_frc must be Col_frc or greater"),
    ("translational.hard_stop", "stiffness = {0, 'N/m'}", "stiffness must be greater than 0 N/m"),
    ("translational.hard_stop", "D = {-1, 'N*s/m'}", "D must be 0 N*s/m or greater"),
    ("translational.hard_stop", "transition = {0, 'm'}", "transition must be greater than 0 m"),
    ("translational.hard_stop", "rest = 3", "rest must be between 0 and 1"),
    (
        "translational.hard_stop",
        "contact_vel = {0, 'm/s'}",
        "contact_vel must be greater than 0 m/s",
    ),
    ("translational.hard_stop", "rel_frc = {-1, 'N'}", "rel_frc must be 0 N or greater"),
    ("rotational.inertia", "inertia = {0, 'kg*m^2'}", "inertia must be greater than 0 kg*m^2"),
    ("rotational.spring", "spr_rate = {-1, 'N*m/rad'}", "spr_rate must be greater than 0 N*m/rad"),
    ("rotational.damper", "D = {-1, 'N*m*s/rad'}", "D must be 0 N*m*s/rad or greater"),
    ("rotational.friction", "Col_trq = {-1, 'N*m'}", "Col_trq must be 0 N*m or greater"),
    ("rotational.hard_stop", "rest_low = 2", "rest_low must be between 0 and 1"),
    ("rotational.mechanisms.wheel_axle", "radius = {0, 'm'}", "radius must be greater than 0 m"),
    ("thermal.elements.mass", "mass = {-1, 'kg'}", "mass must be greater than 0 kg"),
    (
        "thermal.elements.mass",
        "sp_heat = {0, 'J/(kg*K)'}",
        "sp_heat must be greater than 0 J/(kg*K)",
    ),
    ("thermal.elements.conduction", "area = {0, 'm^2'}", "area must be greater than 0 m^2"),
    ("thermal.elements.conduction", "thickness = {0, 'm'}", "thickness must be greater than 0 m"),
    (
        "thermal.elements.conduction",
        "th_cond = {-1, 'W/(m*K)'}",
        "th_cond must be 0 W/(m*K) or greater",
    ),
    ("thermal.elements.convection", "area = {0, 'm^2'}", "area must be greater than 0 m^2"),
    ("thermal.elements.convection", "heat_tr_coeff = {-1, 'W/(m^2*K)'}", "heat_tr_coeff must be 0"),
    ("thermal.elements.radiation", "area = {0, 'm^2'}", "area must be greater than 0 m^2"),
    ("thermal.elements.radiation", "rad_tr_coeff = {-1, 'W/(m^2*K^4)'}", "rad_tr_coeff must be 0"),
    (
        "thermal.elements.resistance",
        "resistance = {0, 'K/W'}",
        "resistance must be greater than 0 K/W",
    ),
    ("thermal.elements.contact", "area = {0, 'm^2'}", "area must be greater than 0 m^2"),
    (
        "thermal.elements.contact",
        "conductance = {[1, -1, 1, 1], 'W/(m^2*K)'}",
        "conductance must be 0 W/(m^2*K) or greater",
    ),
];

/// What must be connected to the frame, so that nothing else is wrong.
fn grounded(component: &str) -> &'static [&'static str] {
    let (place, name) = component.rsplit_once('.').unwrap();
    match (place, name) {
        (_, "weighted_mass" | "mass" | "inertia" | "properties") => &[],
        ("mechanical.translational" | "mechanical.rotational", _) => &["C"],
        (_, "gear_box") => &["O"],
        (_, "lever") => &["A", "B"],
        (_, "wheel_axle") => &["P"],
        (_, "rack_pinion") => &["C", "G"],
        _ => &["B"],
    }
}

#[test]
fn a_value_outside_its_range_stops_the_compiler() {
    for (component, values, message) in WRONG {
        let sections = format!("components\n part = foundation.{component}({values});\nend");
        let ground = grounded(component);
        let ground: Vec<String> =
            ground.iter().map(|port| format!("connect(part.{port}, *);\n")).collect();
        let sections = format!("{sections}\nconnections\n{}end", ground.concat());
        let errors = try_compile(&[], &sections).err().unwrap_or_default();
        assert!(errors.contains(message), "{component}({values}): {errors:?}");
        // The message says which part it is, and where the rule stands.
        let file = format!("foundation/{}.scape:", component.replace('.', "/"));
        assert!(errors.contains("`part`") && errors.contains(&file), "{errors}");
    }
}

#[test]
fn a_unit_of_another_quantity_is_refused() {
    let wrong = [
        ("mechanical.sources.constant_force(f0 = {1, 'N*m'})", "N*m"),
        ("mechanical.sources.constant_torque(t0 = {1, 'N'})", "N"),
        ("translational.sources.constant_velocity(v0 = {1, 'm'})", "m"),
        ("rotational.sources.constant_angular_velocity(w0 = {1, 'm/s'})", "m/s"),
        ("thermal.sources.constant_heat_flow(Q0 = {1, 'J'})", "J"),
        ("thermal.sources.constant_temperature(T0 = {1, 'W'})", "W"),
    ];
    for (part, unit) in wrong {
        let sections = format!("components\n part = foundation.{part};\nend");
        let errors = try_compile(&[], &sections).err().unwrap_or_default();
        assert!(errors.contains(unit) && !errors.contains("no reference"), "{part}: {errors}");
    }
}

#[test]
fn different_domains_cannot_be_connected() {
    let domains = [
        ("mechanical.translational.mass", "M"),
        ("mechanical.rotational.inertia", "I"),
        ("translational.mass", "R"),
        ("rotational.inertia", "F"),
        ("thermal.elements.mass", "M"),
    ];
    for (k, (one, port)) in domains.iter().enumerate() {
        for (other, end) in &domains[k + 1..] {
            let sections = format!(
                "components\n a = foundation.{one};\n b = foundation.{other};\nend\n\
                 connections\n connect(a.{port}, b.{end});\nend"
            );
            let errors = try_compile(&[], &sections).err().unwrap_or_default();
            assert!(errors.contains("domain"), "{one} and {other}: {errors}");
        }
    }
}
