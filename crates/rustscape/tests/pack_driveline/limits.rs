//! Parameters outside their range.

use crate::bench::{fails_to_start, refuses};

/// A part with the nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "gears.worm_gear",
        "S O",
        &[
            ("starts = 1.5", "starts must be"),
            ("wheel_teeth = 1", "wheel_teeth must be"),
            ("lead_angle = {0, 'deg'}", "lead_angle must be"),
            ("pressure_angle = {50, 'deg'}", "pressure_angle must be"),
            ("friction = -0.1", "friction must be"),
            ("static_friction = 0.05", "static_friction must be"),
            ("bearing_drag = {-1, 'N*m*s/rad'}", "bearing_drag must be"),
            ("lead_angle = {50, 'deg'}, static_friction = 2", "nothing can turn the thread"),
        ],
    ),
    (
        "gears.lead_screw",
        "S P",
        &[
            ("lead = {0, 'mm/rev'}", "lead must be"),
            ("diameter = {0, 'mm'}", "diameter must be"),
            ("flank_angle = {70, 'deg'}", "flank_angle must be"),
            ("static_friction = 0.05", "static_friction must be"),
        ],
    ),
    ("gears.ball_screw", "S P", &[("friction = -1", "friction must be")]),
    (
        "gears.harmonic_drive",
        "S O",
        &[
            ("ratio = 2", "ratio must be"),
            ("stiffness = {0, 'N*m/rad'}", "stiffness must be"),
            ("stiffening = {-1, 'N*m/rad^3'}", "stiffening must be"),
            ("error = {10, 'mrad'}", "error must be"),
            ("efficiency = 0", "efficiency must be"),
            ("no_load = {-1, 'N*m'}", "no_load must be"),
        ],
    ),
    (
        "clutches.cone_clutch",
        "C",
        &[
            ("inner = {120, 'mm'}", "outer must be greater"),
            ("half_angle = {0, 'deg'}", "half_angle must be"),
            ("static_friction = 0.1", "static_friction must be"),
        ],
    ),
    (
        "clutches.centrifugal_clutch",
        "C",
        &[
            ("shoes = 0", "shoes must be"),
            ("mass = {0, 'kg'}", "mass must be"),
            ("centre = {50, 'mm'}", "centre must be"),
            ("engage = {-1, 'rpm'}", "engage must be"),
        ],
    ),
    (
        "clutches.dog_clutch",
        "C",
        &[
            ("dogs = 2.5", "dogs must be"),
            ("play = {40, 'deg'}", "play must be"),
            ("slip_limit = {0, 'rad/s'}", "slip_limit must be"),
            ("release = {0, 'N*m'}", "release must be"),
            ("soft = {0, 'rad'}", "soft must be"),
        ],
    ),
    (
        "couplings.universal_joint",
        "S O",
        &[("bend = {80, 'deg'}", "bend must be"), ("efficiency = 1.1", "efficiency must be")],
    ),
    (
        "couplings.flexible_coupling",
        "R C",
        &[
            ("stiffness = {0, 'N*m/rad'}", "stiffness must be"),
            ("torque_limit = {0, 'N*m'}", "torque_limit must be"),
        ],
    ),
    (
        "couplings.backlash",
        "R C",
        &[
            ("play = {-1, 'deg'}", "play must be"),
            ("damping = {-1, 'N*m*s/rad'}", "damping must be"),
        ],
    ),
    (
        "couplings.torque_converter",
        "S O",
        &[
            ("speed_ratios = [0, 1]", "as its coordinates do"),
            (
                "speed_ratios = [0, 0.9], capacity = {[1, 0], 'N*m*s^2/rad^2'}, torque_ratio = [2, 1]",
                "speed_ratios must begin",
            ),
            (
                "speed_ratios = [0, 1], capacity = {[1, 1], 'N*m*s^2/rad^2'}, torque_ratio = [2, 1]",
                "capacity must end with 0",
            ),
            (
                "speed_ratios = [0, 0.8, 1], capacity = {[1, 1, 0], 'N*m*s^2/rad^2'}, torque_ratio = [2, 1.5, 1]",
                "contradict each other",
            ),
            (
                "speed_ratios = [0, 1], capacity = {[1, 0], 'N*m*s^2/rad^2'}, torque_ratio = [2, 0.9]",
                "torque_ratio must end with 1",
            ),
            // At both points the power is at most that of the pump, but 9/8 of it at 0.75.
            (
                "speed_ratios = [0, 0.5, 1], capacity = {[1, 1, 0], 'N*m*s^2/rad^2'}, torque_ratio = [2, 2, 1]",
                "at the points or between them",
            ),
        ],
    ),
    (
        "belts.chain",
        "A B",
        &[
            ("teeth_A = 5", "teeth_A and teeth_B must be"),
            ("pitch = {0, 'mm'}", "pitch must be"),
            ("slack = {-1, 'mm'}", "slack must be"),
            ("efficiency = 0", "efficiency must be"),
        ],
    ),
    (
        "shafts.flywheel",
        "",
        &[
            ("inner = {0.3, 'm'}", "outer must be greater"),
            ("width = {0, 'm'}", "width must be"),
            ("poisson = 0.6", "poisson must be"),
        ],
    ),
    (
        "bearings.rolling_bearing",
        "C",
        &[
            ("diameter = {0, 'mm'}", "diameter must be"),
            ("C_0 = {0, 'N'}", "C_0 must be"),
            ("nu_100 = {200, 'mm^2/s'}", "nu_40 above it"),
            ("temperature = {600, 'K'}", "the temperature of the oil"),
            ("start_share = 0.5", "start_share must be"),
        ],
    ),
    (
        "loads.fan",
        "A",
        &[
            ("speed = {0, 'rpm'}", "speed must be"),
            ("rated_power = {0, 'W'}", "rated_power must be"),
        ],
    ),
    (
        "loads.pump",
        "A",
        &[
            ("shutoff_head = {15, 'm'}", "shutoff_head must be"),
            ("static_head = {22, 'm'}", "static_head must be"),
            ("efficiency = 1", "efficiency must be"),
            // At 0.7 of the flow, 0.95 * 0.7 * (1.5 - 0.5 * 0.49) = 0.835 of the power would
            // arrive from 0.1 + 0.9 * 0.7 = 0.73 of it.
            (
                "efficiency = 0.95, idle_share = 0.1, shutoff_head = {30, 'm'}",
                "efficiency, idle_share and shutoff_head contradict each other",
            ),
        ],
    ),
    (
        "loads.propeller",
        "A P",
        &[
            ("diameter = {0, 'mm'}", "diameter must be"),
            ("advance = [0, 1]", "as its coordinates do"),
            ("C_P = 0.01*ones(1, 8)", "C_T and C_P contradict each other"),
            // Equal at the points 0.5 and 1, but at 0.75 the thrust would give 3/2 of the power.
            (
                "advance = [0, 0.5, 1], C_T = [0.1, 0.1, 0], C_P = [0.05, 0.05, 0]",
                "at the points or between them",
            ),
        ],
    ),
    (
        "loads.winch",
        "A",
        &[
            ("drum_radius = {0, 'mm'}", "drum_radius must be"),
            ("turns = 0.5", "turns must be"),
            ("rope_stiffness = {0, 'N'}", "rope_stiffness must be"),
        ],
    ),
    (
        "loads.conveyor",
        "A",
        &[
            ("len = {0, 'm'}", "len must be"),
            ("incline = {95, 'deg'}", "incline must be"),
            ("extra = 0.5", "extra must be"),
        ],
    ),
];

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

#[test]
fn machine_parts_refuse_what_makes_no_sense() {
    for (part, nodes, cases) in CASES {
        for (value, message) in *cases {
            refuses("driveline", &format!("driveline.{part}({value})"), nodes, message);
        }
    }
}

/// A value that is not finite passes many comparisons. The message names it.
#[test]
fn infinite_parameters_are_named() {
    for (value, name) in [
        ("wheel_teeth = inf", "`gear.wheel_teeth` is not finite"),
        ("bearing_drag = {inf, 'N*m*s/rad'}", "`gear.bearing_drag` is not finite"),
    ] {
        let sections = format!(
            "components
               drive = constant_torque(t0 = {{3, 'N*m'}});
               rotor = inertia(inertia = {{0.01, 'kg*m^2'}});
               gear = driveline.gears.worm_gear({value});
               pull = constant_torque(t0 = {{-10, 'N*m'}});
             end
             connections
               connect(drive.R, rotor.I); connect(rotor.J, gear.S); connect(gear.O, pull.R);
               connect(drive.C, pull.C, *);
             end"
        );
        let message = fails_to_start("driveline", &sections);
        assert!(message.contains("no consistent values") && message.contains(name), "{message}");
    }
}
