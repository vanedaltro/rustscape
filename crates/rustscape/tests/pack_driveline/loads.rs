//! Fans, pumps and conveyors.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::near;

const RATED: f64 = 1450.0 * PI / 30.0;

#[test]
fn a_fan_slows_down_along_a_hyperbola() {
    let mut bench = Bench::new(
        "driveline",
        "components
            rotor = inertia(inertia = {0.05, 'kg*m^2'}, w.value = {200, 'rad/s'});
            fan = driveline.loads.fan(density = {0.9, 'kg/m^3'});
          end
          connections
            connect(rotor.J, fan.A);
          end",
    );
    // J w' = -c w^2 with c from 1.5 kW at 1450 rpm and three quarters of the density.
    let c = 0.75 * 1500.0 / RATED.powi(3);
    let speed = |t: f64| 200.0 / (1.0 + 200.0 * c * t / 0.05);
    for time in [0.1, 1.0, 5.0] {
        bench.to(time);
        near(bench.value("rotor.w"), speed(time), 1e-7);
        near(bench.value("fan.flow"), 1.2 * speed(time) / RATED, 1e-7);
    }
    let taken = 0.025 * (40_000.0 - speed(5.0).powi(2));
    account(&bench.audit(&[]), "fan", 0.0, taken);
}

fn pump(speed: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                pump = driveline.loads.pump;
              end
              connections
                connect(drive.R, pump.A); connect(drive.C, *);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_pump_runs_where_its_curve_meets_that_of_the_pipe() {
    let useful = 998.0 * 9.81 * 0.01 * 20.0;
    let mut bench = pump(RATED);
    bench.is("pump.flow", 0.01, 1e-12).is("pump.head", 20.0, 1e-9);
    near(bench.value("pump.t") * RATED, useful / 0.7, 1e-12);
    account(&bench.audit(&["drive"]), "pump", 0.0, useful / 0.7);

    // At 80 % of the speed, the crossing is found by halving the range. The pump has 25 m
    // without flow and 20 m at 10 l/s; the pipe needs 8 m and then 20 m.
    let n: f64 = 0.8;
    let (mut low, mut high) = (0.0_f64, 0.02_f64);
    for _ in 0..60 {
        let q = f64::midpoint(low, high);
        let of_pump = 25.0 * n * n - 5.0 * (q / 0.01).powi(2);
        let of_pipe = 8.0 + 12.0 * (q / 0.01).powi(2);
        if of_pump > of_pipe { low = q } else { high = q }
    }
    let mut bench = pump(n * RATED);
    near(bench.value("pump.flow"), low, 1e-6);
    near(bench.value("pump.head"), 8.0 + 12.0 * (low / 0.01).powi(2), 1e-6);
    // Similar points have the power of the third power of the speed.
    let power = useful / 0.7 * n.powi(3) * (0.4 + 0.6 * low / (n * 0.01));
    near(bench.value("pump.t") * n * RATED, power, 1e-6);
    assert!(bench.value("pump.heat") > 0.0);
    bench.audit(&["drive"]);

    // Below the root of 8/25 of the speed nothing arrives at the top.
    let mut bench = pump(0.56 * RATED);
    bench.is("pump.flow", 0.0, 0.0);
    near(bench.value("pump.t") * RATED, 0.4 * 0.56 * 0.56 * useful / 0.7, 1e-12);
    pump(0.58 * RATED).is("pump.flow", 0.01 * f64::sqrt((25.0 * 0.58 * 0.58 - 8.0) / 17.0), 1e-7);
    pump(-RATED).is("pump.flow", 0.0, 0.0);
}

#[test]
fn a_conveyor_fills_and_needs_the_force_of_its_masses() {
    let mut bench = Bench::new(
        "driveline",
        "components
            feed = foundation.signal.sources.constant(c = {30, 'kg/s'});
            drive = constant_angular_velocity(w0 = {10, 'rad/s'});
            belt = driveline.loads.conveyor;
          end
          connections
            connect(feed.y, belt.feed); connect(drive.R, belt.A); connect(drive.C, *);
          end",
    );
    let (v, rise) = (1.6, 8_f64.to_radians());
    for time in [10.0, 60.0] {
        let mass = 30.0 * 50.0 / v * (1.0 - f64::exp(-v * time / 50.0));
        bench.to(time);
        near(bench.value("belt.M"), mass, 1e-6);
        near(bench.value("belt.delivered"), mass * v / 50.0, 1e-6);
        let friction = 0.022 * 1.8 * 9.81 * (1250.0 + mass * rise.cos());
        let force = 30.0 * v + mass * 9.81 * rise.sin() + friction;
        near(bench.value("belt.t"), 0.16 * force, 1e-6);
        near(bench.value("belt.heat"), friction * v + 15.0 * v * v, 1e-6);
    }
    bench.audit(&["drive"]);
}

/// A belt that starts, runs with a changing feed and is left alone.
#[test]
fn a_conveyor_keeps_its_accounts_while_everything_changes() {
    let mut bench = Bench::new(
        "driveline",
        "components
            feed = foundation.signal.sources.time_table(t_table = {[0, 20, 40, 60], 's'}, y_table = {[0, 40, 40, 30], 'kg/s'});
            pull = foundation.signal.sources.step(after = {0, 'N*m'}, before = {500, 'N*m'}, t_step = {40, 's'});
            motor = torque;
            belt = driveline.loads.conveyor;
          end
          connections
            connect(feed.y, belt.feed); connect(pull.y, motor.S); connect(motor.R, belt.A);
            connect(motor.C, *);
          end",
    );
    bench.to(40.0);
    assert!(bench.value("belt.v") > 1.0);
    bench.to(200.0);
    // The gravel pushes the belt back, and what it loses in height is a gain for the belt.
    assert!(bench.value("belt.v") < 0.0);
    bench.audit(&["motor", "belt"]);
}
