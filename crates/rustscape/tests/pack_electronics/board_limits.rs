//! Parameters of the parts for circuit boards outside of their range give messages.

use crate::PACKS;
use crate::bench::refuses;

/// A part with nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "semiconductors.bipolar_transistor",
        "b c e",
        &[
            ("beta_F = 0", "I_s, beta_F"),
            ("V_A = {0, 'V'}", "V_A and T_j"),
            ("R_b = {-1, 'Ohm'}", "R_b and R_c"),
            ("t_R = {-1, 's'}", "t_F and t_R"),
            ("C_be = {0, 'F'}", "C_be and C_bc"),
        ],
    ),
    (
        "semiconductors.field_effect_transistor",
        "g d s",
        &[
            ("V_th = {0, 'V'}", "V_th and K"),
            ("lambda = {-1, '1/V'}", "lambda must be"),
            ("R_g = {0, 'Ohm'}", "R_g greater"),
            ("C_oss = {50, 'pF'}", "C_iss and C_oss"),
            ("R_diode = {0, 'Ohm'}", "R_diode greater"),
            ("G_off = {0, '1/Ohm'}", "G_off must be"),
        ],
    ),
    (
        "semiconductors.zener_diode",
        "p n",
        &[
            ("V_z = {0, 'V'}", "V_z, I_z"),
            ("T_j = {0, 'K'}", "T_j must be"),
            ("R_s = {200, 'Ohm'}", "V_f greater"),
            ("V_k = {2, 'V'}", "V_z must be"),
            ("C = {0, 'F'}", "T_j and C"),
        ],
    ),
    (
        "semiconductors.schottky_diode",
        "p n",
        &[("n_e = 0", "I_s, n_e"), ("I_R = {-1, 'A'}", "R_s and I_R"), ("C = {0, 'F'}", "V_R, C")],
    ),
    (
        "semiconductors.thyristor",
        "g a k",
        &[
            ("r_T = {0, 'Ohm'}", "V_T0 and r_T"),
            ("I_gt = {0, 'A'}", "I_gt, V_gt"),
            ("I_L = {1, 'mA'}", "I_L I_h or more"),
            ("t_stay = {0, 's'}", "t_stay must be"),
            ("G_off = {1, '1/Ohm'}", "less than I_h/V_T0"),
        ],
    ),
    (
        "semiconductors.triac",
        "g a k",
        &[
            ("V_T0 = {0, 'V'}", "V_T0 and r_T"),
            ("R_g = {0, 'Ohm'}", "I_gt, V_gt"),
            ("I_h = {0, 'A'}", "I_h must be"),
            ("t_stay = {0, 's'}", "t_stay must be"),
            ("G_off = {1, '1/Ohm'}", "less than I_h/V_T0"),
        ],
    ),
    (
        "semiconductors.optocoupler",
        "p n c e",
        &[
            ("CTR = 0", "CTR, I_f"),
            ("I_sat = {6, 'mA'}", "I_sat between"),
            ("t_r = {0, 's'}", "t_r, G_off"),
            ("C_in = {0, 'F'}", "G_off and C_in"),
        ],
    ),
    (
        "passive.real_capacitor",
        "p n",
        &[
            ("ESL = {0, 'H'}", "C_0 and ESL"),
            ("ESR = {-1, 'Ohm'}", "ESR must be"),
            ("V_half = {0, 'V'}", "V_half must be"),
        ],
    ),
    (
        "passive.saturating_inductor",
        "p n",
        &[
            ("I_sat = {0, 'A'}", "L_0 and I_sat"),
            ("drop = 1", "drop and rest"),
            ("R_core = {0, 'Ohm'}", "R_core greater"),
        ],
    ),
    (
        "passive.coupled_coils",
        "a b c d",
        &[
            ("ratio = 0", "L_1, ratio"),
            ("k = 1", "k must be"),
            ("R_1 = {-1, 'Ohm'}", "R_1 and R_2"),
        ],
    ),
    (
        "passive.crystal",
        "p n",
        &[("C_1 = {0, 'F'}", "f_s, C_1"), ("R_1 = {-1, 'Ohm'}", "R_1 must be")],
    ),
    ("transducers.peltier_element", "p n C H", &[("K = {0, 'W/K'}", "S, R and K")]),
    (
        "transducers.piezo_element",
        "p n R C",
        &[
            ("x_free = {0, 'm'}", "V_most, x_free"),
            ("C_free = {1, 'nF'}", "C_free must be"),
            ("R_leak = {0, 'Ohm'}", "R_leak greater"),
        ],
    ),
    (
        "transducers.loudspeaker",
        "p n",
        &[("L_e = {0, 'H'}", "R_e, L_e"), ("Q_es = 0", "Q_ms, Q_es"), ("r = {0, 'm'}", "S_d, r")],
    ),
    (
        "sensors.thermocouple",
        "p n H C",
        &[("R = {-1, 'Ohm'}", "R must be"), ("C_th = {0, 'J/K'}", "G_th and C_th")],
    ),
    (
        "sensors.load_cell",
        "p n a b R C",
        &[
            ("F_rated = {0, 'N'}", "F_rated and x_rated"),
            ("sensitivity = 0.2", "sensitivity must be"),
            ("damping = {-1, 'N*s/m'}", "damping 0"),
            ("zero = 0.2", "zero must be"),
        ],
    ),
    (
        "analog.comparator",
        "a b y p n",
        &[
            ("V_hys = {0, 'V'}", "V_hys must be"),
            ("R_low = {0, 'Ohm'}", "R_high and R_low"),
            ("t_delay = {0, 's'}", "t_rise and t_fall"),
            ("V_min = {0, 'V'}", "V_min must be"),
        ],
    ),
    (
        "analog.instrumentation_amplifier",
        "a b r o p n",
        &[
            ("R_g = {0, 'Ohm'}", "R_0, R_g"),
            ("cmrr = 0", "cmrr, gbw"),
            ("V_min = {0, 'V'}", "V_low and V_high"),
            ("R_out = {0, 'Ohm'}", "R_out and G_off"),
        ],
    ),
    (
        "analog.voltage_reference",
        "r k a",
        &[
            ("V_ref = {1, 'V'}", "V_on must be"),
            ("error = 1", "error must be"),
            ("Z = {0, 'Ohm'}", "Z and R_on"),
            ("I_most = {0.1, 'mA'}", "I_most greater"),
        ],
    ),
    (
        "analog.timer",
        "trigger threshold control reset y discharge p n",
        &[("V_reset = {0, 'V'}", "V_reset must be"), ("R_dis = {0, 'Ohm'}", "R_high and R_low")],
    ),
    (
        "digital.input_pin",
        "a p n",
        &[("low = 0.8", "low must be"), ("R_in = {0, 'Ohm'}", "R_in and V_min")],
    ),
    (
        "digital.output_pin",
        "y p n",
        &[
            ("start = 0.5", "start must be"),
            ("I_own = {-1, 'A'}", "I_own must be"),
            ("V_on = {1, 'V'}", "V_on greater"),
        ],
    ),
    (
        "digital.logic_gate",
        "a b y p n",
        &[
            ("low = 0", "low must be"),
            ("t_delay = {0, 's'}", "t_rise and t_fall"),
            ("start = 2", "start must be"),
        ],
    ),
    (
        "digital.flip_flop",
        "d c clear q q_not p n",
        &[("high = 0.2", "low must be"), ("R_high = {0, 'Ohm'}", "R_high and R_low")],
    ),
    (
        "digital.analog_to_digital",
        "a r g",
        &[
            ("bits = 2.5", "bits must be"),
            ("t_convert = {1, 's'}", "t_convert must be"),
            ("gain_error = -1", "gain_error must be"),
            ("R_ref = {0, 'Ohm'}", "R_in and R_ref"),
        ],
    ),
    (
        "digital.digital_to_analog",
        "r o p n",
        &[("bits = 30", "bits must be"), ("t_settle = {0, 's'}", "t_settle and R_ref")],
    ),
    (
        "drivers.gate_driver",
        "a g y p n",
        &[("I_sink = {0, 'A'}", "V_test, I_source"), ("V_low = {3, 'V'}", "low must be")],
    ),
    (
        "converters.step_down",
        "p n o",
        &[
            ("L = {0, 'H'}", "f and L"),
            ("R_on = {0, 'Ohm'}", "R_on and R_diode"),
            ("V_diode = {-1, 'V'}", "V_diode must be"),
        ],
    ),
    ("converters.step_up", "p n o", &[("f = {0, 'Hz'}", "f and L")]),
    ("converters.step_up_down", "p n o", &[("R_L = {-1, 'Ohm'}", "R_L must be")]),
    (
        "converters.flyback",
        "p n o m",
        &[("ratio = 0", "ratio must be"), ("R_2 = {-1, 'Ohm'}", "R_1 and R_2")],
    ),
    (
        "converters.voltage_control",
        "",
        &[
            ("t_soft = {0, 's'}", "t_soft must be"),
            ("d_most = 1.1", "d_most must be"),
            ("T_i = {0, 's'}", "K_v, K_i"),
            ("I_light = {-1, 'A'}", "I_light must be"),
        ],
    ),
    (
        "supplies.switching_regulator",
        "p n o",
        &[("L = {0, 'H'}", "L, C, V and f"), ("V_set = {0, 'V'}", "V_set, I_most")],
    ),
    (
        "supplies.battery_charger",
        "p n o",
        &[("V_again = {4.3, 'V'}", "V_pre, V_again"), ("C = {0, 'F'}", "L, C, V and f")],
    ),
    (
        "supplies.charge_logic",
        "",
        &[("I_end = {2, 'A'}", "I_pre and I_end"), ("t_check = {0, 's'}", "t_check must be")],
    ),
    (
        "devices.thermostat",
        "p n C H",
        &[
            ("T_set = {20, 'K'}", "T_set must be"),
            ("V_hys = {0, 'V'}", "V_hys must be"),
            ("dT_max = {400, 'K'}", "dT_max less"),
        ],
    ),
];

#[test]
fn every_part_of_a_circuit_refuses_parameters_outside_of_their_range() {
    for (part, nodes, cases) in CASES {
        for (value, message) in *cases {
            // A reference keeps the bench from being empty of nodes for parts with signals only.
            let part = format!(
                "electronics.{part}({value});\nground = foundation.electrical.elements.reference"
            );
            refuses(PACKS, &part, nodes, message);
        }
    }
}
