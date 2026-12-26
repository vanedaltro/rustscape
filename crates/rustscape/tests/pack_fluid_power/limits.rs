//! Parameters outside of their range give messages.

use crate::PACK;
use crate::bench::refuses;

/// A part with nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const LOSSES: &[(&str, &str)] = &[
    // Both the machine and the function for its losses refuse this; either may come first.
    ("displacement = {0, 'cm^3/rev'}", "must be greater than 0"),
    ("w_nominal = {0, 'rpm'}", "displacement, dp, w, nu and rho must be"),
    ("efficiency_total = 0.97", "efficiency_total and efficiency_volumetric contradict"),
    ("viscous_share = 1.5", "viscous_share must be"),
    ("no_load_torque = {-1, 'N*m'}", "no_load_torque must be"),
    ("p_max = {0, 'bar'}", "p_max must be"),
    ("w_transition = {0, 'rpm'}", "w_transition must be"),
];

const OPENING: &[(&str, &str)] = &[
    ("area = {0, 'mm^2'}", "area must be above"),
    ("area = {2000, 'mm^2'}", "area must be above"),
    ("Cd = 0", "Cd must be"),
    ("Re_critical = 0", "Re_critical must be"),
];

const SONIC: &[(&str, &str)] = &[
    ("C = {0, 'l/(s*bar)'}", "C must be greater"),
    ("b = 1", "b must be"),
    ("T_0 = {0, 'K'}", "rho_0 and T_0"),
    ("linear = 0", "linear must be"),
];

const TANK: &[(&str, &str)] = &[
    ("area = {0, 'm^2'}", "area must be"),
    ("gravity = {-1, 'm/s^2'}", "gravity must be"),
    ("level_min = {0, 'm'}", "level_min must be"),
    ("level_start = {0.5, 'm'}", "level_start must be"),
];

const LIQUID: &[Case] = &[
    ("valves.throttle", "A B", OPENING),
    ("valves.check_valve", "A B", &[("dp_crack = {5, 'bar'}", "dp_crack must be")]),
    (
        "valves.valve_2_2",
        "A B",
        &[("overlap = 1", "overlap must be"), ("leak = 1", "leak must be")],
    ),
    (
        "valves.valve_3_2",
        "P A T",
        &[("overlap = -1", "overlap must be"), ("leak = -1", "leak must be")],
    ),
    (
        "valves.valve_4_2",
        "P A B T",
        &[("overlap = 1", "overlap must be"), ("leak = 1", "leak must be")],
    ),
    (
        "valves.valve_4_3",
        "P A B T",
        &[
            ("overlap = 1", "overlap must be between"),
            (
                "overlap = -0.1, middle = fluid_power.valves.centre.tandem",
                "overlap must be greater",
            ),
            ("area = {0, 'mm^2'}", "area must be above"),
        ],
    ),
    (
        "valves.relief_valve",
        "A B",
        &[("p_range = {0, 'bar'}", "p_range must be"), ("tau = {0, 's'}", "tau must be")],
    ),
    (
        "valves.reducing_valve",
        "P A T",
        &[("p_range = {0, 'bar'}", "p_range must be"), ("tau = {0, 's'}", "tau must be")],
    ),
    (
        "valves.sequence_valve",
        "A B Y",
        &[("p_range = {0, 'bar'}", "p_range must be"), ("tau = {0, 's'}", "tau must be")],
    ),
    (
        "valves.counterbalance_valve",
        "A B X",
        &[("pilot_ratio = -1", "pilot_ratio must be"), ("tau = {0, 's'}", "tau must be")],
    ),
    (
        "valves.pilot_check_valve",
        "A B X",
        &[("pilot_ratio = 0", "pilot_ratio must be"), ("tau = {0, 's'}", "tau must be")],
    ),
    ("valves.flow_control_valve", "A B", &[("tau = {0, 's'}", "tau must be")]),
    ("valves.throttle_check_valve", "A B", &[("area = {0, 'mm^2'}", "area must be above")]),
    ("machines.variable_pump", "A B R C", LOSSES),
    ("machines.variable_motor", "A B R C", LOSSES),
    ("machines.compensated_pump", "A B R C", LOSSES),
    (
        "machines.compensated_pump",
        "A B R C",
        &[
            ("p_range = {300, 'bar'}", "p_range must be"),
            ("tau = {0, 's'}", "tau must be"),
            ("y_start = 2", "y_start must be"),
        ],
    ),
    (
        "storage.accumulator",
        "A",
        &[
            ("V_gas = {0, 'l'}", "V_gas must be"),
            ("p_gas = {0, 'bar'}", "p_gas must be"),
            ("kappa = 1", "kappa must be"),
            ("tau = {0, 's'}", "tau must be"),
            ("T_environment = {0, 'K'}", "T_environment must be"),
            ("V_start = {5, 'l'}", "V_start must be"),
            ("dead_volume = {0, 'l'}", "dead_volume and softness"),
            ("p_max = {80, 'bar'}", "p_max must be"),
            // The bladder with 90 bar gives way by 4.5 ml and 0.5 ml of blending.
            ("dead_volume = {4.9, 'ml'}", "dead_volume must be greater than softness"),
        ],
    ),
    ("storage.tank", "", TANK),
    (
        "storage.filter",
        "A B",
        &[
            ("q_nominal = {0, 'lpm'}", "q_nominal and dp_nominal"),
            ("nu_nominal = {0, 'm^2/s'}", "nu_nominal must be"),
            ("laminar_share = 0", "laminar_share must be"),
            ("dp_alarm = {4, 'bar'}", "dp_alarm must be"),
            ("area_bypass = {1200, 'mm^2'}", "area_bypass must be"),
        ],
    ),
    (
        "cylinders.cylinder",
        "A B R C",
        &[
            ("rod = {60, 'mm'}", "rod must be"),
            ("F_static = {50, 'N'}", "F_static not less"),
            ("leak = {-1, 'ml/(s*bar)'}", "leak must be"),
            ("area_port = {1200, 'mm^2'}", "area_port must be"),
            ("cushion_length = {0.2, 'm'}", "cushion_length must be"),
            ("cushion_share = 0", "cushion_share must be"),
            ("p_max = {0, 'bar'}", "p_max must be"),
            ("stroke = {0.3, 'm'}, x_start = {0.4, 'm'}", "x_start must be"),
        ],
    ),
    (
        "control.spool",
        "",
        &[
            ("f_n = {0, 'Hz'}", "f_n must be"),
            ("damping = 0", "damping must be"),
            ("t_stroke = {0, 's'}", "t_stroke must be"),
        ],
    ),
    (
        "control.solenoid_coil",
        "p n R C",
        &[
            ("R_coil = {0, 'Ohm'}", "R_coil and L_closed"),
            ("g_rest = {0, 'm'}", "g_rest and gap_start"),
        ],
    ),
    (
        "control.solenoid",
        "p n",
        &[
            ("stroke = {0, 'm'}", "stroke must be"),
            ("preload = {-1, 'N'}", "preload must be"),
            ("stiffness = {-1, 'N/m'}", "stiffness must be"),
        ],
    ),
    (
        "control.double_solenoid",
        "pa na pb nb",
        &[
            ("stroke = {0, 'm'}", "stroke must be"),
            ("stiffness = {-1, 'N/m'}", "stiffness must be"),
        ],
    ),
];

const THERMAL: &[Case] = &[
    ("thermal.throttle", "A B", OPENING),
    (
        "thermal.valve_4_3",
        "P A B T",
        &[("overlap = 1", "overlap must be"), ("leak = 1", "leak must be")],
    ),
    ("thermal.variable_pump", "A B R C", LOSSES),
    ("thermal.variable_motor", "A B R C", LOSSES),
    ("thermal.tank", "H", TANK),
    ("thermal.tank", "H", &[("K = {-1, 'W/K'}", "K must be")]),
    (
        "thermal.oil",
        "A",
        &[
            ("nu_100 = {50, 'mm^2/s'}", "nu_40 and nu_100 contradict"),
            ("beta = {0, 'Pa'}", "rho_40 and beta"),
            ("cp = {0, 'J/(kg*K)'}", "cp and k"),
        ],
    ),
];

const GAS: &[Case] = &[
    ("pneumatics.throttle", "A B", SONIC),
    ("pneumatics.check_valve", "A B", &[("dp_crack = {1, 'bar'}", "dp_crack must be")]),
    (
        "pneumatics.valve_3_2",
        "P A R",
        &[("overlap = 1", "overlap must be"), ("b = 1", "b must be")],
    ),
    (
        "pneumatics.valve_5_2",
        "P A B RA RB",
        &[("overlap = 1", "overlap must be"), ("b = 1", "b must be")],
    ),
    ("pneumatics.speed_controller", "A B", &[("C = {0, 'l/(s*bar)'}", "C must be")]),
    ("pneumatics.quick_exhaust", "P A R", &[("p_switch = {0, 'bar'}", "p_switch must be")]),
    (
        "pneumatics.regulator",
        "P A R",
        &[("p_range = {7, 'bar'}", "p_set must be"), ("p_gap = {-1, 'bar'}", "p_gap must be")],
    ),
    (
        "pneumatics.cylinder",
        "A B R C H",
        &[
            ("rod = {60, 'mm'}", "rod must be"),
            ("F_static = {5, 'N'}", "F_static not less"),
            ("cushion_length = {0.2, 'm'}", "cushion_length must be"),
            ("cushion_share = 2", "cushion_share must be"),
            ("p_max = {0, 'bar'}", "p_max must be"),
        ],
    ),
    (
        "pneumatics.ejector",
        "P V R",
        &[
            ("q_most = {0, 'l/min'}", "q_most must be"),
            ("p_deepest = {1.2, 'bar'}", "p_deepest must be"),
            ("p_start = {5, 'bar'}", "p_start must be"),
            ("C_back = {0, 'l/(s*bar)'}", "C_back must be"),
        ],
    ),
    ("systems.clamping_cycle", "", &[("way = {0.2, 'm'}", "way must be")]),
];

#[test]
fn parts_refuse_impossible_parameters() {
    for (part, nodes, pairs) in LIQUID.iter().chain(THERMAL).chain(GAS) {
        for (parameter, message) in *pairs {
            refuses(PACK, &format!("fluid_power.{part}({parameter})"), nodes, message);
        }
    }
}

/// Every public part appears in the table above or is a system of others.
#[test]
fn no_part_is_forgotten() {
    let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packs/fluid_power/models/fluid_power");
    let mut found = 0;
    for folder in std::fs::read_dir(&models).unwrap().map(Result::unwrap) {
        for file in std::fs::read_dir(folder.path()).unwrap().map(Result::unwrap) {
            let text = std::fs::read_to_string(file.path()).unwrap();
            if !text.starts_with("component ") || text.starts_with("component (Hidden") {
                continue;
            }
            let group = folder.file_name().into_string().unwrap();
            let stem = file.path().file_stem().unwrap().to_str().unwrap().to_owned();
            let name = format!("{group}.{stem}");
            // The systems are made of the others, and the oil has no parameters of its own.
            let made = ["systems.lifting_circuit", "systems.power_unit", "liquids.oil"];
            let known = LIQUID.iter().chain(THERMAL).chain(GAS).any(|(part, ..)| *part == name);
            assert!(known || made.contains(&name.as_str()), "{name}");
            found += 1;
        }
    }
    assert!(found > 35, "{found}");
}
