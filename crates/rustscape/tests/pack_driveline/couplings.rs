//! Universal joints, couplings, play, chains and flywheels.

use std::f64::consts::PI;

use crate::bench::{Bench, account, text};
use crate::near;

#[test]
fn a_universal_joint_follows_the_geometry_of_its_cross() {
    let bend = 35_f64.to_radians();
    let mut bench = Bench::new(
        "driveline",
        "components
            drive = constant_angular_velocity(w0 = {2, 'rad/s'});
            joint = driveline.couplings.universal_joint(bend = {35, 'deg'}, efficiency = 0.98);
            load = constant_torque(t0 = {-10, 'N*m'});
            angle = foundation.mechanical.sensors.rotational_motion;
          end
          connections
            connect(drive.R, joint.S); connect(joint.O, load.R, angle.R);
            connect(drive.C, load.C, angle.C, *);
          end",
    );
    for k in 1..=30_u32 {
        let time = 0.1 * f64::from(k);
        let turned = 2.0 * time;
        // The pins of the first fork point to (0, cos, sin). Those of the second one are at
        // right angles to them and to the shaft (cos bend, sin bend, 0).
        let second = f64::atan2(turned.sin(), turned.cos() * bend.cos());
        let measured = bench.to(time).value("angle.A");
        let error = (measured - second + PI).rem_euclid(2.0 * PI) - PI;
        assert!(error.abs() < 1e-7, "{measured} against {second} at {time} s");
        // The power that arrives is 98 % of what enters.
        let speed = bench.value("joint.O.w");
        near(bench.value("joint.t_S") * 2.0 * 0.98, 10.0 * speed, 1e-9);
    }
    // The extremes are 1/cos(bend) and cos(bend).
    bench.to(PI / 2.0 * 2.0);
    near(bench.value("joint.O.w"), 2.0 / bend.cos(), 1e-8);
    bench.to(PI * 1.25);
    near(bench.value("joint.O.w"), 2.0 * bend.cos(), 1e-8);
    bench.audit(&["drive", "load"]);
}

#[test]
fn a_flexible_coupling_swings_and_stiffens() {
    let mut bench = Bench::new(
        "driveline",
        "components
            a = inertia(inertia = {0.1, 'kg*m^2'}, w.value = {5, 'rad/s'});
            c = driveline.couplings.flexible_coupling;
            b = inertia(inertia = {0.3, 'kg*m^2'});
          end
          connections
            connect(a.J, c.R); connect(c.C, b.I);
          end",
    );
    // twist'' = -(1/0.1 + 1/0.3) (3000 twist + 3 twist')
    let mobility = 10.0 + 1.0 / 0.3;
    let (rate, decay): (f64, f64) = (mobility * 3000.0, mobility * 1.5);
    let ring = (rate - decay * decay).sqrt();
    let t = 0.05;
    let twist = 5.0 / ring * f64::exp(-decay * t) * f64::sin(ring * t);
    bench.to(t).is("c.twist", twist, 1e-9);
    bench.audit(&[]);

    let mut bench = Bench::new(
        "driveline",
        "components
            push = constant_torque(t0 = {130, 'N*m'});
            c = driveline.couplings.flexible_coupling(stiffening = {1e6, 'N*m/rad^3'});
          end
          connections
            connect(push.R, c.R); connect(push.C, c.C, *);
          end",
    );
    bench.to(1.0);
    let twist = bench.value("c.twist");
    near(3000.0 * twist + 1e6 * twist.powi(3), 130.0, 1e-7);
    bench.audit(&["push"]);
    let warnings = text(bench.run.warnings());
    assert!(warnings.contains("above torque_limit"), "{warnings}");
}

#[test]
fn play_is_crossed_freely() {
    let mut bench = Bench::new(
        "driveline",
        "components
            a = inertia(inertia = {0.1, 'kg*m^2'}, w.value = {1, 'rad/s'});
            c = driveline.couplings.backlash(play = {4, 'deg'}, damping = {0, 'N*m*s/rad'});
            b = inertia(inertia = {0.1, 'kg*m^2'});
          end
          connections
            connect(a.J, c.R); connect(c.C, b.I);
          end",
    );
    // Half of the play takes 34.9 ms. Without damping, equal wheels then exchange their
    // speeds, and the other one crosses the whole play.
    let first = 2.0 * PI / 180.0;
    bench.to(first - 1e-6).is("a.w", 1.0, 1e-9).is("b.w", 0.0, 1e-9);
    bench.to(first + 0.03).is("a.w", 0.0, 1e-6).is("b.w", 1.0, 1e-6);
    bench.audit(&[]);

    // With damping they end up together, and half of the energy is heat.
    let mut bench = Bench::new(
        "driveline",
        "components
            a = inertia(inertia = {0.1, 'kg*m^2'}, w.value = {1, 'rad/s'});
            c = driveline.couplings.backlash(play = {0, 'deg'}, damping = {20, 'N*m*s/rad'});
            b = inertia(inertia = {0.1, 'kg*m^2'});
          end
          connections
            connect(a.J, c.R); connect(c.C, b.I);
          end",
    );
    bench.to(30.0).is("a.w", 0.5, 1e-3).is("b.w", 0.5, 1e-3);
    let report = bench.audit(&[]);
    let heat = report.account("c").unwrap().dissipated;
    assert!((heat - 0.025).abs() < 1e-4, "{heat}");
}

/// A chain that a motor drives at 10 rad/s, or that its load pulls.
fn chain(load: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                drive = constant_angular_velocity(w0 = {{10, 'rad/s'}});
                chain = driveline.belts.chain;
                wheel = inertia(inertia = {{0.05, 'kg*m^2'}}, w.value = {{5, 'rad/s'}});
                load = constant_torque(t0 = {{{}, 'N*m'}});
              end
              connections
                connect(drive.R, chain.A); connect(chain.B, wheel.I); connect(wheel.J, load.R);
                connect(drive.C, load.C, *);
              end",
            -load
        ),
    );
    bench.to(3.0);
    bench
}

#[test]
fn a_chain_changes_its_tight_strand() {
    for load in [40.0, -40.0] {
        let mut bench = chain(load);
        bench.is("wheel.w", 5.0, 1e-6);
        // 38 teeth of 12.7 mm are the way of one turn.
        let force = load * 2.0 * PI / (38.0 * 12.7e-3);
        bench.is("chain.F", force, 1e-4);
        let x = f64::signum(load) * 5e-3 + force / 2e6;
        // While a strand becomes tight, it is a little softer than afterwards; the force
        // beyond that depth is stiffness times stretch.
        bench.is("chain.x", x, 1e-9);
        let needed = if load > 0.0 { 20.0 / 0.98 } else { -20.0 * 0.98 };
        bench.is("chain.t_A", needed, 1e-4);
        bench.audit(&["drive", "load"]);
    }
}

#[test]
fn a_flywheel_is_a_stack_of_rings() {
    let turning = |values: &str, speed: f64| {
        Bench::new(
            "driveline",
            &format!(
                "components
                    wheel = driveline.shafts.flywheel({values}, w.value = {{{speed}, 'rad/s'}});
                    drag = damper(D = {{0, 'N*m*s/rad'}});
                  end
                  connections
                    connect(wheel.J, drag.R); connect(drag.C, *);
                  end"
            ),
        )
    };
    let mut bench = turning("poisson = 0.3", 100.0);
    let rings = 10_000_u32;
    let step = 0.17 / f64::from(rings);
    let inertia: f64 = (0..rings)
        .map(|k| 2.0 * PI * (0.03 + (f64::from(k) + 0.5) * step).powi(3) * step * 7850.0 * 0.062)
        .sum();
    bench.to(1.0);
    near(bench.value("wheel.energy"), inertia * 5000.0, 1e-7);
    // A brake takes from the wheel what it no longer stores.
    let mut bench = Bench::new(
        "driveline",
        "components
            wheel = driveline.shafts.flywheel(w.value = {100, 'rad/s'});
            brake = damper(D = {1, 'N*m*s/rad'});
          end
          connections
            connect(wheel.J, brake.R); connect(brake.C, *);
          end",
    );
    bench.to(1.0);
    let share = f64::exp(-2.0 / inertia) - 1.0;
    account(&bench.audit(&[]), "wheel", inertia * 5000.0 * share, 0.0);
    // A thin ring has the stress density * speed^2, and a tiny hole doubles that of a disk
    // without one, (3 + poisson)/8 of it.
    let ring = 7850.0 * 20.0_f64.powi(2);
    let mut bench = turning("inner = {199.9, 'mm'}", 100.0);
    near(bench.to(0.1).value("wheel.stress"), ring, 1e-3);
    let mut bench = turning("inner = {0, 'mm'}", 100.0);
    near(bench.to(0.1).value("wheel.stress"), 3.3 / 8.0 * ring, 1e-12);
    let mut bench = turning("inner = {1e-3, 'mm'}", 100.0);
    near(bench.to(0.1).value("wheel.stress"), 3.3 / 4.0 * ring, 1e-9);
}

#[test]
fn a_flywheel_that_is_too_fast_stops_the_run() {
    let mut bench = Bench::new(
        "driveline",
        "components
            push = constant_torque(t0 = {1000, 'N*m'});
            wheel = driveline.shafts.flywheel;
          end
          connections
            connect(push.R, wheel.I); connect(push.C, *);
          end",
    );
    let errors = text(&bench.run.advance(100.0).unwrap_err());
    assert!(errors.contains("would burst"), "{errors}");
    // 400 MPa = 7850 w^2/4 (3.3 * 0.2^2 + 0.7 * 0.03^2)
    let limit = f64::sqrt(4.0 * 400e6 / 7850.0 / (3.3 * 0.04 + 0.7 * 0.0009));
    near(bench.value("wheel.w"), limit, 1e-3);
}

#[test]
fn a_joint_without_losses_passes_on_all_work() {
    let mut bench = Bench::new(
        "driveline",
        "components
            push = constant_torque(t0 = {5, 'N*m'});
            joint = driveline.couplings.universal_joint(efficiency = 1);
            wheel = inertia(inertia = {0.1, 'kg*m^2'});
          end
          connections
            connect(push.R, joint.S); connect(joint.O, wheel.I); connect(push.C, *);
          end",
    );
    bench.to(2.0);
    // Without losses, all work of the torque is in the wheel.
    let speed = (2.0 * 5.0 * bench.value("joint.angle") / 0.1).sqrt();
    near(bench.value("wheel.w"), speed, 1e-6);
    account(&bench.audit(&["push"]), "joint", 0.0, 0.0);
}

#[test]
fn a_joint_loses_its_share_from_either_side() {
    let mut bench = Bench::new(
        "driveline",
        "components
            pull = constant_torque(t0 = {-10, 'N*m'});
            joint = driveline.couplings.universal_joint(efficiency = 0.8);
            drive = constant_angular_velocity(w0 = {5, 'rad/s'});
          end
          connections
            connect(pull.R, joint.S); connect(joint.O, drive.R); connect(pull.C, drive.C, *);
          end",
    );
    // O drives: 80 % of its power arrives at S.
    for k in 1..=10 {
        bench.to(0.1 * f64::from(k));
        let arrives = 10.0 * bench.value("joint.w");
        near(bench.value("joint.t_O") * 5.0, arrives / 0.8, 1e-8);
        near(bench.value("joint.heat"), arrives * 0.25, 1e-8);
    }
    bench.audit(&["pull", "drive"]);
}
