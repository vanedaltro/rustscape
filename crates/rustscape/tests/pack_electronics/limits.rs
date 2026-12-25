//! Parameters outside of their range give messages.

use crate::PACKS;
use crate::bench::refuses;

/// A part with nodes to connect, and pairs of a parameter and a part of the message.
type Case = (&'static str, &'static str, &'static [(&'static str, &'static str)]);

const CASES: &[Case] = &[
    (
        "motors.brushless",
        "R C s",
        &[
            ("pole_pairs = 1.5", "pole_pairs must be"),
            ("R_s = {0, 'Ohm'}", "R_s must be greater"),
            ("L_s = {0, 'H'}", "L_s must be greater"),
            ("K = {0, 'V*s/rad'}", "K must be greater"),
        ],
    ),
    (
        "motors.stepper",
        "R C a_p a_n b_p b_n",
        &[
            ("teeth = 0", "teeth must be"),
            ("R_s = {-1, 'Ohm'}", "R_s must be greater"),
            ("L_s = {0, 'H'}", "L_s must be greater"),
            ("K = {0, 'N*m/A'}", "K must be greater"),
            ("t_detent = {-1, 'N*m'}", "t_detent must be"),
        ],
    ),
    (
        "motors.gear_motor",
        "p n R",
        &[
            ("I_free = {3, 'A'}", "I_free must be less than I_stall"),
            ("t_stall = {5, 'N*m'}", "contradict each other"),
            ("ratio = 0", "ratio must be greater than 0"),
        ],
    ),
    (
        "motors.hobby_servo",
        "p n R",
        &[
            ("span = {2, 'ms'}", "span must be"),
            ("travel = {0, 'deg'}", "travel must be"),
            ("dead_band = {6, 'deg'}", "dead_band must be"),
            ("t_lost = {0, 's'}", "t_lost must be"),
        ],
    ),
    (
        "drivers.motor_bridge",
        "p n a b",
        &[
            ("R_on = {0, 'Ohm'}", "R_on and R_diode"),
            ("V_diode = {-1, 'V'}", "V_diode must be"),
            ("f_pwm = {0, 'Hz'}", "f_pwm must be"),
        ],
    ),
    (
        "drivers.six_step_bridge",
        "p n a",
        &[("R_diode = {0, 'Ohm'}", "R_on and R_diode"), ("f_pwm = {0, 'Hz'}", "f_pwm must be")],
    ),
    (
        "drivers.stepper_driver",
        "p n a_p a_n b_p b_n",
        &[
            ("microsteps = 0", "microsteps must be"),
            ("I_peak = {0, 'A'}", "I_peak must be"),
            ("ripple = {2, 'A'}", "ripple must be"),
        ],
    ),
    (
        "protection.relay",
        "p n c no nc",
        &[
            ("R = {0, 'Ohm'}", "R and L"),
            ("I_drop = {60, 'mA'}", "I_drop must be"),
            ("t_close = {-1, 's'}", "t_close and t_open"),
            ("t_bounce = {0, 's'}", "t_bounce must be"),
            ("bounces = 0.5", "bounces must be"),
            ("R_contact = {0, 'Ohm'}", "R_contact must be"),
            ("G_open = {0, '1/Ohm'}", "G_open must be"),
        ],
    ),
    (
        "protection.fuse",
        "p n",
        &[
            ("I2t = {0, 'A^2*s'}", "I2t and I_min"),
            ("R = {0, 'Ohm'}", "R must be"),
            ("V_arc = {0, 'V'}", "V_arc must be"),
            ("G_open = {100, '1/Ohm'}", "G_open must be"),
        ],
    ),
    (
        "protection.varistor",
        "p n",
        &[
            ("V_1 = {0, 'V'}", "V_1 and I_1"),
            ("alpha = 1", "alpha must be"),
            ("R_s = {-1, 'Ohm'}", "R_s must be"),
            ("C = {0, 'F'}", "C must be"),
            ("W_max = {0, 'J'}", "W_max must be"),
        ],
    ),
    (
        "protection.transient_suppressor",
        "p n",
        &[
            ("V_br = {0, 'V'}", "V_br must be"),
            ("V_clamp = {10, 'V'}", "V_clamp must be"),
            ("P_max = {0, 'W'}", "I_pulse and P_max"),
            ("R_f = {0, 'Ohm'}", "V_f must be"),
            ("C = {0, 'F'}", "C and G_off"),
        ],
    ),
    (
        "supplies.voltage_regulator",
        "p n o",
        &[
            ("V_set = {0, 'V'}", "V_set must be"),
            ("V_drop = {0, 'V'}", "V_drop and I_rated"),
            ("I_limit = {0.1, 'A'}", "I_limit must be"),
            ("I_quiet = {-1, 'A'}", "I_quiet must be"),
            ("R_back = {0, 'Ohm'}", "R_out must be"),
        ],
    ),
    (
        "supplies.battery_holder",
        "n",
        &[
            ("cells = 1.5", "cells must be"),
            ("soc_start = 2", "soc_start must be"),
            ("R_contact = {-1, 'Ohm'}", "R_contact must be"),
        ],
    ),
    (
        "lights.led",
        "p n",
        &[
            ("n_e = 0", "T_j and n_e"),
            ("I_test = {0, 'A'}", "I_test must be"),
            ("V_f = {0.1, 'V'}", "V_f must be"),
            ("P_light = {80, 'mW'}", "P_light must be"),
            ("I_v = {-1, 'cd'}", "I_v must be"),
        ],
    ),
    ("sensors.quadrature_encoder", "R C", &[("lines = 0", "lines must be")]),
    (
        "sensors.hall_switch",
        "",
        &[("B_off = {6, 'mT'}", "B_on must be"), ("t_delay = {0, 's'}", "t_delay must be")],
    ),
    (
        "sensors.quadrature_decoder",
        "",
        &[("lines = 2.5", "lines must be"), ("t_least = {-1, 's'}", "t_least must be")],
    ),
    (
        "sensors.current_shunt",
        "p n",
        &[
            ("R = {0, 'Ohm'}", "R must be"),
            ("gain = 0", "gain must be"),
            ("V_zero = {5, 'V'}", "V_zero must be"),
            ("bandwidth = {0, 'Hz'}", "bandwidth must be"),
        ],
    ),
    (
        "sensors.thermistor",
        "p n H",
        &[("B = {0, 'K'}", "R_25 and B"), ("C_th = {0, 'J/K'}", "G_th and C_th")],
    ),
    (
        "sensors.photodiode",
        "p n",
        &[
            ("area = {0, 'm^2'}", "S and area"),
            ("n_e = 0", "I_dark, n_e and T_j"),
            ("C = {0, 'F'}", "R_sh and C"),
        ],
    ),
    (
        "sensors.light_dependent_resistor",
        "p n",
        &[
            ("R_10 = {2, 'MOhm'}", "R_10 must be"),
            ("gamma = 0", "gamma must be"),
            ("t_dark = {0, 's'}", "t_light and t_dark"),
        ],
    ),
    (
        "sensors.strain_gauge_bridge",
        "p n a b",
        &[
            ("R = {0, 'Ohm'}", "R must be"),
            ("gauge_factor = 0", "gauge_factor must be"),
            ("active = 3", "active must be"),
        ],
    ),
    (
        "sensors.accelerometer",
        "V",
        &[
            ("f_n = {0, 'Hz'}", "m and f_n"),
            ("damping = 0", "damping must be"),
            ("resolution = {0, 'm/s^2'}", "resolution must be"),
            ("noise = {-1, 'm/s^2'}", "noise must be"),
            ("most = {-1, 'm/s^2'}", "highest must be"),
            ("T = {0, 's'}", "T must be"),
            ("seed = 0", "seed must be"),
        ],
    ),
    (
        "sensors.gyroscope",
        "R C",
        &[
            ("bandwidth = {0, 'Hz'}", "bandwidth must be"),
            ("resolution = {0, 'rad/s'}", "resolution must be"),
        ],
    ),
    (
        "sensors.ultrasonic_distance",
        "",
        &[
            ("T_air = {0, 'K'}", "T_air and T_assumed"),
            ("furthest = {1, 'cm'}", "furthest must be"),
            ("resolution = {0, 'm'}", "resolution must be"),
        ],
    ),
    (
        "robots.approach_control",
        "",
        &[
            ("gain = {0, '1/s'}", "v_most and gain"),
            ("K_p = {-1, 's/m'}", "K_p and K_i"),
            ("rest = {-1, 'm'}", "rest must be"),
        ],
    ),
];

#[test]
fn every_part_refuses_parameters_outside_of_their_range() {
    for (part, nodes, cases) in CASES {
        for (value, message) in *cases {
            // A resistor keeps the bench from being empty of nodes for parts with signals only.
            let part = format!(
                "electronics.{part}({value});\nground = foundation.electrical.elements.reference"
            );
            refuses(PACKS, &part, nodes, message);
        }
    }
}
