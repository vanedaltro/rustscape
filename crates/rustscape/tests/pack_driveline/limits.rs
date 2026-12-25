//! Parameters outside their range.

use crate::bench::refuses;

#[test]
fn bad_parameters_are_refused_with_a_reason() {
    for (part, message) in [
        ("clutches.disk_clutch(capacity = {0, 'N*m'})", "capacity must be"),
        ("clutches.disk_clutch(slip_share = 1.5)", "slip_share must be"),
        ("clutches.disk_clutch(drag = {-1, 'N*m*s/rad'})", "drag must be"),
        ("clutches.freewheel(drag = {-1, 'N*m*s/rad'})", "drag must be"),
        ("brakes.disk_brake(radius = {0, 'm'})", "radius must be"),
        ("brakes.disk_brake(hold_share = 0.9)", "hold_share must be"),
        ("brakes.band_brake(wrap = {0, 'deg'})", "wrap must be"),
        ("brakes.band_brake(static_friction = 0.01)", "static_friction must be"),
        ("gears.simple_gear(ratio = 0)", "ratio must not be 0"),
        ("gears.simple_gear(efficiency = 1.1)", "efficiency must be"),
        ("gears.simple_gear(slow = {0, 'rad/s'})", "slow must be"),
        ("gears.planetary_gear(ring_teeth = 20)", "ring_teeth must be"),
        ("gears.differential(creep = {0, 'rad/s'})", "creep must be"),
        ("belts.belt_drive(distance = {100, 'mm'})", "distance must be"),
        ("belts.belt_drive(half_angle = {0, 'deg'})", "half_angle must be"),
        ("belts.toothed_belt(stiffness = {0, 'N/m'})", "stiffness must be"),
        ("shafts.flexible_shaft(inner = {30, 'mm'})", "outer must be greater"),
        ("shafts.flexible_shaft(segments = 0)", "segments must be"),
        ("engines.engine(top_speed = {0, 'rpm'})", "top_speed must be"),
        ("engines.engine(cut_range = {0, 'rpm'})", "cut_range must be"),
        ("vehicles.tyre(curvature = 1.2)", "curvature must be"),
        ("vehicles.tyre(slow = {0, 'm/s'})", "slow must be"),
        ("vehicles.vehicle_body(mass = {0, 'kg'})", "mass must be"),
        ("controls.clutch_timing(rise = {0, 's'})", "rise and fall must be"),
        ("controls.clutch_timing(open = {0, 's'})", "open must be"),
    ] {
        let nodes = match part.split('.').next() {
            Some("controls") => "",
            Some("belts") => "A B",
            Some("vehicles") if part.contains("body") => "H",
            Some("vehicles") => "A P",
            Some("gears") if part.contains("simple") => "S O",
            Some("gears") if part.contains("planetary") => "S C R",
            Some("gears") => "D A B",
            _ => "C",
        };
        refuses("driveline", &format!("driveline.{part}"), nodes, message);
    }
}
