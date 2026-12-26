//! Stepper motors: torque, steps, and steps that are lost.

use std::f64::consts::PI;

use crate::{bench, near, quick, supply};

/// The default motor.
const TEETH: f64 = 50.0;
const K: f64 = 0.19;
const R: f64 = 2.0;
const L: f64 = 3e-3;
/// Peak current, ripple and switches of the default driver.
const PEAK: f64 = 1.5;
const RIPPLE: f64 = 0.1;
const SWITCHES: f64 = 0.4;

#[test]
fn the_torque_follows_the_angle_of_the_currents() {
    let mut bench = bench(
        "components
           m = electronics.motors.stepper(w_rotor.value = {0.2, 'rad/s'}, i_a.value = {1.2, 'A'}, i_b.value = {0.5, 'A'});
           a = foundation.electrical.sources.dc_current(i0 = {1.2, 'A'});
           b = foundation.electrical.sources.dc_current(i0 = {0.5, 'A'});
           drive = constant_angular_velocity(w0 = {0.2, 'rad/s'});
         end
         connections
           connect(a.n, m.a_p); connect(b.n, m.b_p); connect(a.p, b.p, m.a_n, m.b_n, *);
           connect(m.R, drive.R); connect(m.C, drive.C, *);
         end",
    );
    let size = f64::hypot(1.2, 0.5);
    let direction = f64::atan2(0.5, 1.2);
    for step in 1..=20_u32 {
        let time = 0.05 * f64::from(step);
        let x = TEETH * 0.2 * time;
        let wanted = K * size * f64::sin(direction - x) - 0.015 * f64::sin(4.0 * x);
        bench.to(time).is("m.t_e", wanted, 1e-8);
    }
    let report = bench.audit(&["a", "b", "drive"]);
    let magnets = 0.015 * (1.0 - f64::cos(4.0 * 10.0)) / 200.0;
    let stored = report.account("m").unwrap().stored;
    assert!((stored - magnets).abs() < 1e-9, "{stored} J instead of {magnets} J");
}

#[test]
fn the_pull_out_torque_falls_with_speed() {
    // Sine waves of 12 V in step with the rotor, ahead of it by the angle `lead`. Torque
    // follows from the phasors of a synchronous machine.
    for w in [5.0, 20.0, 60.0] {
        let omega = TEETH * w;
        let impedance = f64::hypot(R, omega * L);
        let lag = f64::atan2(omega * L, R);
        for extra in [-0.6, 0.0, 0.3] {
            let lead = PI / 2.0 + lag + extra;
            let mut bench = bench(&format!(
                "components
                   m = electronics.motors.stepper(w_rotor.value = {{{w}, 'rad/s'}}, t_detent = {{0, 'N*m'}});
                   a = foundation.electrical.sources.ac_voltage(amp = {{12, 'V'}}, frequency = {{{f}, 'Hz'}}, shift = {{{a}, 'rad'}});
                   b = foundation.electrical.sources.ac_voltage(amp = {{12, 'V'}}, frequency = {{{f}, 'Hz'}}, shift = {{{lead}, 'rad'}});
                   drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
                 end
                 connections
                   connect(a.p, m.a_p); connect(b.p, m.b_p); connect(a.n, b.n, m.a_n, m.b_n, *);
                   connect(m.R, drive.R); connect(m.C, drive.C, *);
                 end",
                f = omega / (2.0 * PI),
                a = lead + PI / 2.0,
            ));
            bench.to(20.0 * L / R);
            let wanted = K * 12.0 / impedance * f64::cos(extra) - K * K * w * R / impedance.powi(2);
            bench.is("m.t_e", wanted, 1e-6);
            bench.audit(&["a", "b", "drive"]);
        }
    }
}

/// A motor at a driver with steps at the rate `rate` from 10 ms until `end`,
/// and a load.
fn stepping(rate: f64, end: f64, driver: &str, motor: &str, load: &str) -> String {
    format!(
        "components
           {supply}
           d = electronics.drivers.stepper_driver({driver});
           m = electronics.motors.stepper(J = {{5e-6, 'kg*m^2'}}, {motor});
           pulses = foundation.signal.sources.pulse_train(t_delay = {{10, 'ms'}}, t_period = {{{period}, 's'}}, t_width = {{{width}, 's'}});
           until = foundation.signal.sources.step(before = 1, after = 0, t_step = {{{end}, 's'}});
           gate = foundation.signal.arithmetic.multiply;
           {load}
         end
         connections
           connect(pulses.y, gate.u1); connect(until.y, gate.u2); connect(gate.y, d.step);
           connect(s.p, d.p); connect(s.n, d.n, *);
           connect(d.a_p, m.a_p); connect(d.a_n, m.a_n); connect(d.b_p, m.b_p); connect(d.b_n, m.b_n);
           connect(m.C, *);
         end",
        supply = supply(24.0),
        period = 1.0 / rate,
        width = 0.5 / rate,
    )
}

/// The rotor in degrees.
const DEGREES: f64 = 180.0 / PI;

#[test]
fn every_kind_of_step_has_its_size() {
    // 20 steps at 200 Hz, and time to come to rest. With two windings, the first position is
    // half a step away.
    for (driver, wanted) in [
        ("microsteps = 1", 21.0 * 1.8 - 0.9),
        ("microsteps = 1, two_phase = false", 20.0 * 1.8),
        ("microsteps = 2", 20.0 * 0.9),
        ("microsteps = 16", 20.0 * 1.8 / 16.0),
    ] {
        let end = 0.01 + 19.9 / 200.0;
        let mut bench = quick(&stepping(
            200.0,
            end,
            driver,
            "D = {2e-3, 'N*m*s/rad'}, t_detent = {0, 'N*m'}",
            "",
        ));
        bench.to(0.4);
        assert_eq!(bench.value("d.logic.count"), 20.0);
        let angle = bench.value("m.angle") * DEGREES;
        assert!((angle - wanted).abs() < 0.01, "{driver}: {angle} instead of {wanted} degrees");
        bench.audit(&["s"]);
    }
}

#[test]
fn a_motor_steps_backward_with_every_pulse() {
    let text = stepping(
        500.0,
        0.1099,
        "microsteps = 4",
        "D = {2e-3, 'N*m*s/rad'}",
        "back = foundation.signal.sources.constant(c = 0);",
    )
    .replace("connect(m.C, *);", "connect(m.C, *); connect(back.y, d.dir);");
    // The detent torque is zero at whole and half steps.
    let mut bench = quick(&text.replace("0.1099", "0.0899"));
    bench.to(0.3);
    assert_eq!(bench.value("d.logic.count"), -40.0);
    bench.is("m.angle", -10.0 * 1.8 / DEGREES, 1e-4);
}

#[test]
fn a_load_moves_the_rotor_back_by_the_right_angle() {
    // The control lets the current fall short by a share of its ripple.
    let current = PEAK / (1.0 + (R + SWITCHES) * RIPPLE / 24.0);
    let load = 0.6 * K * current;
    let mut bench = quick(
        &stepping(
            400.0,
            0.1099,
            "",
            "D = {2e-3, 'N*m*s/rad'}, t_detent = {0, 'N*m'}",
            &format!("weight = constant_torque(t0 = {{-{load}, 'N*m'}});"),
        )
        .replace("connect(m.C, *);", "connect(m.C, weight.C, *); connect(m.R, weight.R);"),
    );
    bench.to(0.5);
    let steps = bench.value("d.logic.count") / 16.0;
    let wanted = steps * 1.8 - f64::asin(0.6) / TEETH * DEGREES;
    let angle = bench.value("m.angle") * DEGREES;
    assert!((angle - wanted).abs() < 1e-3, "{angle} instead of {wanted}");
    bench.audit(&["s", "weight"]);
}

/// The error in whole steps after a push against the motor with the given share
/// of its largest torque, for 60 ms.
fn after_push(share: f64) -> f64 {
    let current = PEAK / (1.0 + (R + SWITCHES) * RIPPLE / 24.0);
    let load = share * K * current;
    let mut bench = quick(&stepping(
        1600.0,
        0.3,
        "",
        "D = {3e-3, 'N*m*s/rad'}, t_detent = {0, 'N*m'}",
        &format!(
            "push = foundation.signal.sources.pulse_train(high = {{-{load}, 'N*m'}}, t_delay = {{0.1, 's'}}, t_width = {{60, 'ms'}}, t_period = {{10, 's'}});
             weight = torque;"
        ),
    ).replace("connect(m.C, *);", "connect(m.C, weight.C, *); connect(m.R, weight.R); connect(push.y, weight.S);"));
    bench.to(0.6);
    let asked = bench.value("d.logic.count") / 16.0;
    assert!(asked > 28.0, "{asked}");
    let error = bench.value("m.angle") * DEGREES / 1.8 - asked;
    bench.audit(&["s", "weight"]);
    error
}

#[test]
fn too_much_load_loses_steps_for_good() {
    let good = after_push(0.6);
    assert!(good.abs() < 0.01, "{good} steps lost with a load that the motor can bear");
    let lost = after_push(1.3);
    let turns = (lost / 4.0).round();
    assert!(turns <= -1.0, "{lost}");
    assert!((lost - 4.0 * turns).abs() < 0.01, "{lost} is no multiple of four steps");
}

#[test]
fn a_rate_above_the_pull_out_curve_stalls_the_motor() {
    // At 6000 steps/s, or 188 rad/s, the rotor would have to jump to its speed, and the supply
    // builds up only 24 V/|2.4 Ohm + j 28 Ohm|, 0.85 A, against which the magnets induce 36 V.
    for (rate, follows) in [(100.0, true), (6000.0, false)] {
        let mut bench =
            quick(&stepping(rate, 0.2099, "microsteps = 1", "D = {2e-3, 'N*m*s/rad'}", ""));
        bench.to(0.35);
        let asked = (bench.value("d.logic.count") + 0.5) * 1.8;
        let angle = bench.value("m.angle") * DEGREES;
        assert_eq!((angle - asked).abs() < 0.9, follows, "{angle} of {asked} degrees");
    }
}

#[test]
fn pulses_keep_the_current_within_its_band() {
    let mut bench = quick(&stepping(
        1.0,
        0.001,
        "model = electronics.drivers.detail.pulses, microsteps = 1",
        "D = {2e-3, 'N*m*s/rad'}",
        "",
    ));
    bench.to(5e-3);
    let wanted = PEAK / f64::sqrt(2.0);
    let (mut least, mut most) = (f64::MAX, f64::MIN);
    for step in 0..400_u32 {
        bench.to(5e-3 + 2.5e-6 * f64::from(step));
        let current = bench.value("m.i_a");
        least = least.min(current);
        most = most.max(current);
    }
    assert!(most <= wanted + RIPPLE / 2.0 + 1e-4 && least >= wanted - RIPPLE / 2.0 - 1e-4);
    near(most - least, RIPPLE, 0.1);
    bench.audit(&["s"]);
}

#[test]
fn pulses_bring_back_a_current_that_is_too_large_at_the_start() {
    let text = stepping(
        1.0,
        0.001,
        "model = electronics.drivers.detail.pulses",
        "D = {2e-3, 'N*m*s/rad'}",
        "",
    );
    for (name, start, wanted) in
        [("i_a", 3.0, PEAK), ("i_a", -3.0, PEAK), ("i_b", 2.0, 0.0), ("i_b", -2.0, 0.0)]
    {
        let motor = format!("{name}.value = {{{start}, 'A'}}, J = ");
        let mut bench = quick(&text.replace("J = ", &motor));
        for step in 0..20_u32 {
            let current = bench.to(4e-3 + 1e-4 * f64::from(step)).value(&format!("m.{name}"));
            let error = (current - wanted).abs();
            assert!(error <= RIPPLE / 2.0 + 1e-3, "{name} from {start} A is {current} A");
        }
    }
}

#[test]
fn a_bridge_lets_the_current_run_freely_between_its_pulses() {
    // At rest, with a wanted current I, the supply V raises the current by the ripple in about
    // L ripple/(V - R I), and it falls through both low switches in L ripple/(R I).
    // The mean slopes over the band differ from these by less than a hundredth.
    let mut bench = quick(&stepping(
        1.0,
        0.001,
        "model = electronics.drivers.detail.pulses, microsteps = 1, two_phase = false",
        "D = {2e-3, 'N*m*s/rad'}",
        "",
    ));
    let drop = PEAK * (R + SWITCHES);
    let period = L * RIPPLE * (1.0 / (24.0 - drop) + 1.0 / drop);
    let (mut edges, mut last, mut first, mut end) = (0, 0.0, 0.0, 0.0);
    for step in 0..4000_u32 {
        let time = 5e-3 + 1e-6 * f64::from(step);
        let on = bench.to(time).value("d.logic.a1");
        if on > last && step > 0 {
            if edges == 0 {
                first = time;
            }
            end = time;
            edges += 1;
        }
        last = on;
        assert!(bench.value("d.logic.a2").abs() < 1e-12, "the supply is reversed at {time}");
    }
    assert!(edges > 5, "{edges}");
    near((end - first) / f64::from(edges - 1), period, 0.02);
}

#[test]
fn pulses_follow_the_pattern_of_the_averages() {
    // A pulse in every millisecond moves the wanted current by up to 0.15 A, which is more than
    // the ripple of 0.1 A. The currents stay within 1.5 ripple of it once they had
    // time to change, and the motor gets as far as with averages.
    let run = |model: &str| {
        let mut bench = quick(&stepping(
            1000.0,
            0.0495,
            &format!("model = electronics.drivers.detail.{model}"),
            "D = {2e-3, 'N*m*s/rad'}, t_detent = {0, 'N*m'}",
            "",
        ));
        for step in 0..39_u32 {
            bench.to(0.010_95 + 1e-3 * f64::from(step));
            let error = bench.value("m.i_a") - bench.value("d.logic.wanted.a");
            assert!(error.abs() <= 1.5 * RIPPLE + 1e-3, "{model}: {error} A");
        }
        assert_eq!(bench.to(0.06).value("d.logic.count"), 40.0);
        bench.audit(&["s"]);
        bench.value("m.angle") * DEGREES
    };
    let (pulses, averages) = (run("pulses"), run("averages"));
    // Half the ripple in one of the two windings turns the pattern by 1/30 rad.
    let allowed = 1.5 * RIPPLE / PEAK / TEETH * DEGREES;
    assert!((pulses - averages).abs() < allowed, "{pulses} and {averages} degrees");
}

#[test]
fn a_current_reaches_a_small_value_on_the_other_side_of_zero() {
    // A step of 1/256 comes four times in a millisecond, and the pattern stops after 256 + n steps, where winding a
    // should have -I_peak sin(90 deg n/256). A small current of the old direction still flows when that passes
    // -ripple/2. The bridge must drive the current across zero, and then keep it within half the ripple.
    for extra in [12.0, 16.0] {
        let mut bench = quick(&stepping(
            4000.0,
            0.01 + (255.75 + extra) / 4000.0,
            "model = electronics.drivers.detail.pulses, microsteps = 256",
            "D = {2e-3, 'N*m*s/rad'}",
            "",
        ));
        let wanted = -PEAK * f64::sin(PI / 2.0 * extra / 256.0);
        bench.to(0.1).is("d.logic.count", 256.0 + extra, 0.0);
        bench.is("d.logic.wanted.a", wanted, 1e-9);
        for step in 0..10_u32 {
            let current = bench.to(0.1 + 7e-4 * f64::from(step)).value("m.i_a");
            assert!((current - wanted).abs() < 0.51 * RIPPLE, "{current} A instead of {wanted} A");
        }
    }
}
