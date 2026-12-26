//! Parameters outside of their range give messages.

use crate::PACKS;
use crate::bench::refuses;

/// A part with nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "solar.cell",
        "p n",
        &[
            ("I_ph = {0, 'A'}", "I_ph and I_01 must be"),
            ("I_02 = {-1, 'A'}", "I_02 0 A or more"),
            ("n_1 = 0", "n_1, n_2 and E_g"),
            ("R_sh = {0, 'Ohm'}", "R_sh greater than 0"),
            ("dark = 0", "dark must be"),
            ("absorptance = 1.1", "absorptance above 0"),
            ("T_ref = {0, 'K'}", "E_ref and T_ref"),
            ("series = 0", "series and parallel"),
        ],
    ),
    (
        "solar.module",
        "p n",
        &[
            ("cells = 60.5", "cells must be"),
            ("groups = 7", "groups must be"),
            ("groups = 0", "groups must be a whole number of 1"),
            ("groups = 1.5", "groups must be a whole number of 1"),
            ("R_bypass = {0, 'Ohm'}", "I_s_bypass, n_bypass and R_bypass"),
        ],
    ),
    (
        "solar.array",
        "p n",
        &[
            ("strings = 1.5", "strings must be"),
            ("modules = 0.5", "modules must be"),
            ("groups = 0", "groups must be"),
        ],
    ),
    ("solar.nominal_temperature", "", &[("T_nominal = {290, 'K'}", "T_nominal must be")]),
    (
        "sun.position",
        "",
        &[
            ("month = 13", "month must be"),
            ("month = 2, day = 30", "day must be"),
            ("year = 1800", "year must be"),
            ("hour = 25", "hour must be"),
            ("latitude = {91, 'deg'}", "latitude must be"),
            ("solar_constant = {0, 'W/m^2'}", "solar_constant must be"),
        ],
    ),
    (
        "sun.clear_sky",
        "",
        &[("altitude = {20, 'km'}", "altitude must be"), ("turbidity = 0.5", "turbidity must be")],
    ),
    (
        "sun.tilted_plane",
        "",
        &[
            ("tilt = {-10, 'deg'}", "tilt must be"),
            ("reflectance = 2", "reflectance must be"),
            ("b_0 = 1", "b_0 must be"),
        ],
    ),
    (
        "converters.voltage_stage",
        "p n",
        &[("P_n = {0, 'W'}", "P_n must be"), ("k_1 = -0.1", "k_0, k_1 and k_2 must be")],
    ),
    (
        "converters.perturb_observe",
        "",
        &[
            ("v_step = {0, 'V'}", "v_step must be"),
            ("v_begin = {50, 'V'}", "v_begin must be"),
            ("P_min = {-1, 'W'}", "P_min must be"),
            ("points = 1", "points must be"),
            ("T = {1, 's'}, T_sweep = {10, 's'}", "T_sweep must be"),
        ],
    ),
    (
        "converters.solar_converter",
        "p n",
        &[("limited = true, T_limit = {0, 's'}", "T_limit must be")],
    ),
    (
        "converters.inverter",
        "p n",
        &[
            ("T_i = {0, 's'}", "P_n, frequency and T_i"),
            ("k_2 = -1", "k_0, k_1 and k_2 must be"),
            ("V_min = {500, 'V'}", "V_min must be"),
            ("T_v = {0, 's'}", "T_v and R_g must be"),
        ],
    ),
    ("converters.variable_load", "", &[("R_g = {0, 'Ohm'}", "T_v and R_g must be")]),
    (
        "hydrogen.fuel_cell",
        "p n",
        &[
            ("cells = 1.5", "cells must be"),
            ("j_0 = {0, 'A/cm^2'}", "area, alpha and j_0"),
            ("B = {0, 'V'}", "B greater than 0 V"),
            ("j_leak = {2, 'A/cm^2'}", "less than j_lim"),
            ("x_O2 = 1.5", "x_O2 must be"),
            ("p_hydrogen = {0, 'Pa'}", "p_hydrogen and p_oxygen"),
        ],
    ),
    ("hydrogen.electrolyser", "p n", &[("area = {0, 'cm^2'}", "area, alpha and j_0")]),
    (
        "storage.supercapacitor",
        "p n",
        &[
            ("C_0 = {0, 'F'}", "C_0 and C_2 must be"),
            ("R_2 = {0, 'Ohm'}", "R_1, R_2 and R_leak"),
            ("parallel = 0", "series and parallel"),
            ("V_max = {0, 'V'}", "V_max must be"),
        ],
    ),
    (
        "wind.turbine",
        "R C",
        &[
            ("C_p_max = 0.6", "limit of Betz"),
            ("lambda_opt = 0", "lambda_opt must be"),
            ("radius = {0, 'm'}", "radius and rho"),
        ],
    ),
    (
        "wind.pitch_control",
        "",
        &[
            ("T_blades = {0, 's'}", "w_max, T_blades and T_back"),
            ("K_i = {-1, 'deg/rad'}", "K_p and K_i"),
            ("pitch_max = {120, 'deg'}", "pitch_max must be"),
        ],
    ),
    (
        "generators.governor",
        "",
        &[
            ("w_set = {0, 'rpm'}", "w_set must be"),
            ("droop = 1", "droop must be"),
            ("K_p = 0", "K_p must be"),
            ("T_out = {0, 's'}", "time constant of the output"),
        ],
    ),
    ("generators.voltage_control", "", &[("V_set = {0, 'V'}", "V_set and V_field")]),
    (
        "generators.generator_set",
        "n",
        &[("P_n = {20, 'kW'}", "P_n must be"), ("T_run = {0, 's'}", "T_run must be")],
    ),
    (
        "systems.house_control",
        "",
        &[
            ("band = 0", "P_n, P_charge and band"),
            ("P_charge = {0, 'W'}", "P_n, P_charge and band"),
            ("level_min = 0.96", "level_min and level_max"),
            ("level_max = 0.99", "level_min and level_max"),
        ],
    ),
];

#[test]
fn values_outside_their_range_are_refused() {
    // Something has to run, also for parts that only have signals.
    for (part, nodes, values) in CASES {
        for (value, message) in *values {
            refuses(PACKS, &format!("energy.{part}({value})"), nodes, message);
        }
    }
}
