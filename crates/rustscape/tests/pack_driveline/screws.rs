//! Worm gears, screws and harmonic drives: friction in every direction, locking,
//! and elasticity.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::near;

/// A worm gear whose worm turns at a speed, against a load torque at the wheel.
fn worm(gear: &str, speed: f64, load: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                gear = driveline.gears.worm_gear({gear});
                load = constant_torque(t0 = {{{}, 'N*m'}});
              end
              connections
                connect(drive.R, gear.S); connect(gear.O, load.R); connect(drive.C, load.C, *);
              end",
            -load
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_worm_gear_loses_what_the_textbook_says() {
    // Efficiencies from the forces between the teeth, as in books on machine elements:
    // (cos p - f tan a)/(cos p + f cot a) if the worm drives, and
    // (cos p - f cot a)/(cos p + f tan a) if the wheel does.
    let (a, p) = (15_f64.to_radians(), 20_f64.to_radians().cos());
    for f in [0.05, 0.1] {
        let forward = (p - f * a.tan()) / (p + f / a.tan());
        let backward = (p - f / a.tan()) / (p + f * a.tan());
        let gear = format!(
            "starts = 2, wheel_teeth = 40, lead_angle = {{15, 'deg'}}, friction = {f}, static_friction = 0.15"
        );
        for (speed, load) in [(100.0, 50.0), (-100.0, -50.0), (100.0, -50.0), (-100.0, 50.0)] {
            let mut bench = worm(&gear, speed, load);
            let torque = load / 20.0;
            let needed = if speed * load > 0.0 { torque / forward } else { torque * backward };
            bench.is("gear.t_S", needed, 1e-9).is("gear.O.w", speed / 20.0, 1e-9);
            let heat = (needed - torque) * speed;
            assert!(heat > 0.0);
            bench.is("gear.heat", heat, 1e-7);
            account(&bench.audit(&["drive", "load"]), "gear.teeth", 0.0, heat);
        }
    }
}

/// A worm with an inertia of its own and a torque, and a torque at the wheel.
fn free_worm(gear: &str, worm: f64, wheel: f64) -> Bench {
    Bench::new(
        "driveline",
        &format!(
            "components
                push = constant_torque(t0 = {{{worm}, 'N*m'}});
                rotor = inertia(inertia = {{0.01, 'kg*m^2'}});
                gear = driveline.gears.worm_gear({gear});
                pull = constant_torque(t0 = {{{wheel}, 'N*m'}});
              end
              connections
                connect(push.R, rotor.I); connect(rotor.J, gear.S); connect(gear.O, pull.R);
                connect(push.C, pull.C, *);
              end"
        ),
    )
}

#[test]
fn a_wheel_cannot_turn_a_worm_that_locks_itself() {
    for torque in [1e4, -1e4] {
        let mut bench = free_worm("", 0.0, torque);
        bench.to(5.0).is("rotor.w", 0.0, 0.0).is("gear.teeth.surface", 1.0, 0.0);
    }
    // With an angle of friction below 4.5 deg, the wheel turns it.
    let a = 4.5_f64.to_radians();
    let q = f64::atan(0.05 / 20_f64.to_radians().cos());
    let mut bench = free_worm("friction = 0.05, static_friction = 0.06", 0.0, 200.0);
    let torque = 200.0 / 40.0 * (a - q).tan() / a.tan();
    bench.to(1.0).is("rotor.w", torque / 0.01, 1e-5);
    bench.audit(&["pull"]);
}

#[test]
fn a_worm_starts_against_the_friction_at_rest() {
    // The wheel pulls back with 100 N*m. The worm holds between both torques.
    let a = 4.5_f64.to_radians();
    let q = f64::atan(0.12 / 20_f64.to_radians().cos());
    let up = 2.5 * (a + q).tan() / a.tan();
    let down = 2.5 * (a - q).tan() / a.tan();
    assert!(down < 0.0);
    for (torque, moves) in
        [(up * 0.999, 0.0), (up * 1.001, 1.0), (down * 0.999, 0.0), (down * 1.001, -1.0)]
    {
        let mut bench = free_worm("", torque, -100.0);
        bench.to(1.0);
        let speed = bench.value("rotor.w");
        assert!((speed == 0.0 && moves == 0.0) || speed * moves > 1.0, "{torque}: {speed}");
    }
}

/// The worm drives the wheel in both directions, however heavy it is.
#[test]
fn a_worm_speeds_up_a_heavy_wheel_in_both_directions() {
    let a = 4.5_f64.to_radians();
    let q = f64::atan(0.09 / 20_f64.to_radians().cos());
    for inertia in [1.0, 100.0] {
        for torque in [3.0, -3.0] {
            let mut bench = Bench::new(
                "driveline",
                &format!(
                    "components
                        push = constant_torque(t0 = {{{torque}, 'N*m'}});
                        rotor = inertia(inertia = {{5e-3, 'kg*m^2'}});
                        gear = driveline.gears.worm_gear;
                        wheel = inertia(inertia = {{{inertia}, 'kg*m^2'}}, w.priority = priority.low);
                      end
                      connections
                        connect(push.R, rotor.I); connect(rotor.J, gear.S); connect(gear.O, wheel.I);
                        connect(push.C, *);
                      end"
                ),
            );
            bench.to(1.0);
            let seen = 5e-3 + inertia / 1600.0 * (a + q).tan() / a.tan();
            near(bench.value("rotor.w"), torque / seen, 1e-7);
            bench.audit(&["push"]);
        }
    }
}

/// A worm that is pushed in the direction in which the load helps. A light wheel
/// follows its load and the friction holds it back. A heavy one follows too slowly:
/// the worm runs ahead and has to pull it along against the friction. The first
/// law of friction would then have the worm speed up in the wrong direction.
#[test]
fn a_worm_starts_in_the_direction_of_its_load_with_any_wheel() {
    let a = 4.5_f64.to_radians();
    let q = f64::atan(0.09 / 20_f64.to_radians().cos());
    let (own, load) = (5e-3, 100.0 / 40.0);
    for inertia in [0.1, 1.0, 7.0, 9.0, 40.0, 1000.0] {
        let behind = inertia / 1600.0;
        // The torque of the load at the worm is load + behind*rate; its share
        // tan(a + q)/tan(a) counts if it brakes the worm, tan(a - q)/tan(a) if it helps.
        let rate = |share: f64| (-3.0 - share * load) / (own + share * behind);
        let [ahead, helped] = [a + q, a - q].map(|angle| rate(angle.tan() / a.tan()));
        let consistent =
            |rate: f64, helps: bool| rate < 0.0 && (load + behind * rate > 0.0) == helps;
        let wanted = match (consistent(ahead, false), consistent(helped, true)) {
            (true, false) => ahead,
            (false, true) => helped,
            both => panic!("{inertia}: {both:?}"),
        };
        for sign in [1.0, -1.0] {
            let mut bench = Bench::new(
                "driveline",
                &format!(
                    "components
                        push = constant_torque(t0 = {{{}, 'N*m'}});
                        rotor = inertia(inertia = {{{own}, 'kg*m^2'}});
                        gear = driveline.gears.worm_gear;
                        wheel = inertia(inertia = {{{inertia}, 'kg*m^2'}}, w.priority = priority.low);
                        pull = constant_torque(t0 = {{{}, 'N*m'}});
                      end
                      connections
                        connect(push.R, rotor.I); connect(rotor.J, gear.S);
                        connect(gear.O, wheel.I, pull.R); connect(push.C, pull.C, *);
                      end",
                    -3.0 * sign,
                    -100.0 * sign
                ),
            );
            bench.to(1.0);
            near(bench.value("rotor.w"), wanted * sign, 1e-7);
            bench.audit(&["push", "pull"]);
        }
    }
}

/// A flywheel that drives a self-locking gear would jam it at once if everything
/// were rigid. A coupling lets it stop in a finite time.
#[test]
fn a_coupling_keeps_a_heavy_load_from_jamming_the_gear() {
    let mut bench = Bench::new(
        "driveline",
        "components
            stop = foundation.signal.sources.step(after = {0, 'N*m'}, before = {2, 'N*m'}, t_step = {1, 's'});
            motor = torque;
            rotor = inertia(inertia = {1e-3, 'kg*m^2'});
            gear = driveline.gears.worm_gear(bearing_drag = {1e-3, 'N*m*s/rad'});
            hub = inertia(inertia = {0.01, 'kg*m^2'}, w.priority = priority.low);
            coupling = driveline.couplings.flexible_coupling(torque_limit = {1e4, 'N*m'});
            load = inertia(inertia = {50, 'kg*m^2'});
          end
          connections
            connect(stop.y, motor.S); connect(motor.R, rotor.I); connect(rotor.J, gear.S);
            connect(gear.O, hub.I); connect(hub.J, coupling.R); connect(coupling.C, load.I);
            connect(motor.C, *);
          end",
    );
    bench.to(1.0);
    assert!(bench.value("load.w") > 0.5);
    bench.to(10.0).is("rotor.w", 0.0, 0.0);
    bench.audit(&["motor"]);
}

/// A screw that turns at a speed and pushes with a force.
fn screw(part: &str, speed: f64, force: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                screw = driveline.gears.{part};
                load = constant_force(f0 = {{{}, 'N'}});
              end
              connections
                connect(drive.R, screw.S); connect(screw.P, load.R); connect(drive.C, *);
                connect(load.C, *);
              end",
            -force
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_screw_needs_the_torques_of_the_textbook() {
    // With l as the lead, d the mean diameter and s = f/cos(flank angle), raising needs
    // F d/2 (l + pi s d)/(pi d - s l), and lowering F d/2 (pi s d - l)/(pi d + s l).
    let (l, d): (f64, f64) = (4e-3, 18e-3);
    let s = 0.12 / 15_f64.to_radians().cos();
    let raising = 5000.0 * d / 2.0 * (l + PI * s * d) / (PI * d - s * l);
    let lowering = 5000.0 * d / 2.0 * (PI * s * d - l) / (PI * d + s * l);
    let mut bench = screw("lead_screw", 20.0, 5000.0);
    bench.is("screw.t", raising, 1e-8).is("screw.v", 20.0 * l / (2.0 * PI), 1e-12);
    let heat = 20.0 * raising - 5000.0 * bench.value("screw.v");
    account(&bench.audit(&["drive", "load"]), "screw.thread", 0.0, heat);
    let mut bench = screw("lead_screw", -20.0, 5000.0);
    bench.is("screw.t", -lowering, 1e-8);
    bench.audit(&["drive", "load"]);

    // A ball screw with a lead of 5 mm gives its load back.
    let (l, d, s) = (5e-3, 20e-3, 0.005);
    let mut bench = screw("ball_screw", -20.0, 5000.0);
    let back = 5000.0 * d / 2.0 * (l - PI * s * d) / (PI * d + s * l);
    bench.is("screw.t", back, 1e-8);
    bench.audit(&["drive", "load"]);
}

/// A harmonic drive that a motor turns while the output turns at a fixed speed
/// or takes a torque.
fn harmonic(values: &str, speed: f64, output: &str) -> Bench {
    Bench::new(
        "driveline",
        &format!(
            "components
                motor = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                drive = driveline.gears.harmonic_drive({values});
                {output}
                angle = foundation.mechanical.sensors.rotational_motion;
              end
              connections
                connect(motor.R, drive.S); connect(drive.O, load.R, angle.R);
                connect(motor.C, load.C, angle.C, *);
              end"
        ),
    )
}

#[test]
fn a_harmonic_drive_passes_on_its_share_and_twists() {
    // The load pulls against the motion, or with it.
    for torque in [30.0, -30.0] {
        let load = format!("load = constant_torque(t0 = {{{torque}, 'N*m'}});");
        let mut bench = harmonic("error = {0, 'rad'}", 200.0, &load);
        bench.to(1.0).is("drive.O.w", -2.0, 1e-9);
        let teeth = if torque > 0.0 { 0.3 / 0.8 } else { -0.3 * 0.8 };
        bench.is("drive.t_S", teeth + 0.02 + 200.0 * 2e-5, 1e-9);
        let twist = bench.value("drive.twist");
        near(1.6e4 * twist + 9e8 * twist.powi(3), -torque, 1e-6);
        let stored = 1.6e4 * twist.powi(2) / 2.0 + 9e8 * twist.powi(4) / 4.0;
        let report = bench.audit(&["motor", "load"]);
        near(report.account("drive").unwrap().stored, stored, 1e-3);
    }
}

#[test]
fn the_error_of_a_harmonic_drive_comes_twice_in_each_turn() {
    let mut bench = harmonic("error = {1, 'mrad'}", 3.0, "load = torque;");
    for k in 1..=8 {
        let time = 0.17 * f64::from(k);
        let turned = 3.0 * time;
        let expected = -turned / 100.0 + 1e-3 * (2.0 * turned).sin();
        bench.to(time).is("angle.A", expected, 1e-9);
    }
    // The same error lets a loaded drive exchange energy with its spring.
    let load = "load = damper(D = {20, 'N*m*s/rad'});";
    let mut bench = harmonic("error = {1, 'mrad'}", 100.0, load);
    bench.to(1.0);
    bench.audit(&["motor"]);
}

/// The share of the power that arrives, and the one that a part shows as its efficiency.
fn shown(part: &str, load: &str, output: (&str, &str)) -> [f64; 2] {
    let (flow, speed) = output;
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "variables
                shown = 0;
              end
              components
                drive = constant_angular_velocity(w0 = {{20, 'rad/s'}});
                part = driveline.gears.{part};
                load = {load};
              end
              connections
                connect(drive.R, part.S); connect(part.{node}, load.R); connect(drive.C, *); connect(load.C, *);
              end
              equations
                shown == part.efficiency;
              end",
            node = speed.split('.').next().unwrap()
        ),
    );
    bench.to(1.0);
    let given = bench.value("drive.t") * 20.0;
    let arrives = bench.value(&format!("load.{flow}")) * bench.value(&format!("part.{speed}"));
    [(arrives / given).abs(), bench.value("shown")]
}

#[test]
fn the_efficiency_that_is_shown_is_that_of_the_power() {
    // The textbook gives the same from the forces between the teeth.
    let (a, p) = (4.5_f64.to_radians(), 20_f64.to_radians().cos());
    for f in [0.03, 0.09] {
        let part = format!("worm_gear(friction = {f})");
        let [arrives, shown] = shown(&part, "constant_torque(t0 = {-50, 'N*m'})", ("t", "O.w"));
        near(shown, (p - f * a.tan()) / (p + f / a.tan()), 1e-9);
        near(arrives, shown, 1e-9);
    }
    // And for a screw from its lead, its mean diameter and s = f/cos(flank angle).
    let (l, d) = (4e-3, 18e-3);
    for f in [0.05, 0.12] {
        let part = format!("lead_screw(friction = {f})");
        let [arrives, shown] = shown(&part, "constant_force(f0 = {-5, 'kN'})", ("f", "P.v"));
        let s = f / 15_f64.to_radians().cos();
        near(shown, l / (PI * d) * (PI * d - s * l) / (l + PI * s * d), 1e-9);
        near(arrives, shown, 1e-9);
    }
}
