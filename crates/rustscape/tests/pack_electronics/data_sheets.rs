//! Parameters from the numbers of data sheets.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::bench::try_compile;
use crate::{PACKS, bench, near, quick};

/// A bench that shows the results of a function in SI units.
fn calling(function: &str, arguments: &str, units: &[&str]) -> String {
    let names: Vec<String> = (1..=units.len()).map(|k| format!("p{k}")).collect();
    let mut text = format!(
        "parameters\n[{}] = electronics.data_sheets.{function}({arguments});\nend\nvariables\n",
        names.join(", ")
    );
    for name in &names {
        let _ = writeln!(text, "x{name} = 0;");
    }
    text += "end\ncomponents\nr = foundation.electrical.elements.resistor;\nend\nconnections\nconnect(r.p, r.n, *);\nend\nequations\n";
    for (name, unit) in names.iter().zip(units) {
        let _ = writeln!(text, "x{name} == value({name}, '{unit}');");
    }
    text + "end"
}

#[track_caller]
fn gives(function: &str, arguments: &str, wanted: &[(&str, f64)]) {
    let units: Vec<&str> = wanted.iter().map(|(unit, _)| *unit).collect();
    let mut run = bench(&calling(function, arguments, &units));
    run.to(1e-3);
    for (k, (_, value)) in wanted.iter().enumerate() {
        near(run.value(&format!("xp{}", k + 1)), *value, 1e-9);
    }
}

#[track_caller]
fn refuses(function: &str, arguments: &str, units: &[&str], message: &str) {
    match try_compile(PACKS, &calling(function, arguments, units)) {
        Ok(_) => panic!("`{function}({arguments})` was accepted"),
        Err(errors) => assert!(errors.contains(message), "{errors}"),
    }
}

const MOTOR: [&str; 3] = ["Ohm", "V*s/rad", "N*m*s/rad"];

#[test]
fn a_brushed_motor_comes_back_from_its_numbers() {
    // The numbers follow from R = 2 Ohm, K = 0.05 V*s/rad and D = 1e-5 N*m*s/rad at 12 V.
    let (r, k, d) = (2.0, 0.05, 1e-5);
    let w = 12.0 * k / (r * d + k * k);
    let arguments = format!(
        "{{12, 'V'}}, {{{w}, 'rad/s'}}, {{{}, 'A'}}, {{{}, 'N*m'}}",
        d * w / k,
        k * 12.0 / r
    );
    gives("brushed_motor", &arguments, &[(MOTOR[0], r), (MOTOR[1], k), (MOTOR[2], d)]);
    refuses(
        "brushed_motor",
        "{12, 'V'}, {200, 'rad/s'}, {-1, 'A'}, {0.3, 'N*m'}",
        &MOTOR,
        "I_free 0 or more",
    );
}

#[test]
fn a_gear_motor_comes_back_from_its_numbers() {
    // The same motor with a gear of 10 to 1 that keeps 80 % of the torque.
    let (r, k, d) = (2.0, 0.05, 1e-5);
    let w = 12.0 * k / (r * d + k * k);
    let arguments = |stall: f64| {
        format!(
            "{{12, 'V'}}, {{{}, 'rad/s'}}, {{{}, 'A'}}, {{{stall}, 'N*m'}}, {{6, 'A'}}, 10",
            w / 10.0,
            d * w / k
        )
    };
    let units = [MOTOR[0], MOTOR[1], MOTOR[2], "1"];
    gives(
        "gear_motor",
        &arguments(2.4),
        &[(units[0], r), (units[1], k), (units[2], d), ("1", 0.8)],
    );
    // 3 N*m are all of the torque of the motor.
    refuses("gear_motor", &arguments(3.1), &units, "contradict each other");
    refuses(
        "gear_motor",
        "{6, 'V'}, {200, 'rpm'}, {3, 'A'}, {0.5, 'N*m'}, {2.4, 'A'}, 47",
        &units,
        "I_free must be less than I_stall",
    );
}

#[test]
fn a_brushless_motor_must_have_one_constant() {
    let units = ["Ohm", "H", "V*s/rad"];
    // 230 rpm/V are 1/0.04152 V*s/rad.
    let k = 30.0 / PI / 230.0;
    let arguments = |torque: f64| {
        format!("{{230, 'rpm/V'}}, {{{torque}, 'N*m/A'}}, {{0.6, 'Ohm'}}, {{0.6, 'mH'}}")
    };
    gives("brushless_motor", &arguments(0.042), &[("Ohm", 0.3), ("H", 3e-4), (units[2], k / 2.0)]);
    refuses("brushless_motor", &arguments(0.05), &units, "K_v and K_t contradict each other");
    refuses("brushless_motor", &arguments(-0.04), &units, "must be greater than 0");
}

#[test]
fn a_stepper_motor_comes_back_from_its_numbers() {
    let units = ["1", "N*m/A"];
    let k = 0.4 / f64::sqrt(2.0) / 1.5;
    gives(
        "stepper_motor",
        "{1.8, 'deg'}, {0.4, 'N*m'}, {1.5, 'A'}, {3, 'V'}, {2, 'Ohm'}",
        &[("1", 50.0), (units[1], k)],
    );
    for (arguments, message) in [
        (
            "{1.7, 'deg'}, {0.4, 'N*m'}, {1.5, 'A'}, {3, 'V'}, {2, 'Ohm'}",
            "step_angle must divide 90 deg",
        ),
        (
            "{1.8, 'deg'}, {0.4, 'N*m'}, {1.5, 'A'}, {12, 'V'}, {2, 'Ohm'}",
            "V_rated, I_rated and R contradict",
        ),
        ("{1.8, 'deg'}, {0, 'N*m'}, {1.5, 'A'}, {3, 'V'}, {2, 'Ohm'}", "must be greater than 0"),
    ] {
        refuses("stepper_motor", arguments, &units, message);
    }
}

#[test]
fn a_relay_comes_back_from_its_numbers() {
    let units = ["A", "A", "s", "s"];
    let arguments = |pull: f64, operate: f64| {
        format!(
            "{{5, 'V'}}, {{70, 'Ohm'}}, {{0.1, 'H'}}, {{{pull}, 'V'}}, {{0.5, 'V'}}, {{{operate}, 'ms'}}, {{4, 'ms'}}"
        )
    };
    // The current reaches 3.75 of 5 V after 0.1 H/70 Ohm log(4).
    let rising = 0.1 / 70.0 * f64::ln(4.0);
    let wanted = [("A", 3.75 / 70.0), ("A", 0.5 / 70.0), ("s", 7e-3 - rising), ("s", 4e-3)];
    gives("relay_coil", &arguments(3.75, 7.0), &wanted);
    refuses(
        "relay_coil",
        &arguments(3.75, 1.9),
        &units,
        "t_operate, L and R contradict each other",
    );
    refuses("relay_coil", &arguments(5.5, 7.0), &units, "V_pull less than V_rated");
    refuses("relay_coil", &arguments(0.4, 7.0), &units, "V_drop must be less than V_pull");
}

#[test]
fn a_fuse_comes_back_from_its_numbers() {
    // Current and time follow from I_min = 2.6 A and 4 A^2*s.
    for amperes in [2.7_f64, 3.0, 5.2, 10.0] {
        let time = -4.0 / 6.76 * f64::ln(1.0 - 6.76 / amperes.powi(2));
        let arguments = format!("{{4, 'A^2*s'}}, {{{amperes}, 'A'}}, {{{time}, 's'}}");
        gives("fuse_current", &arguments, &[("A", 2.6)]);
    }
    refuses(
        "fuse_current",
        "{4, 'A^2*s'}, {5, 'A'}, {0.1, 's'}",
        &["A"],
        "I2t, I_test and t_test contradict",
    );
    refuses("fuse_current", "{4, 'A^2*s'}, {5, 'A'}, {0, 's'}", &["A"], "must be greater than 0");
}

#[test]
fn curves_come_back_from_two_points() {
    let arguments = format!(
        "{{22, 'V'}}, {{1, 'mA'}}, {{{}, 'V'}}, {{5, 'A'}}",
        22.0 * 5000_f64.powf(1.0 / 30.0)
    );
    gives("varistor_exponent", &arguments, &[("1", 30.0)]);
    refuses(
        "varistor_exponent",
        "{22, 'V'}, {1, 'mA'}, {20, 'V'}, {5, 'A'}",
        &["1"],
        "contradict each other",
    );

    // 25 and 85 degrees, for 3950 K.
    let warm = 1e4 * f64::exp(3950.0 * (1.0 / 358.15 - 1.0 / 298.15));
    let arguments = format!("{{298.15, 'K'}}, {{10, 'kOhm'}}, {{358.15, 'K'}}, {{{warm}, 'Ohm'}}");
    gives("thermistor_constant", &arguments, &[("K", 3950.0)]);
    refuses(
        "thermistor_constant",
        "{298.15, 'K'}, {10, 'kOhm'}, {358.15, 'K'}, {12, 'kOhm'}",
        &["K"],
        "the resistance must be smaller at the higher temperature",
    );

    // 1 pA, 5 Ohm and the emission coefficient 2 at 300 K.
    let v_t = 2.0 * 1.380_649e-23 * 300.0 / 1.602_176_634e-19;
    let volts = |amperes: f64| 5.0 * amperes + v_t * f64::ln(amperes / 1e-12);
    let arguments = format!(
        "{{{}, 'V'}}, {{1, 'mA'}}, {{{}, 'V'}}, {{20, 'mA'}}, 2, {{300, 'K'}}",
        volts(1e-3),
        volts(20e-3)
    );
    gives("diode_curve", &arguments, &[("A", 1e-12), ("Ohm", 5.0)]);
    refuses(
        "diode_curve",
        "{3, 'V'}, {1, 'mA'}, {3.01, 'V'}, {20, 'mA'}, 2, {300, 'K'}",
        &["A", "Ohm"],
        "V_1, I_1, V_2, I_2 and n_e contradict each other",
    );
    // Without a positive thermal voltage, any two points would give a resistance.
    for rest in ["0, {300, 'K'}", "-1, {300, 'K'}", "2, {-300, 'K'}"] {
        let arguments = format!("{{3, 'V'}}, {{1, 'mA'}}, {{3.3, 'V'}}, {{20, 'mA'}}, {rest}");
        let message = "n_e and T must be greater than 0";
        refuses("diode_curve", &arguments, &["A", "Ohm"], message);
    }
    refuses(
        "thermistor_constant",
        "{-10, 'K'}, {10, 'kOhm'}, {358.15, 'K'}, {1, 'kOhm'}",
        &["K"],
        "T_1 and T_2 greater than 0 K",
    );
}

#[test]
fn a_simulated_motor_has_its_free_speed_and_stall_torque() {
    let motor = |load: &str| {
        format!(
            "parameters
               [R_a, K, D] = electronics.data_sheets.brushed_motor({{12, 'V'}}, {{3000, 'rpm'}}, {{0.2, 'A'}}, {{0.1, 'N*m'}});
             end
             components
               s = foundation.electrical.sources.dc_voltage(v0 = {{12, 'V'}});
               m = electrical.machines.dc_permanent_magnet(R_a = R_a, L_a = {{1, 'mH'}}, K = K, D = D, J = {{1e-6, 'kg*m^2'}});
               {load}
             end
             connections
               connect(s.p, m.p); connect(s.n, m.n, *); connect(m.C, *);
               connect(m.R, x.R); connect(x.C, *);
             end"
        )
    };
    let mut free = bench(&motor("x = torque;"));
    free.to(1.0);
    near(free.value("m.w"), 100.0 * PI, 1e-6);
    near(free.value("m.i"), 0.2, 1e-6);
    let mut held = bench(&motor("x = constant_angular_velocity(w0 = {0, 'rad/s'});"));
    held.to(0.1);
    near(held.value("x.t"), 0.1, 1e-6);
}

#[test]
fn a_simulated_stepper_holds_its_torque() {
    // Both windings carry 1.5 A. While the rotor is turned slowly through one tooth, the
    // largest torque against it is the one of the data sheet, up to the angle of a sample.
    let mut run = bench(
        "parameters
           [teeth, K] = electronics.data_sheets.stepper_motor({1.8, 'deg'}, {0.4, 'N*m'}, {1.5, 'A'}, {3, 'V'}, {2, 'Ohm'});
         end
         components
           m = electronics.motors.stepper(teeth = teeth, K = K, t_detent = {0, 'N*m'}, w_rotor.value = {0.01, 'rad/s'}, i_a.value = {1.5, 'A'}, i_b.value = {1.5, 'A'});
           a = foundation.electrical.sources.dc_current(i0 = {1.5, 'A'});
           b = foundation.electrical.sources.dc_current(i0 = {1.5, 'A'});
           drive = constant_angular_velocity(w0 = {0.01, 'rad/s'});
         end
         connections
           connect(a.n, m.a_p); connect(b.n, m.b_p); connect(a.p, b.p, m.a_n, m.b_n, *);
           connect(m.R, drive.R); connect(m.C, drive.C, *);
         end",
    );
    let turn = 2.0 * PI / 50.0 / 0.01;
    let most = (1..=200_u32)
        .map(|k| run.to(turn * f64::from(k) / 200.0).value("m.t_e").abs())
        .fold(0.0, f64::max);
    // A sample is at most half of 1.8 electrical degrees away from the peak.
    assert!(most <= 0.4 * (1.0 + 1e-9) && most >= 0.4 * f64::cos(0.9_f64.to_radians()), "{most}");
}

#[test]
fn a_simulated_relay_and_fuse_need_their_times() {
    let mut run = bench(
        "parameters
           [I_pull, I_drop, t_close, t_open] = electronics.data_sheets.relay_coil({5, 'V'}, {70, 'Ohm'}, {0.1, 'H'}, {3.75, 'V'}, {0.5, 'V'}, {7, 'ms'}, {4, 'ms'});
           I_min = electronics.data_sheets.fuse_current({4, 'A^2*s'}, {5, 'A'}, {0.3, 's'});
         end
         components
           coil = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
           s = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
           k = electronics.protection.relay(I_pull = I_pull, I_drop = I_drop, t_close = t_close, t_open = t_open);
           r = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
           i = foundation.electrical.sources.dc_current(i0 = {5, 'A'});
           f = electronics.protection.fuse(I_min = I_min);
           beside = foundation.electrical.elements.resistor(R = {1, 'MOhm'});
         end
         connections
           connect(coil.p, k.p); connect(s.p, k.c); connect(k.no, r.p);
           connect(i.n, f.p, beside.p);
           connect(coil.n, k.n, s.n, r.n, i.p, f.n, beside.n, *);
         end",
    );
    run.to(7e-3 - 1e-6).is("r.i", 0.0, 1e-6);
    run.to(7e-3 + 1e-6).is("r.i", 12.0 / 10.02, 1e-6);
    run.to(0.3 - 1e-4).is("f.blown", 0.0, 0.0);
    run.to(0.3 + 1e-4).is("f.blown", 1.0, 0.0);
}

/// A brushless motor for 230 rpm/V with 0.6 Ohm and 0.6 mH between two terminals, at a bridge with
/// 12 V and almost no resistance.
fn drone_motor(rest: &str, wires: &str) -> String {
    format!(
        "parameters
           [R_s, L_s, K] = electronics.data_sheets.brushless_motor({{230, 'rpm/V'}}, {{0.0415, 'N*m/A'}}, {{0.6, 'Ohm'}}, {{0.6, 'mH'}});
         end
         components
           s = foundation.electrical.sources.dc_voltage(v0 = {{12, 'V'}});
           share = foundation.signal.sources.constant(c = 1);
           d = electronics.drivers.six_step_bridge(R_on = {{1e-6, 'Ohm'}});
           m = electronics.motors.brushless(R_s = R_s, L_s = L_s, K = K, D = {{0, 'N*m*s/rad'}}, J = {{2e-6, 'kg*m^2'}}, theta.value = {{1.5, 'rad'}});
           {rest}
         end
         connections
           connect(s.p, d.p); connect(s.n, d.n, *);
           connect(share.y, d.u); connect(m.h, d.h); connect(d.a, m.s); connect(m.C, *);
           {wires}
         end"
    )
}

#[test]
fn a_simulated_brushless_motor_has_the_numbers_of_its_data_sheet() {
    // Without a load, 230 rpm for each volt.
    let mut free = quick(&drone_motor("", ""));
    free.to(0.3);
    near(free.value("m.w"), 230.0 * 12.0 * PI / 30.0, 1e-3);
    // Held at rest, the current grows to 12 V/0.6 Ohm with the time constant 0.6 mH/0.6 Ohm, and each
    // ampere gives 0.0415 N*m.
    let mut held = quick(&drone_motor(
        "stop = constant_angular_velocity(w0 = {0, 'rad/s'});",
        "connect(m.R, stop.R); connect(stop.C, *);",
    ));
    held.to(1e-3);
    near(held.value("s.i").abs(), 20.0 * (1.0 - f64::exp(-1.0)), 1e-4);
    held.to(0.05);
    near(held.value("s.i").abs(), 20.0, 1e-4);
    // K_v decides, and 1/K_v is 0.04152 N*m/A.
    near(held.value("m.t_e") / held.value("s.i").abs(), 0.0415, 1e-3);
}

/// The voltage of a part `d` that carries a constant current.
fn volts_at(parameters: &str, part: &str, amperes: f64) -> f64 {
    let mut run = quick(&format!(
        "parameters
           {parameters};
         end
         components
           s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
           d = electronics.{part};
         end
         connections
           connect(s.n, d.p); connect(s.p, d.n, *);
         end"
    ));
    // 10 nF need 0.2 ms to reach 24 V with 1 mA.
    run.to(2e-3).value("d.v")
}

#[test]
fn a_simulated_varistor_and_diode_meet_the_points_of_their_data_sheets() {
    let exponent = "alpha = electronics.data_sheets.varistor_exponent({24, 'V'}, {1, 'mA'}, {43, 'V'}, {10, 'A'})";
    let varistor = "protection.varistor(V_1 = {24, 'V'}, alpha = alpha, R_s = {0, 'Ohm'}, W_max = {1000, 'J'})";
    near(volts_at(exponent, varistor, 1e-3), 24.0, 1e-5);
    near(volts_at(exponent, varistor, 10.0), 43.0, 1e-5);

    // A red diode with 1.8 V at 2 mA and 2.0 V at 20 mA.
    let curve = "[I_s, R_s] = electronics.data_sheets.diode_curve({1.8, 'V'}, {2, 'mA'}, {2.0, 'V'}, {20, 'mA'}, 2, {300.15, 'K'})";
    let diode = "lights.led(V_f = {2.0, 'V'}, I_test = {20, 'mA'}, n_e = 2, R_s = R_s, T_j = {300.15, 'K'})";
    near(volts_at(curve, diode, 2e-3), 1.8, 1e-6);
    near(volts_at(curve, diode, 20e-3), 2.0, 1e-6);
}
