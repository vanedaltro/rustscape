//! Brushless motors: voltage, sensors and torque.

use std::f64::consts::PI;

use crate::bench::Bench;
use crate::{bench, near, quick, supply};

/// The default motor.
const K: f64 = 0.0208;
const R: f64 = 0.3;
const PAIRS: f64 = 4.0;
/// Resistance of a switch of the default bridge.
const SWITCH: f64 = 0.1;

/// The shape of the voltage, from straight lines through its corners.
fn trapezoid(degrees: f64) -> f64 {
    let x = degrees.rem_euclid(360.0);
    match x {
        x if x < 30.0 => x / 30.0,
        x if x < 150.0 => 1.0,
        x if x < 210.0 => (180.0 - x) / 30.0,
        x if x < 330.0 => -1.0,
        x => (x - 360.0) / 30.0,
    }
}

#[test]
fn an_open_motor_shows_trapezoids_and_its_sensors() {
    // One electrical turn in a second.
    let mut bench = bench(&format!(
        "components
           m = electronics.motors.brushless(hall_error = {{10, 'deg'}}, w_rotor.value = {{{w}, 'rad/s'}});
           star = foundation.electrical.elements.three_phase_star_load(R = {{1, 'MOhm'}});
           drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
         end
         connections
           connect(m.s, star.p); connect(star.n, *);
           connect(m.R, drive.R); connect(m.C, drive.C, *);
         end",
        w = 2.0 * PI / PAIRS
    ));
    let peak = K * 2.0 * PI / PAIRS;
    let mut changes = 0;
    let mut before = [0.0, 0.0, 1.0];
    for step in 0..72_u32 {
        let degrees = 2.5 + 5.0 * f64::from(step);
        bench.to(degrees / 360.0);
        for (phase, late) in [(1, 0.0), (2, 120.0), (3, 240.0)] {
            // The star point of the motor floats by the mean of the shapes.
            let mean =
                [0.0, 120.0, 240.0].map(|x| trapezoid(degrees - x)).iter().sum::<f64>() / 3.0;
            let wanted = peak * (trapezoid(degrees - late) - mean);
            bench.is(&format!("m.s.V({phase})"), wanted, 1e-6 * peak);
        }
        let seen = [1, 2, 3].map(|k| bench.value(&format!("m.h({k})")));
        let wanted = [0.0, 120.0, 240.0].map(|late| {
            let x = (degrees - 10.0 - late).rem_euclid(360.0);
            f64::from(u8::from(x > 30.0 && x < 210.0))
        });
        assert_eq!(seen, wanted, "at {degrees} degrees");
        let different = seen.iter().zip(&before).filter(|(a, b)| a != b).count();
        assert!(different <= 1, "one sensor changes at a time");
        changes += different;
        before = seen;
    }
    assert_eq!(changes, 6);
}

/// The motor `m` at a bridge, held at the speed `w`.
fn held(w: f64, u: f64, driver: &str, motor: &str) -> String {
    format!(
        "components
           {supply}
           share = foundation.signal.sources.constant(c = {u});
           d = electronics.drivers.six_step_bridge({driver});
           m = electronics.motors.brushless(theta.value = {{1.5, 'rad'}}, w_rotor.value = {{{w}, 'rad/s'}}, {motor});
           drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
         end
         variables
           passed = {{value = {{0, 'N*m*s'}}, priority = priority.high}};
         end
         connections
           connect(s.p, d.p); connect(s.n, d.n, *);
           connect(share.y, d.u); connect(m.h, d.h); connect(d.a, m.s);
           connect(m.R, drive.R); connect(m.C, drive.C, *);
         end
         equations
           der(passed) == m.t_e;
         end",
        supply = supply(24.0)
    )
}

/// Torque of two windings in series at the share `u` of 24 V.
fn torque(w: f64, u: f64) -> f64 {
    2.0 * K * (u * 24.0 - 2.0 * K * w) / (2.0 * (R + SWITCH))
}

#[test]
fn torque_falls_in_a_straight_line_with_speed() {
    // With little inductance, the currents settle at once in each step. The open winding stays
    // without current as long as K w is less than 0.7 V above half of the voltage; the last
    // case brakes within this range.
    for (w, u) in
        [(50.0, 1.0), (200.0, 1.0), (400.0, 1.0), (100.0, 0.4), (-150.0, -0.7), (200.0, 0.3)]
    {
        let mut bench = quick(&held(w, u, "", "L_s = {1, 'uH'}"));
        let turn = 2.0 * PI / (PAIRS * f64::abs(w));
        // 1.5 rad are 86 degrees, close to the middle of a step.
        bench.to(turn);
        near(bench.value("m.t_e"), torque(w, u), 1e-3);
        let begin = bench.value("passed");
        bench.to(3.0 * turn);
        near((bench.value("passed") - begin) / (2.0 * turn), torque(w, u), 0.01);
        bench.audit(&["s", "drive"]);
    }
}

/// Mean torque without inductance, with the diodes of the open winding. The
/// potential of the star point follows from the sum of the currents.
fn torque_with_diodes(w: f64, u: f64) -> f64 {
    let count = 3600_u32;
    let torques = (0..count).map(|k| {
        let degrees = (f64::from(k) + 0.5) * 360.0 / f64::from(count);
        let shape = [0.0, 120.0, 240.0].map(|late| trapezoid(degrees - late));
        let high = [0.0, 120.0, 240.0].map(|late| {
            let x = (degrees - late).rem_euclid(360.0);
            i32::from(x > 30.0 && x < 210.0)
        });
        let currents = |star: f64| {
            [0, 1, 2].map(|k| {
                let inside = star + K * w * shape[k];
                match high[k] - high[(k + 1) % 3] {
                    1 => (24.0 * u - inside) / (R + SWITCH),
                    -1 => -inside / (R + SWITCH),
                    _ if inside > 24.7 => (24.7 - inside) / (R + 0.05),
                    _ if inside < -0.7 => (-0.7 - inside) / (R + 0.05),
                    _ => 0.0,
                }
            })
        };
        let (mut low, mut top) = (-100.0, 100.0);
        for _ in 0..60 {
            let middle = f64::midpoint(low, top);
            if currents(middle).iter().sum::<f64>() > 0.0 { low = middle } else { top = middle }
        }
        K * currents(low).iter().zip(shape).map(|(i, f)| i * f).sum::<f64>()
    });
    torques.sum::<f64>() / f64::from(count)
}

#[test]
fn beyond_its_voltage_the_open_winding_conducts() {
    for (w, u) in [(300.0, 0.3), (400.0, 0.3), (700.0, 1.0)] {
        let wanted = torque_with_diodes(w, u);
        assert!(wanted < 1.015 * torque(w, u), "the diodes should add to the braking torque");
        near(mean(&mut quick(&held(w, u, "", "L_s = {1, 'uH'}")), w), wanted, 3e-3);
    }
    near(torque_with_diodes(200.0, 1.0), torque(200.0, 1.0), 1e-9);
}

#[test]
fn a_brushless_motor_starts_and_runs_up() {
    let mut bench = quick(&format!(
        "components
           {}
           share = foundation.signal.sources.constant(c = 0.5);
           d = electronics.drivers.six_step_bridge;
           m = electronics.motors.brushless(J = {{2e-6, 'kg*m^2'}}, D = {{2e-6, 'N*m*s/rad'}});
         end
         connections
           connect(s.p, d.p); connect(s.n, d.n, *);
           connect(share.y, d.u); connect(m.h, d.h); connect(d.a, m.s);
           connect(m.C, *);
         end",
        supply(24.0)
    ));
    // At the end, the friction takes the torque.
    let slope = 4.0 * K * K / (2.0 * (R + SWITCH));
    let wanted = torque(0.0, 0.5) / (slope + 2e-6);
    bench.to(0.1);
    near(bench.value("m.w"), wanted, 0.01);
    let report = bench.audit(&["s"]);
    let motion = 1e-6 * bench.value("m.w").powi(2);
    assert!(report.account("m").unwrap().stored >= motion, "{report}");
}

/// Mean torque over an electrical turn after two turns.
fn mean(bench: &mut Bench, w: f64) -> f64 {
    let turn = 2.0 * PI / (PAIRS * w);
    let begin = bench.to(2.0 * turn).value("passed");
    (bench.to(3.0 * turn).value("passed") - begin) / turn
}

#[test]
fn pulses_and_averages_give_the_same_torque() {
    let averages = mean(&mut quick(&held(100.0, 0.5, "", "D = {0, 'N*m*s/rad'}")), 100.0);
    let mut pulses = quick(&held(
        100.0,
        0.5,
        "model = electronics.drivers.detail.pulses, f_pwm = {20, 'kHz'}",
        "D = {0, 'N*m*s/rad'}",
    ));
    let mean = mean(&mut pulses, 100.0);
    near(mean, averages, 0.01);
    pulses.audit(&["s", "drive"]);
    // The inductance makes the change of the windings slower, which costs torque.
    assert!(averages < torque(100.0, 0.5) && averages > 0.8 * torque(100.0, 0.5), "{averages}");
}

#[test]
fn without_enable_the_motor_turns_freely() {
    let sections = held(200.0, 1.0, "", "D = {0, 'N*m*s/rad'}")
        .replace(
            "d = electronics",
            "off = foundation.signal.sources.constant(c = 0); d = electronics",
        )
        .replace("connect(share.y, d.u);", "connect(share.y, d.u); connect(off.y, d.enable);");
    let mut bench = quick(&sections);
    // 8.3 V between two windings stay below the 24 V of the supply.
    bench.to(0.02).is("m.t_e", 0.0, 1e-5);
}
