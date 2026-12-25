//! Clutches that close by a wedge, by speed, or by teeth.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::near;

#[test]
fn a_cone_clutch_adds_up_the_friction_of_its_rings() {
    // The pressure F/(pi (Ro^2 - Ri^2)) acts on each ring between the radii, seen along
    // the axis; the surface of the cone is larger by 1/sin(half angle).
    let (outer, inner, force, rings) = (0.11, 0.09, 1000.0, 20_000_u32);
    let step = (outer - inner) / f64::from(rings);
    let pressure = force / (PI * (outer * outer - inner * inner));
    let arm: f64 = (0..rings)
        .map(|k| {
            let r = inner + (f64::from(k) + 0.5) * step;
            pressure * 2.0 * PI * r * r * step / 12.5_f64.to_radians().sin()
        })
        .sum();
    let mut bench = Bench::new(
        "driveline",
        "components
            press = foundation.signal.sources.constant(c = {1000, 'N'});
            a = inertia(inertia = {1, 'kg*m^2'}, w.value = {300, 'rad/s'});
            clutch = driveline.clutches.cone_clutch;
            b = inertia(inertia = {1, 'kg*m^2'});
          end
          connections
            connect(press.y, clutch.F); connect(a.J, clutch.R); connect(clutch.C, b.I);
          end",
    );
    bench.to(0.5);
    near(bench.value("clutch.t"), 0.3 * arm, 1e-8);
    near(bench.value("b.w"), 0.5 * 0.3 * arm, 1e-7);
    bench.to(3.0).is("a.w", 150.0, 1e-6).is("b.w", 150.0, 1e-6);
    account(&bench.audit(&[]), "clutch", 0.0, 22_500.0);
}

#[test]
fn a_centrifugal_clutch_passes_on_nothing_below_its_speed() {
    let slipping = |speed: f64| {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                    clutch = driveline.clutches.centrifugal_clutch;
                    slow = constant_angular_velocity(w0 = {{10, 'rad/s'}});
                  end
                  connections
                    connect(drive.R, clutch.R); connect(clutch.C, slow.R); connect(drive.C, slow.C, *);
                  end"
            ),
        );
        bench.to(1.0);
        bench
    };
    slipping(261.0).is("clutch.t", 0.0, 0.0);
    // Two shoes of 0.1 kg at 30 mm, less the force of the springs, which is as large as
    // the centrifugal force at 2500 rpm.
    let springs = 0.1 * 0.03 * (2500.0 * PI / 30.0).powi(2);
    let torque = 2.0 * (0.1 * 0.03 * 160_000.0 - springs) * 0.3 * 0.04;
    let mut bench = slipping(400.0);
    bench.is("clutch.t", torque, 1e-9);
    account(&bench.audit(&["drive", "slow"]), "clutch", 0.0, torque * 390.0);
}

/// A shaft at 50 rad/s and a flywheel behind a dog clutch that is asked to close
/// between two times, with a torque on the flywheel.
fn dogs(start: f64, angle: f64, close: f64, open: f64, torque: f64) -> Bench {
    Bench::new(
        "driveline",
        &format!(
            "components
                on = foundation.signal.sources.pulse_train(t_delay = {{{close}, 's'}}, t_width = {{{}, 's'}}, t_period = {{100, 's'}});
                shaft = constant_angular_velocity(w0 = {{50, 'rad/s'}});
                clutch = driveline.clutches.dog_clutch(angle.value = {{{angle}, 'rad'}});
                wheel = inertia(inertia = {{0.2, 'kg*m^2'}}, w.value = {{{start}, 'rad/s'}});
                load = constant_torque(t0 = {{{torque}, 'N*m'}});
              end
              connections
                connect(on.y, clutch.u); connect(shaft.R, clutch.R); connect(clutch.C, wheel.I);
                connect(wheel.J, load.R); connect(shaft.C, load.C, *);
              end",
            open - close
        ),
    )
}

#[test]
fn a_dog_clutch_waits_for_a_gap() {
    // The teeth start in the middle between two gaps, 30 deg from the next one, and move
    // by 1 rad/s relative to each other. They enter 2 deg before the middle of the gap.
    let mut bench = dogs(49.0, PI / 6.0, 0.1, 50.0, 0.0);
    let enters = 28.0 * PI / 180.0;
    bench.to(enters - 1e-4).is("clutch.teeth", 0.0, 0.0).is("clutch.t", 0.0, 0.0);
    bench.to(enters + 1e-4).is("clutch.teeth", 1.0, 0.0).is("clutch.t", 0.0, 0.0);
    // 4 deg later the flanks meet and turn the wheel faster.
    let meets = enters + 4.0 * PI / 180.0;
    bench.to(meets - 1e-4).is("wheel.w", 49.0, 1e-9).to(meets + 0.01);
    assert!(bench.value("wheel.w") > 50.0 - 1e-6);
    bench.to(2.0);
    bench.audit(&["shaft"]);

    // Tooth before tooth at the same speed, they never enter.
    let mut bench = dogs(50.0, PI / 6.0, 0.1, 50.0, 0.0);
    bench.to(5.0).is("clutch.teeth", 0.0, 0.0);
    // Nor do they with too much slip.
    let mut bench = dogs(20.0, 0.0, 0.1, 50.0, 0.0);
    bench.to(5.0).is("clutch.teeth", 0.0, 0.0).is("wheel.w", 20.0, 1e-9);
}

#[test]
fn a_loaded_dog_clutch_cannot_be_pulled_apart() {
    for (torque, opens) in [(-15.0, true), (-25.0, false)] {
        let mut bench = dogs(50.0, 0.0, 0.0, 2.0, torque);
        bench.to(1.99).is("clutch.t", -torque, 1e-3);
        // At rest, the flank gives way by the torque over its stiffness.
        let depth = -torque / 5e4;
        bench.is("clutch.angle", 2.0 * PI / 180.0 + depth, 1e-7);
        bench.to(3.0).is("clutch.teeth", if opens { 0.0 } else { 1.0 }, 0.0);
        let speed = if opens { 50.0 + torque / 0.2 } else { 50.0 };
        bench.is("wheel.w", speed, 1e-3);
    }
}
