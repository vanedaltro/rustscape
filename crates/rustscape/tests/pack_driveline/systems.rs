//! The hoist with a worm gear and the arm of a drone.

use std::f64::consts::PI;

use crate::bench::{Bench, text};
use crate::near;

const PULL: f64 = 250.0 * 9.81;

/// Speed of the hoist at a share of the voltage, from the balance of its torques:
/// up against the friction, or down with the load that the friction holds back.
fn steady(share: f64) -> f64 {
    let a = 4.5_f64.to_radians();
    let q = f64::atan(0.09 / 20_f64.to_radians().cos());
    let radius = 0.083;
    let worm = if share > 0.0 {
        PULL * radius / 0.96 / 40.0 * (a + q).tan() / a.tan()
    } else {
        PULL * radius * 0.96 / 40.0 * (a - q).tan() / a.tan()
    };
    (180.0 * share - worm / 1.1) / 1.1 / 40.0 * radius
}

#[test]
fn a_hoist_lifts_holds_and_lowers() {
    let mut bench = Bench::new(
        "driveline",
        "components
            u = foundation.signal.sources.time_table(t_table = {[0, 0.5, 8, 8.5, 20, 20.5], 's'}, y_table = [0, 1, 1, 0, 0, -0.5]);
            hoist = driveline.systems.hoist;
          end
          connections
            connect(u.y, hoist.u);
          end",
    );
    near(bench.to(7.9).value("hoist.speed"), steady(1.0), 1e-3);
    // Without a voltage the worm stands, whatever the rope does.
    bench.to(10.0).is("hoist.gear.w", 0.0, 0.0);
    let height = bench.to(19.0).value("hoist.height");
    bench.to(20.0).is("hoist.height", height, 1e-5).is("hoist.speed", 0.0, 1e-4);
    bench.to(27.0);
    near(bench.value("hoist.speed"), steady(-0.5), 1e-3);
    assert!(steady(-0.5) < 0.0 && bench.value("hoist.height") < height - 0.5);
    bench.audit(&["hoist.motor.source"]);
}

/// Between two moments in steady lifting, the work at the worm is the weight times the
/// way and the heat.
#[test]
fn the_work_of_a_hoist_is_found_again() {
    let mut bench = Bench::new(
        "driveline",
        "components
            u = foundation.signal.sources.constant(c = 1);
            hoist = driveline.systems.hoist;
            work = foundation.signal.continuous.integrator;
            heat = foundation.signal.continuous.integrator;
          end
          connections
            connect(u.y, hoist.u); connect(hoist.work_in, work.u); connect(hoist.heat, heat.u);
          end",
    );
    let read = |bench: &Bench| ["work.y", "heat.y", "hoist.height"].map(|name| bench.value(name));
    bench.to(9.0);
    let before = read(&bench);
    bench.to(12.0);
    let after = read(&bench);
    let [work, heat, height] = std::array::from_fn(|k| after[k] - before[k]);
    near(work, heat + PULL * height, 2e-3);
}

#[test]
fn an_arm_keeps_its_angle_with_the_thrust_that_it_needs() {
    for degrees in [0.0, 30.0, -20.0] {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    wanted = foundation.signal.sources.constant(c = {{{degrees}, 'deg'}});
                    arm = driveline.systems.drone_arm;
                  end
                  connections
                    connect(wanted.y, arm.wanted);
                  end"
            ),
        );
        bench.to(30.0).is("arm.angle", degrees * PI / 180.0, 1e-6);
        // The weight of the load and half of that of the arm, at right angles to it.
        let thrust = 0.175 * 9.81 * degrees.to_radians().cos();
        near(bench.value("arm.thrust"), thrust, 1e-6);
        let turns = f64::sqrt(thrust / (0.11 * 1.225 * 0.254_f64.powi(4)));
        let current = 0.045 * 1.225 * turns.powi(2) * 0.254_f64.powi(5) / (2.0 * PI) / 0.0106;
        let volts = 0.1 * current + 0.0106 * 2.0 * PI * turns;
        near(bench.value("arm.power"), volts * current, 1e-5);
        bench.audit(&["arm.motor.source"]);
    }
}

#[test]
fn an_arm_that_falls_over_the_top_gives_a_warning() {
    for (degrees, falls) in [(45.0, false), (80.0, false), (89.0, false), (95.0, true)] {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    wanted = foundation.signal.sources.constant(c = {{{degrees}, 'deg'}});
                    arm = driveline.systems.drone_arm;
                  end
                  connections
                    connect(wanted.y, arm.wanted);
                  end"
            ),
        );
        bench.to(20.0);
        let warnings = text(bench.run.warnings());
        assert_eq!(warnings.contains("fallen over the top"), falls, "{degrees}: {warnings}");
        assert_eq!(warnings.contains("only pushes upward"), falls, "{degrees}: {warnings}");
        if !falls {
            // The thrust falls with the cosine, so 89 degrees need a hundredth of a newton.
            let thrust = 0.175 * 9.81 * f64::cos(degrees * PI / 180.0);
            near(bench.value("arm.thrust"), thrust, 1e-3);
            bench.is("arm.angle", degrees * PI / 180.0, 1e-4);
        }
    }
}

#[test]
fn an_arm_comes_down_from_a_steep_angle_and_carries_more() {
    for (part, degrees) in [("start = {80, 'deg'}", 0.0), ("load = {400, 'g'}", 75.0)] {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    wanted = foundation.signal.sources.constant(c = {{{degrees}, 'deg'}});
                    arm = driveline.systems.drone_arm({part});
                  end
                  connections
                    connect(wanted.y, arm.wanted);
                  end"
            ),
        );
        bench.to(20.0).is("arm.angle", degrees * PI / 180.0, 1e-4);
        assert!(bench.run.warnings().is_empty(), "{part}: {}", text(bench.run.warnings()));
        bench.audit(&["arm.motor.source"]);
    }
}

#[test]
fn arms_of_every_size_answer_alike() {
    // The gain follows the inertia of the arm, so a long or a heavily loaded arm does not fall over the top.
    for part in [
        "len = {1.5, 'm'}",
        "len = {0.2, 'm'}",
        "load = {600, 'g'}",
        "len = {1, 'm'}, load = {1.2, 'kg'}, diameter = {350, 'mm'}",
    ] {
        let mut bench = Bench::new("driveline", &asked(part, 80.0));
        bench.to(12.0).is("arm.angle", 80.0 * PI / 180.0, 1e-3);
        assert!(bench.run.warnings().is_empty(), "{part}: {}", text(bench.run.warnings()));
    }
}

#[test]
fn a_propeller_that_is_too_weak_for_the_arm_is_named() {
    // At rest it gives C_T rho n^2 D^4, with C_T = 0.11 and the speed n at which 11.1 V are used up:
    // 11.1 V = K w + R C_P rho n^2 D^5/(2 pi K), with w = 2 pi n.
    let (k, ohms, density, size) = (0.0106, 0.1, 1.225, 0.127_f64);
    let a = ohms * 0.045 * density * size.powi(5) / (2.0 * PI * k);
    let b = 2.0 * PI * k;
    let n = (f64::sqrt(b * b + 4.0 * a * 11.1) - b) / (2.0 * a);
    let most = 0.11 * density * n * n * size.powi(4);
    let highest = -f64::acos(most / (0.175 * 9.81)) * 180.0 / PI;
    assert!(highest > -80.0 && highest < -20.0, "{highest}");
    for (degrees, weak) in [(highest - 1.0, false), (highest + 1.0, true)] {
        let mut bench = Bench::new("driveline", &asked("diameter = {127, 'mm'}", degrees));
        bench.to(0.1);
        let warnings = text(bench.run.warnings());
        assert_eq!(
            warnings.contains("propeller cannot lift the arm"),
            weak,
            "{degrees}: {warnings}"
        );
    }
}

/// An arm that shall go to an angle in degrees.
fn asked(part: &str, degrees: f64) -> String {
    format!(
        "components
            wanted = foundation.signal.sources.constant(c = {{{degrees}, 'deg'}});
            arm = driveline.systems.drone_arm({part});
          end
          connections
            connect(wanted.y, arm.wanted);
          end"
    )
}
