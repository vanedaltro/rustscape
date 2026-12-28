//! Parameters outside of their range give messages.

use crate::bench::refuses;

/// A part with nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "pumps.centrifugal_pump",
        "A B R C",
        &[
            ("w_nominal = {0, 'rpm'}", "w_nominal must be"),
            ("rho_nominal = {0, 'kg/m^3'}", "rho_nominal must be"),
            ("NPSH = {0, 'm'}", "NPSH must be"),
            ("gravity = {0, 'm/s^2'}", "gravity must be"),
            ("powers = {[10, 12, 14], 'W'}", "more power than the shaft has"),
            ("C_casing = {0, 'J/K'}", "C_casing must be"),
            ("K_casing = {0, 'W/K'}", "K_casing must be"),
        ],
    ),
    (
        "pumps.circulator",
        "A B",
        &[
            ("efficiency = 0", "efficiency must be"),
            ("P_standby = {-1, 'W'}", "P_standby must be"),
            ("t_run_up = {0, 's'}", "t_run_up must be"),
            ("speed_start = 1.1", "speed_start must be"),
        ],
    ),
    (
        "pumps.jet_pump",
        "P S D",
        &[
            ("nozzle_diameter = {10, 'mm'}", "below throat_diameter"),
            ("t_settle = {0, 's'}", "t_settle must be"),
            ("K_suction = -0.1", "loss coefficients must be"),
        ],
    ),
    (
        "valves.control_valve",
        "A B",
        &[
            ("Kvs = 0", "Kvs must be"),
            ("range = 1", "range must be"),
            ("t_stroke = {-1, 's'}", "t_stroke must be"),
            ("start = 1.1", "start must be"),
            ("openings = [0, 0.5, 0.5, 0.75, 1]", "openings must rise"),
            ("shares = [0, 0.4, 0.3, 0.6, 1]", "shares must rise"),
            ("leak = 0", "leak must be"),
            ("F_L = 1.1", "F_L must be"),
            ("p_critical = {0, 'bar'}", "p_critical must be"),
            ("dp_laminar = {0, 'Pa'}", "dp_laminar must be"),
        ],
    ),
    (
        "valves.shut_off_valve",
        "A B",
        &[("diameter = {0, 'mm'}", "diameter must be"), ("K_open = 0", "K_open must be")],
    ),
    (
        "valves.balancing_valve",
        "A B",
        &[
            ("turns = 5", "turns must lie"),
            ("turns_points = [0, 1, 1, 3, 4]", "turns_points must rise"),
            ("Kv_points = [0, 0.7, 0.6, 3.7, 5.2]", "Kv_points must rise"),
        ],
    ),
    (
        "valves.flow_limiter",
        "A B",
        &[
            ("V_set = {0, 'l/s'}", "V_set must be"),
            ("Kvs = 0", "Kvs must be"),
            ("droop = 0", "droop must be"),
        ],
    ),
    (
        "valves.thermostatic_valve",
        "A B S",
        &[
            ("Kv_band = 1", "Kv_band must be"),
            ("band = {0, 'K'}", "band must be"),
            ("t_sensor = {0, 's'}", "t_sensor must be"),
        ],
    ),
    (
        "valves.safety_valve",
        "A B",
        &[
            ("p_set = {0, 'bar'}", "p_set must be"),
            ("blowdown = 1", "blowdown must be"),
            ("t_open = {0, 's'}", "t_open must be"),
            ("seat_diameter = {0, 'm'}", "seat_diameter must be"),
            ("K_dr = 1.1", "K_dr must be"),
        ],
    ),
    (
        "fittings.fitting",
        "A B",
        &[("K = 0", "K must be"), ("diameter = {0, 'm'}", "diameter must be")],
    ),
    (
        "fittings.bend",
        "A B",
        &[
            ("diameter = {0, 'm'}", "must be"),
            ("radius = {5, 'mm'}", "at least half the diameter"),
            ("roughness = {20, 'mm'}", "roughness must be"),
        ],
    ),
    (
        "fittings.sudden_change",
        "A B",
        &[
            ("diameter_B = {25, 'mm'}", "must differ"),
            ("diameter_A = {-1, 'mm'}", "greater than 0 m"),
        ],
    ),
    ("fittings.elevation", "A B", &[("gravity = {-1, 'm/s^2'}", "gravity must be")]),
    (
        "fittings.tee",
        "A B C",
        &[
            ("branch_diameter = {30, 'mm'}", "at most diameter"),
            ("rounding = 0.2", "rounding must be"),
            ("t_settle = {0, 's'}", "t_settle must be"),
        ],
    ),
    (
        "pipes.insulated_pipe",
        "A B H",
        &[
            ("wall = {0, 'mm'}", "wall must be"),
            ("insulation = {-1, 'mm'}", "insulation must be"),
            ("k_insulation = {0, 'W/(m*K)'}", "k_wall and k_insulation"),
            ("rho_wall = {0, 'kg/m^3'}", "rho_wall and c_wall"),
            ("h_outside = {0, 'W/(m^2*K)'}", "h_outside must be"),
        ],
    ),
    (
        "pipes.buried_pipe",
        "A B H",
        &[
            ("depth = {20, 'mm'}", "depth must be"),
            ("k_ground = {0, 'W/(m*K)'}", "k_ground must be"),
        ],
    ),
    (
        "pipes.wave_pipe",
        "A B H",
        &[
            ("length = {0, 'm'}", "length must be"),
            ("diameter = {0, 'm'}", "diameter must be"),
            ("c = {0, 'm/s'}", "c must be"),
            ("roughness = {0.2, 'm'}", "roughness must be"),
        ],
    ),
    (
        "storage.open_tank",
        "A T H",
        &[
            ("area = {0, 'm^2'}", "area must be"),
            ("level_start = {2, 'm'}", "level_start must be"),
            ("level_min = {1.5, 'm'}", "level_min must be"),
            ("K_wall = {-1, 'W/K'}", "K_wall must be"),
            ("K_port = 0", "K must be"),
            ("p_environment = {0, 'Pa'}", "p_environment must be"),
        ],
    ),
    (
        "storage.closed_tank",
        "A H",
        &[("p_gas = {0, 'bar'}", "p_gas must be"), ("exponent = 2", "exponent must be")],
    ),
    (
        "storage.expansion_vessel",
        "A H",
        &[
            ("V_nominal = {0, 'l'}", "V_nominal must be"),
            ("p_gas = {4, 'bar'}", "p_max must be"),
            ("p_gas = {0, 'bar'}", "p_gas must be"),
            ("dead = 0", "dead must be"),
        ],
    ),
    (
        "storage.buffer_tank",
        "A B H",
        &[
            ("volume = {0, 'l'}", "volume and height"),
            ("layers = 1", "layers must be"),
            ("K_wall = {-1, 'W/K'}", "K_wall must be"),
        ],
    ),
    (
        "heating.radiator",
        "A B H",
        &[
            ("Q_n = {0, 'W'}", "Q_n must be"),
            ("dT_n = {0, 'K'}", "dT_n must be"),
            ("exponent = 0.9", "exponent must be"),
            ("volume = {0, 'l'}", "volume must be"),
            ("t_metal = {0, 's'}", "t_metal must be"),
        ],
    ),
    (
        "heating.boiler",
        "A B",
        &[
            ("Q_max = {0, 'W'}", "Q_max must be"),
            ("share_min = 0", "share_min must be"),
            ("T_gap = {0, 'K'}", "T_gap must be"),
            ("efficiencies = [1, 1]", "as many values"),
            ("efficiencies = [1, 1, 1, 1.3]", "efficiencies must be"),
        ],
    ),
    (
        "heating.floor_heating",
        "A B H L",
        &[
            ("area = {0, 'm^2'}", "area and spacing"),
            ("R_pipe = {0, 'm^2*K/W'}", "R_pipe, R_cover"),
            ("capacity = {0, 'J/(m^2*K)'}", "capacity must be"),
        ],
    ),
    (
        "heating.solar_collector",
        "A B",
        &[
            ("area = {0, 'm^2'}", "must be greater than 0"),
            ("eta_0 = 1", "eta_0 must be"),
            ("a_1 = {-1, 'W/(m^2*K)'}", "a_1 and a_2"),
        ],
    ),
    (
        "heating.room",
        "H O",
        &[
            ("C_air = {0, 'J/K'}", "C_air and C_wall"),
            ("G_inside = {0, 'W/K'}", "conductances must be"),
        ],
    ),
    (
        "heating.heating_curve",
        "",
        &[
            ("T_cold = {25, 'degC'}", "T_cold must be"),
            ("T_mean = {90, 'degC'}", "T_mean must lie"),
            ("spread = {-1, 'K'}", "spread must be"),
            ("exponent = 3", "exponent must be"),
        ],
    ),
    (
        "air.fan",
        "A B",
        &[
            ("efficiency = 0", "efficiency must be"),
            ("rho_nominal = {0, 'kg/m^3'}", "rho_nominal must be"),
            ("powers = {[1, 2, 3], 'W'}", "more power than the shaft has"),
            ("C_fan = {0, 'J/K'}", "C_fan and K_fan"),
            ("rises = {[250, 200, 180], 'Pa'}", "must bend downwards"),
        ],
    ),
    ("air.fitting", "A B", &[("K = 0", "K must be"), ("diameter = {0, 'm'}", "diameter must be")]),
    ("air.damper", "A B", &[("K_open = 0", "K_open must be"), ("leak = 0", "leak must be")]),
    (
        "air.duct",
        "A B H",
        &[
            ("length = {0, 'm'}", "must be greater than 0"),
            ("U = {0, 'W/(m^2*K)'}", "U must be"),
            ("segments = 1.5", "segments must be"),
        ],
    ),
    (
        "air.safety_valve",
        "A B",
        &[
            ("K_dr = 0", "K_dr must be"),
            ("leak = 0", "leak must be"),
            ("p_set = {0, 'bar'}", "p_set must be"),
        ],
    ),
];

#[test]
fn parameters_outside_of_their_range_are_refused() {
    for (part, nodes, wrong) in CASES {
        for (parameter, message) in *wrong {
            refuses("piping", &format!("piping.{part}({parameter})"), nodes, message);
        }
    }
}
