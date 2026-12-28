//! The winch: layers of rope, its stretch, slack and energy.

use std::f64::consts::PI;

use crate::bench::{Bench, account, text};
use crate::near;

/// A winch that turns at a speed and lifts 100 kg.
fn lifting(values: &str, speed: f64) -> Bench {
    Bench::new(
        "driveline",
        &format!(
            "components
                drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                winch = driveline.loads.winch({values});
                load = foundation.mechanical.translational.weighted_mass(mass = {{100, 'kg'}});
              end
              connections
                connect(drive.R, winch.A); connect(winch.P, load.M); connect(drive.C, *);
              end"
        ),
    )
}

#[test]
fn a_rope_lies_in_layers() {
    // Four turns fit into a layer. From 1 to 11.5 turns, the rope lies on the radii
    // 83, 89 and 95 mm. The middle of the climb between two layers is a quarter of a turn before the
    // full layer, so a layer changes there on average.
    let mut bench = lifting("turns = 4, angle.value = {1, 'rev'}, len.value = {20, 'm'}", 1.0);
    bench.to(21.0 * PI);
    let rope = 2.0 * PI * (2.75 * 0.083 + 4.0 * 0.089 + 3.75 * 0.095);
    let left = bench.value("winch.len");
    // The rope is wound up under tension, so it is shorter without it.
    let strain = 981.0 / 1.4e6;
    near(20.0 - left, rope / (1.0 + strain), 1e-4);
    // Around the middle of a layer the load rises with radius * speed.
    near(bench.value("winch.F"), 981.0, 1e-2);
    near(bench.value("winch.t"), 0.095 * bench.value("winch.F") / 0.96, 1e-6);
    bench.audit(&["drive"]);
}

#[test]
fn a_rope_stretches_and_swings() {
    // The drum stands, and 100 kg fall into 10 m of rope: k = 1.4e5 N/m.
    let mut bench = lifting("damping_time = {0, 's'}", 0.0);
    let (k, m): (f64, f64) = (1.4e5, 100.0);
    let rate = (k / m).sqrt();
    let t = 0.7 / rate;
    bench.to(t).is("winch.x", 981.0 / k * (1.0 - f64::cos(0.7)), 1e-9);
    let x = bench.value("winch.x");
    account(&bench.audit(&[]), "winch", k * x * x / 2.0, 0.0);
    bench.to(10.0);
    bench.audit(&[]);
    // With damping it comes to rest.
    let mut bench = lifting("damping_time = {20, 'ms'}", 0.0);
    bench.to(10.0).is("winch.x", 981.0 / k, 1e-9);
    // What it lost is half of the work of the weight.
    account(&bench.audit(&[]), "winch", 981.0 * 981.0 / k / 2.0, 981.0 * 981.0 / k / 2.0);
}

#[test]
fn a_rope_does_not_push() {
    let mut bench = Bench::new(
        "driveline",
        "components
            turn = foundation.signal.sources.sine(amp = {1, 'rad/s'}, frequency = {0.1, 'Hz'}, shift = {180, 'deg'});
            drive = angular_velocity;
            winch = driveline.loads.winch;
          end
          connections
            connect(turn.y, drive.S); connect(drive.R, winch.A); connect(drive.C, *); connect(winch.P, *);
          end",
    );
    // The end is fixed. The drum gives rope for 5 s and then takes it back.
    bench.to(5.0).is("winch.F", 0.0, 0.0);
    let given = 0.083 * 2.0 / (0.2 * PI);
    near(bench.value("winch.x"), -given, 1e-6);
    bench.to(9.9).is("winch.F", 0.0, 0.0);
}

#[test]
fn a_slack_rope_does_not_pull() {
    // The end moves away at 1 m/s and the rope is 2 mm slack. Its damping must wait, too.
    let mut bench = Bench::new(
        "driveline",
        "components
            winch = driveline.loads.winch(x.value = {-2, 'mm'});
            away = foundation.mechanical.sources.constant_velocity(v0 = {1, 'm/s'});
          end
          connections
            connect(winch.A, *); connect(away.C, winch.P); connect(away.R, *);
          end",
    );
    let v = bench.to(1.9e-3).value("winch.v");
    near(v, -1.0, 1e-9);
    bench.is("winch.F", 0.0, 0.0);
    // Tight by 1 mm, it pulls with 1.4e5 N/m * (1 mm + 3 ms * 1 m/s).
    bench.to(3e-3).is("winch.F", 560.0, 0.1);
}

#[test]
fn a_rope_has_two_ends() {
    let mut bench = lifting("", -1.0);
    let errors = text(&bench.run.advance(30.0).unwrap_err());
    assert!(errors.contains("all of the rope has left the drum"), "{errors}");
    near(bench.run.time(), 6.0 * PI, 1e-3);
    let mut bench = lifting("len.value = {1, 'm'}", 1.0);
    let errors = text(&bench.run.advance(30.0).unwrap_err());
    assert!(errors.contains("the end of the rope has arrived"), "{errors}");
}
