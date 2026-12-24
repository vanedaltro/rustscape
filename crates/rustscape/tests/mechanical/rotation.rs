//! Rotation: elements, sources, sensors, and mechanisms between rotation and
//! translation.

use crate::bench::{Bench, account, supplied};

const USED: &[&str] = &[
    "foundation.mechanical.rotational.*",
    "foundation.mechanical.sources.*",
    "foundation.mechanical.sensors.*",
    "foundation.mechanical.mechanisms.*",
];

#[test]
fn a_torque_speeds_an_inertia_up_against_a_damper() {
    let mut bench = Bench::new(
        USED,
        "components
            rotor = inertia(inertia = {0.2, 'kg*m^2'});
            bearing = damper(D = {0.5, 'N*m*s/rad'});
            push = constant_torque(t0 = {3, 'N*m'});
            meter = foundation.mechanical.sensors.torque;
            motion = rotational_motion(phi.value = {1, 'rad'});
            frame = reference;
          end
          connections
            connect(push.R, meter.R);
            connect(meter.C, rotor.I, bearing.R, motion.R);
            connect(push.C, bearing.C, motion.C, frame.W);
          end",
    );
    let (torque, d, j, t) = (3.0, 0.5, 0.2, 0.6);
    let decay = f64::exp(-d * t / j);
    let w = torque / d * (1.0 - decay);
    let turned = torque / d * (t - j / d * (1.0 - decay));
    bench.to(t).is("rotor.w", w, 1e-7).is("motion.W", w, 1e-7).is("motion.A", 1.0 + turned, 1e-7);
    bench.is("meter.T", torque, 1e-9);
    let report = bench.audit(&["push"]);
    let kinetic = j / 2.0 * w * w;
    supplied(&report, "push", torque * turned);
    account(&report, "rotor", kinetic, 0.0);
    account(&report, "bearing", 0.0, torque * turned - kinetic);
}

#[test]
fn an_inertia_swings_on_a_spring() {
    let mut bench = Bench::new(
        USED,
        "components
            rotor = inertia(inertia = {0.02, 'kg*m^2'}, w.value = {5, 'rad/s'});
            shaft = spring(spr_rate = {8, 'N*m/rad'});
            frame = reference;
          end
          connections
            connect(rotor.J, shaft.R);
            connect(shaft.C, frame.W);
          end",
    );
    let (sin, cos) = f64::sin_cos(20.0 * 0.4);
    bench.to(0.4).is("rotor.w", 5.0 * cos, 1e-5).is("shaft.phi", 0.25 * sin, 1e-6);
    let report = bench.audit(&[]);
    account(&report, "rotor", 0.25 * (cos * cos - 1.0), 0.0);
    account(&report, "shaft", 0.25 * sin * sin, 0.0);
}

#[test]
fn a_free_shaft_keeps_its_speed() {
    let mut bench = Bench::new(
        USED,
        "components
            rotor = inertia(w.value = {2, 'rad/s'});
            tip = free_end;
          end
          connections
            connect(rotor.J, tip.W);
          end",
    );
    bench.to(5.0).is("rotor.w", 2.0, 1e-12).is("tip.t", 0.0, 0.0);
}

#[test]
fn sources_follow_their_signals() {
    let mut bench = Bench::new(
        USED,
        "inputs
            effort = {0, 'N*m'};
            pace = {0, 'rad/s'};
          end
          components
            rotor = inertia(inertia = {0.5, 'kg*m^2'});
            push = foundation.mechanical.sources.torque;
            guide = angular_velocity;
            steady = constant_angular_velocity(w0 = {2, 'rad/s'});
            drag = damper(D = {3, 'N*m*s/rad'});
            frame = reference;
          end
          connections
            connect(effort, push.S);
            connect(pace, guide.S);
            connect(push.R, rotor.I);
            connect(guide.R, drag.R);
            connect(steady.R, drag.C);
            connect(push.C, guide.C, steady.C, frame.W);
          end",
    );
    bench.run.set_input_ramp("effort", 0.0, 2.0).unwrap();
    bench.run.set_input_ramp("pace", 2.0, 1.0).unwrap();
    bench.to(3.0).is("rotor.w", 18.0, 1e-7).is("drag.t", 9.0, 1e-9);
    let report = bench.audit(&["push", "guide", "steady"]);
    supplied(&report, "push", 0.25 * 18.0 * 18.0);
    // The integral of 3 t (2 + t), and what the other side takes back.
    supplied(&report, "guide", 27.0 + 27.0);
    supplied(&report, "steady", -27.0);
    account(&report, "drag", 0.0, 27.0);
}

#[test]
fn a_gear_box_multiplies_the_torque() {
    let mut bench = Bench::new(
        USED,
        "components
            gears = gear_box(ratio = 4);
            push = constant_torque(t0 = {0.5, 'N*m'});
            load = inertia(inertia = {0.1, 'kg*m^2'});
            frame = reference;
          end
          connections
            connect(push.R, gears.S);
            connect(push.C, frame.W);
            connect(gears.O, load.I);
          end",
    );
    bench.to(0.5).is("load.w", 10.0, 1e-7).is("gears.S.w", 40.0, 1e-7).is("gears.t_O", -2.0, 1e-9);
    let report = bench.audit(&["push"]);
    account(&report, "gears", 0.0, 0.0);
    account(&report, "load", 5.0, 0.0);
}

/// A shaft that lifts a weight.
#[test]
fn a_wheel_winds_up_a_weight() {
    for (reversed, sign) in [("false", 1.0), ("true", -1.0)] {
        let mut bench = Bench::new(
            USED,
            &format!(
                "components
                    winch = wheel_axle(radius = {{0.2, 'm'}}, reversed = {reversed});
                    push = constant_torque(t0 = {{{}, 'N*m'}});
                    rotor = inertia(inertia = {{0.04, 'kg*m^2'}});
                    load = foundation.mechanical.translational.weighted_mass(mass = {{1, 'kg'}});
                    frame = reference;
                  end
                  connections
                    connect(push.R, winch.A, rotor.I);
                    connect(push.C, frame.W);
                    connect(winch.P, load.M);
                  end",
                sign * 3.0
            ),
        );
        // The rotor weighs as much as 1 kg at the rim.
        let (a, t) = ((3.0 / 0.2 - 9.81) / 2.0, 0.9);
        bench.to(t).is("load.v", a * t, 1e-7).is("rotor.w", sign * a * t / 0.2, 1e-6);
        let report = bench.audit(&["push"]);
        account(&report, "winch", 0.0, 0.0);
        account(&report, "load", (a * t).powi(2) / 2.0 + 9.81 * a * t * t / 2.0, 0.0);
    }
}

/// The pinion runs along a rack that is itself moved.
#[test]
fn a_rack_and_pinion_adds_both_motions() {
    let mut bench = Bench::new(
        USED,
        "components
            gears = rack_pinion(radius = {0.1, 'm'});
            turn = constant_angular_velocity(w0 = {5, 'rad/s'});
            slide = constant_velocity(v0 = {2, 'm/s'});
            drag = foundation.mechanical.translational.damper(D = {10, 'N*s/m'});
            frame = reference;
            floor = foundation.mechanical.translational.reference;
          end
          connections
            connect(turn.R, gears.R);
            connect(turn.C, gears.C, frame.W);
            connect(slide.R, gears.G);
            connect(gears.P, drag.R);
            connect(slide.C, drag.C, floor.V);
          end",
    );
    // The drag takes 25 N at 2.5 m/s.
    bench.to(2.0).is("drag.v", 2.5, 1e-9).is("gears.t", 2.5, 1e-9);
    let report = bench.audit(&["turn", "slide"]);
    account(&report, "gears", 0.0, 0.0);
    account(&report, "drag", 0.0, 125.0);
    supplied(&report, "turn", 25.0);
    supplied(&report, "slide", 100.0);
}
