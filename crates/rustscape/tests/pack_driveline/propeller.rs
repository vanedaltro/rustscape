//! The propeller: similarity, its curves, and the energy of the air.

use std::f64::consts::PI;

use crate::bench::Bench;
use crate::near;

/// A propeller at a speed of its shaft and one of what it pulls.
fn flying(turns: f64, speed: f64, wind: f64) -> Bench {
    flying_with("", turns, speed, wind)
}

fn flying_with(curves: &str, turns: f64, speed: f64, wind: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                air = foundation.signal.sources.constant(c = {{{wind}, 'm/s'}});
                shaft = constant_angular_velocity(w0 = {{{}, 'rad/s'}});
                blade = driveline.loads.propeller({curves});
                body = constant_velocity(v0 = {{{speed}, 'm/s'}});
              end
              connections
                connect(air.y, blade.wind); connect(shaft.R, blade.A); connect(blade.P, body.R);
                connect(shaft.C, *); connect(body.C, *);
              end",
            2.0 * PI * turns
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn twice_the_speed_gives_four_times_the_thrust_and_torque() {
    // An advance ratio of 0.35, between two points of the curves.
    let slow = flying(50.0, 0.35 * 50.0 * 0.254, 0.0);
    let fast = flying(100.0, 0.35 * 100.0 * 0.254, 0.0);
    near(slow.value("blade.J"), 0.35, 1e-12);
    near(fast.value("blade.J"), 0.35, 1e-12);
    near(fast.value("blade.F"), 4.0 * slow.value("blade.F"), 1e-12);
    near(fast.value("blade.t"), 4.0 * slow.value("blade.t"), 1e-12);
    // Thrust coefficient 0.074 and power coefficient 0.042 are the means of the points.
    near(slow.value("blade.F"), 0.074 * 1.225 * 2500.0 * 0.254_f64.powi(4), 1e-12);
    let power = 0.042 * 1.225 * 125_000.0 * 0.254_f64.powi(5);
    near(slow.value("blade.t") * 100.0 * PI, power, 1e-12);
}

#[test]
fn the_air_gets_what_the_body_does_not() {
    let mut bench = flying(80.0, 6.0, 2.0);
    // The wind counts for the advance ratio but takes no part in the work on the body.
    near(bench.value("blade.J"), 8.0 / (80.0 * 0.254), 1e-12);
    let rest = bench.value("blade.t") * 160.0 * PI - bench.value("blade.F") * 6.0;
    near(bench.value("blade.wake"), rest, 1e-9);
    let report = bench.audit(&["shaft", "body"]);
    near(report.account("blade").unwrap().dissipated, rest, 1e-6);
    // At rest it needs more than the power of an ideal disk, F^1.5/sqrt(2 density area).
    let still = flying(80.0, 0.0, 0.0);
    let thrust: f64 = still.value("blade.F");
    let ideal = thrust.powf(1.5) / f64::sqrt(2.0 * 1.225 * PI * 0.127 * 0.127);
    let share = ideal / still.value("blade.wake");
    assert!(share > 0.5 && share < 0.8, "{share}");
}

#[test]
fn a_propeller_can_stand_and_turn_backward() {
    flying(0.0, 5.0, 0.0).is("blade.F", 0.0, 0.0).is("blade.t", 0.0, 0.0);
    // Faster than the curves reach, it gives no thrust.
    flying(10.0, 30.0, 0.0).is("blade.F", 0.0, 0.0);
    let (back, ahead) = (flying(-50.0, 0.0, 0.0), flying(50.0, 0.0, 0.0));
    near(back.value("blade.F"), -ahead.value("blade.F"), 1e-12);
    near(back.value("blade.t"), -ahead.value("blade.t"), 1e-12);
}

/// Turning backward, it pulls its body backward along the same curves. With the
/// coefficients at rest, it would give more work than the shaft does.
#[test]
fn a_propeller_flies_backward_like_ahead() {
    for speed in [0.35 * 50.0 * 0.254, 5.0, 30.0] {
        let ahead = flying(50.0, speed, 0.0);
        let mut back = flying(-50.0, -speed, 0.0);
        back.is("blade.F", -ahead.value("blade.F"), 1e-12);
        back.is("blade.t", -ahead.value("blade.t"), 1e-12);
        assert!(back.value("blade.wake") > 0.0);
        back.audit(&["shaft", "body"]);
    }
}

/// Curves that end while there is still thrust: beyond them, the shaft gives at
/// least the power of the thrust.
#[test]
fn a_propeller_beyond_its_curves_creates_no_energy() {
    let curves = "advance = [0, 0.5], C_T = [0.1, 0.1], C_P = [0.06, 0.06]";
    let mut bench = flying_with(curves, 50.0, 50.0 * 0.254, 0.0);
    let thrust = 0.1 * 1.225 * 2500.0 * 0.254_f64.powi(4);
    near(bench.value("blade.F"), thrust, 1e-12);
    near(bench.value("blade.t") * 100.0 * PI, thrust * 50.0 * 0.254, 1e-12);
    bench.audit(&["shaft", "body"]);
}
