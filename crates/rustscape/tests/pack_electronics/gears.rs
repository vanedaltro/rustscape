//! Motors with gears, and servos.

use std::f64::consts::PI;

use crate::bench::Bench;
use crate::{PACKS, bench, near, quick, supply};

const RPM: f64 = PI / 30.0;

/// A gear motor at 6 V that is held at a speed of its output.
fn held(w: f64) -> String {
    format!(
        "components
           {}
           m = electronics.motors.gear_motor;
           drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *); connect(m.R, drive.R); connect(drive.C, *);
         end",
        supply(6.0)
    )
}

#[test]
fn a_gear_motor_has_the_numbers_of_its_data_sheet() {
    // 200 rpm, 0.1 A, 0.5 N*m and 2.4 A: torque and current are straight lines.
    let free = 200.0 * RPM;
    for share in [0.02, 0.5, 0.9] {
        let rotor = format!("{{{}, 'rad/s'}}", 47.0 * share * free);
        let mut bench = Bench::set(PACKS, &held(share * free), &[("m.motor.w_rotor", &rotor)]);
        bench.to(0.05);
        near(bench.value("drive.t"), 0.5 * (1.0 - share), 1e-6);
        near(bench.value("m.motor.i"), 2.4 - 2.3 * share, 1e-6);
        bench.audit(&["s", "drive"]);
    }
    let mut bench = bench(&format!(
        "components
           {}
           m = electronics.motors.gear_motor;
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *);
         end",
        supply(6.0)
    ));
    bench.to(1.0);
    near(bench.value("m.R.w"), free, 1e-6);
    near(bench.value("m.motor.i"), 0.1, 1e-6);
    bench.audit(&["s"]);
}

/// A servo whose pulses have the width `ms`, with more parts and connections.
fn servo(ms: f64, parts: &str, wires: &str) -> String {
    format!(
        "components
           {}
           pulses = foundation.signal.sources.pulse_train(t_period = {{20, 'ms'}}, t_width = {{{ms}, 'ms'}});
           m = electronics.motors.hobby_servo;
           {parts}
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *); connect(pulses.y, m.pulse);
           {wires}
         end",
        supply(5.0)
    )
}

#[test]
fn a_servo_goes_where_the_pulse_asks() {
    for (width, degrees) in [(1.0, -45.0), (1.2, -27.0), (1.75, 22.5), (2.0, 45.0), (2.2, 45.0)] {
        let mut bench = quick(&servo(width, "", ""));
        bench.to(0.8);
        let angle = bench.value("m.angle") * 180.0 / PI;
        assert!((angle - degrees).abs() <= 0.31, "{angle} instead of {degrees}");
        bench.audit(&["s"]);
    }
    // 60 degrees take 0.17 s at full speed. The way from 0 to 40 degrees is outside of the range in
    // which the control slows down.
    let mut bench = quick(&servo(2.0, "", ""));
    let begin = bench.to(0.05).value("m.angle");
    let end = bench.to(0.1).value("m.angle");
    let speed = (end - begin) / 0.05 * 180.0 / PI;
    // The switches of the bridge take a part of the voltage, less than 3 %.
    let free = 60.0 / 0.17;
    assert!(speed < free && speed > 0.97 * free, "{speed} instead of {free} degrees per second");
}

#[test]
fn a_loaded_servo_gives_way_a_little_and_a_lost_signal_switches_it_off() {
    let load = "weight = constant_torque(t0 = {-0.2, 'N*m'}); stop = foundation.signal.sources.step(before = 1, after = 0, t_step = {30, 's'}); gate = foundation.signal.arithmetic.multiply;";
    let wires = "connect(m.R, weight.R); connect(weight.C, *); connect(pulses.y, gate.u1); connect(stop.y, gate.u2);";
    let text = servo(1.75, load, wires)
        .replace("connect(pulses.y, m.pulse);", "connect(gate.y, m.pulse);")
        .replace("hobby_servo", "hobby_servo(friction = foundation.enum.friction_model.smooth)");
    let mut bench = quick(&text);
    // With the smooth friction, the gear creeps on for seconds, because its losses fade out near rest.
    bench.to(29.95);
    // At rest the gear has no losses, so the motor needs 0.2 N*m/250. The control asks for
    // the share of 5 V that makes this current in the motor and two switches. The share grows from
    // 0 to 1 between the dead band of 0.3 degrees and 5 degrees.
    let free = 60.0 / 0.17 * PI / 180.0;
    let k = (5.0 - 5.0 * 0.12) / (250.0 * free);
    let share = 0.2 / 250.0 / k * (5.0 + 0.2) / 5.0;
    let angle = bench.value("m.angle") * 180.0 / PI;
    assert!((angle - (22.5 - 0.3 - 4.7 * share)).abs() < 1e-3, "{angle} with the share {share}");
    // The last pulse ends at 29.98175 s, and the motor is off 0.1 s later.
    bench.to(30.08).is("m.logic.enable", 1.0, 0.0);
    bench.to(30.083).is("m.logic.enable", 0.0, 0.0);
    let before = bench.value("m.angle");
    bench.to(30.1);
    assert!(bench.value("m.angle") < before - 1e-3, "nothing holds the load any more");
}

#[test]
fn a_small_load_does_not_make_a_servo_switch_without_end() {
    // Such loads need a smaller share than full_error and dead_band would give with a jump at the end of
    // the dead band. The bridge then changed its state thousands of times in a second.
    for load in [-0.03, 0.002, 0.01, 0.03] {
        let mut bench = quick(&servo(
            1.75,
            &format!("weight = constant_torque(t0 = {{{}, 'N*m'}});", -load),
            "connect(m.R, weight.R); connect(weight.C, *);",
        ));
        bench.to(1.0);
        let steps = bench.run.statistics().steps;
        assert!(steps < 20_000, "{steps} steps with {load} N*m");
        let angle = bench.value("m.angle") * 180.0 / PI;
        let error = (22.5 - angle) * f64::signum(load);
        assert!((0.29..0.8).contains(&error), "{angle} with {load} N*m");
    }
}

#[test]
fn a_loaded_servo_stands_still() {
    // The teeth hold every torque of the motor between the efficiency and 1/efficiency times the one
    // without losses. The servo comes from below, so it stops where the motor gives too little to go
    // on, and the angle lies between those for these two torques.
    let free = 60.0 / 0.17 * PI / 180.0;
    let k = (5.0 - 5.0 * 0.12) / (250.0 * free);
    let efficiency = 0.4 / (250.0 * k);
    for load in [0.2, 0.1, -0.1] {
        let mut bench = quick(&servo(
            1.75,
            &format!("weight = constant_torque(t0 = {{{}, 'N*m'}});", -load),
            "connect(m.R, weight.R); connect(weight.C, *);",
        ));
        let early = bench.to(1.0).value("m.angle");
        let late = bench.to(5.0).value("m.angle");
        assert!((late - early).abs() < 1e-9, "creeps by {} rad", late - early);
        let error =
            |torque: f64| 0.3 + 4.7 * f64::abs(load) / 250.0 / k * (5.0 + 0.2) / 5.0 * torque;
        let angle = (22.5 - late * 180.0 / PI) * f64::signum(load);
        assert!(angle > error(efficiency) && angle < error(1.0 / efficiency), "{angle}");
        bench.audit(&["s", "weight"]);
    }
}
