//! The domains with positions and angles.

use std::sync::Arc;

use crate::bench::{Bench, account, supplied};

const LINE: &[&str] = &["foundation.translational.*"];
const SHAFT: &[&str] = &["foundation.rotational.*"];

/// Integrates the speed at every connection and compares it with the change of
/// the position there.
#[track_caller]
fn check_connections(bench: &mut Bench, [position, speed]: [&str; 2], count: usize, until: f64) {
    let model = bench.run.model();
    let names: Vec<String> =
        (0..model.symbol_count()).map(|k| model.name(model.symbol_at(k))).collect();
    let place = |name: &str| names.iter().position(|other| other == name).unwrap();
    // Connections have three parts in their names, such as `body.R.x`.
    let ending = format!(".{position}");
    let points: Vec<(usize, usize)> = names
        .iter()
        .filter_map(|name| name.strip_suffix(&ending).filter(|point| point.contains('.')))
        .map(|point| (place(&format!("{point}.{position}")), place(&format!("{point}.{speed}"))))
        .collect();
    assert_eq!(points.len(), count);
    let own = points.clone();
    bench.run.set_tally(
        points.len(),
        Arc::new(move |samples, totals| {
            for sample in samples {
                for ((_, speed), total) in own.iter().zip(totals.iter_mut()) {
                    *total += sample.weight * sample.values[*speed];
                }
            }
        }),
    );
    bench.to(0.0);
    let start: Vec<f64> = points.iter().map(|(x, _)| bench.value(&names[*x])).collect();
    bench.to(until);
    for (((x, _), start), way) in points.iter().zip(start).zip(bench.run.totals()) {
        let moved = bench.value(&names[*x]) - start;
        assert!((moved - way).abs() < 1e-6, "{}: {moved} and {way}", names[*x]);
    }
}

const CHAIN: &str = "components
    frame = world;
    first = spring(spr_rate = {100, 'N/m'}, free_length = {0.5, 'm'});
    a = mass;
    long = spacer(length.value = {0.2, 'm'});
    second = spring(spr_rate = {50, 'N/m'}, free_length = {0.3, 'm'});
    b = mass(v.value = {1, 'm/s'});
    brake = damper(D = {2, 'N*s/m'});
    start_a = initial_length(length.value = {0.6, 'm'});
    start_b = initial_length(length.value = {1.1, 'm'});
  end
  connections
    connect(frame.R, first.B, start_a.B, start_b.B, brake.B);
    connect(first.F, a.R, long.B, start_a.F, brake.F);
    connect(long.F, second.B);
    connect(second.F, b.R, start_b.F);
  end";

#[test]
fn velocity_is_the_rate_of_position_at_every_connection() {
    // The point at the frame does not move and has no unknowns of its own.
    let mut bench = Bench::new(LINE, CHAIN);
    bench.to(0.0).is("long.F.x", 0.8, 1e-9).is("second.length", 0.3, 1e-9);
    check_connections(&mut Bench::new(LINE, CHAIN), ["x", "v"], 4, 2.0);

    let shafts = "components
        frame = world;
        shaft = spring(spr_rate = {20, 'N*m/rad'});
        a = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {3, 'rad/s'});
        flange = spacer(theta_rel.value = {90, 'deg'});
        b = inertia(inertia = {0.1, 'kg*m^2'});
        start = initial_angle(theta_rel.value = {0.4, 'rad'});
        bearing = damper(D = {0.1, 'N*m*s/rad'});
      end
      connections
        connect(frame.R, shaft.B, start.B, bearing.B);
        connect(shaft.F, a.B, start.F);
        connect(a.F, flange.B, bearing.F);
        connect(flange.F, b.B);
      end";
    check_connections(&mut Bench::new(SHAFT, shafts), ["theta", "w"], 3, 2.0);
}

#[test]
fn energy_is_known_although_positions_belong_to_the_connections() {
    let mut bench = Bench::new(LINE, CHAIN);
    bench.to(1.3);
    let report = bench.audit(&[]);
    let elastic = |bench: &Bench, name: &str, k: f64, free: f64| {
        k / 2.0 * (bench.value(&format!("{name}.length")) - free).powi(2)
    };
    let first = elastic(&bench, "first", 100.0, 0.5) - 0.5;
    account(&report, "first", first, 0.0);
    let second = elastic(&bench, "second", 50.0, 0.3);
    account(&report, "second", second, 0.0);
    let [a, b] = ["a.v", "b.v"].map(|name| bench.value(name).powi(2) / 2.0);
    account(&report, "a", a, 0.0);
    account(&report, "b", b - 0.5, 0.0);
    account(&report, "brake", 0.0, 1.0 - first - second - 0.5 - a - b);
}

#[test]
fn gravity_acts_along_the_rail() {
    let mut bench = Bench::new(
        LINE,
        "components
            body = mass(mass = {2, 'kg'}, v.value = {4, 'm/s'}, x = {value = {1, 'm'}, priority = priority.high});
            slope = properties(beta = {30, 'deg'}, gravity = {10, 'm/s^2'});
            motion = sensors.motion;
            frame = world;
          end
          connections
            connect(body.R, slope.R, motion.F);
            connect(motion.B, frame.R);
          end",
    );
    let t = 0.6;
    let (v, x) = (4.0 - 5.0 * t, 1.0 + 4.0 * t - 2.5 * t * t);
    bench.to(t).is("motion.V", v, 1e-8).is("motion.P", x, 1e-8).is("body.f_acc", -10.0, 1e-9);
}

#[test]
fn a_spring_carries_a_weight() {
    let mut bench = Bench::new(
        LINE,
        "components
            body = mass(mass = {2, 'kg'});
            slope = properties(beta = {90, 'deg'}, gravity = {10, 'm/s^2'});
            rest = spring(spr_rate = {200, 'N/m'}, free_length = {1, 'm'}, length = {value = {1, 'm'},
              priority = priority.high});
            meter = sensors.force;
            frame = world;
          end
          connections
            connect(frame.R, rest.B);
            connect(rest.F, meter.B);
            connect(meter.F, body.R, slope.R);
          end",
    );
    // It swings by 0.1 m about the place where the spring holds 20 N.
    let (sin, cos) = f64::sin_cos(10.0 * 0.5);
    bench.to(0.5).is("body.x", 0.9 + 0.1 * cos, 1e-6).is("meter.S", 20.0 - 20.0 * cos, 1e-4);
    let report = bench.audit(&[]);
    account(&report, "rest", (1.0 - cos).powi(2), 0.0);
    account(&report, "body", sin * sin - 2.0 * (1.0 - cos), 0.0);
}

#[test]
fn external_sources_act_against_the_world() {
    let mut bench = Bench::new(
        LINE,
        "inputs
            pull = {0, 'N'};
            pace = {0, 'm/s'};
          end
          components
            body = mass(mass = {2, 'kg'});
            push = sources.force;
            steady = sources.constant_force(f0 = {4, 'N'});
            guide = sources.velocity;
            drag = damper(D = {5, 'N*s/m'});
            belt = sources.constant_velocity(v0 = {1, 'm/s'});
          end
          connections
            connect(pull, push.S);
            connect(pace, guide.S);
            connect(push.R, steady.R, body.R);
            connect(guide.R, drag.F);
            connect(belt.R, drag.B);
          end",
    );
    bench.run.set_input_ramp("pull", 0.0, 2.0).unwrap();
    bench.run.set_input_ramp("pace", 0.0, 3.0).unwrap();
    // 2 v' = 4 + 2 t, and the drag follows 3 t - 1.
    let (t, v) = (2.0, 6.0);
    bench.to(t).is("body.v", v, 1e-7).is("body.x", t * t + t.powi(3) / 6.0, 1e-7);
    bench.is("guide.f", 5.0 * 5.0, 1e-8).is("belt.f", -25.0, 1e-8);
    let report = bench.audit(&["push", "steady", "guide", "belt"]);
    // Integrals of f v.
    supplied(&report, "steady", 4.0 * (4.0 + 8.0 / 6.0));
    supplied(&report, "push", 2.0 * (2.0 * 8.0 / 3.0 + 16.0 / 8.0));
    supplied(&report, "belt", -5.0 * (6.0 - 2.0));
    account(&report, "drag", 0.0, 5.0 * (24.0 - 12.0 + 2.0));
}

#[test]
fn torques_and_speeds_from_outside_turn_shafts() {
    let mut bench = Bench::new(
        SHAFT,
        "inputs
            effort = {0, 'N*m'};
            pace = {0, 'rad/s'};
          end
          components
            rotor = inertia(inertia = {0.5, 'kg*m^2'});
            push = sources.torque;
            steady = sources.constant_torque(t0 = {1, 'N*m'});
            meter = sensors.torque;
            guide = sources.angular_velocity;
            drag = damper(D = {2, 'N*m*s/rad'});
            crank = sources.constant_angular_velocity(w0 = {3, 'rad/s'});
          end
          connections
            connect(effort, push.S);
            connect(pace, guide.S);
            connect(push.R, steady.R, meter.B);
            connect(meter.F, rotor.B);
            connect(guide.R, drag.F);
            connect(crank.R, drag.B);
          end",
    );
    bench.run.set_input("effort", 2.0).unwrap();
    bench.run.set_input_ramp("pace", 0.0, 1.0).unwrap();
    bench.to(2.0).is("rotor.w", 12.0, 1e-7).is("rotor.theta", 12.0, 1e-7).is("meter.T", 3.0, 1e-9);
    bench.is("guide.t", -2.0, 1e-8);
    let report = bench.audit(&["push", "steady", "guide", "crank"]);
    supplied(&report, "push", 24.0);
    supplied(&report, "steady", 12.0);
    account(&report, "rotor", 36.0, 0.0);
    // Twice the integral of (3 - t)^2.
    account(&report, "drag", 0.0, 2.0 * (27.0 - 1.0) / 3.0);
}

#[test]
fn an_angle_swings_about_the_rest_of_its_spring_and_can_be_wrapped() {
    let mut bench = Bench::new(
        SHAFT,
        "components
            rotor = inertia(inertia = {0.5, 'kg*m^2'}, w.value = {40, 'rad/s'});
            shaft = spring(spr_rate = {50, 'N*m/rad'}, free_angle = {30, 'deg'},
              theta_rel = {value = {30, 'deg'}, priority = priority.high});
            whole = sensors.motion;
            part = sensors.motion(wrap = true);
            frame = world;
          end
          connections
            connect(rotor.F, shaft.F, whole.F, part.F);
            connect(shaft.B, whole.B, part.B, frame.R);
          end",
    );
    let (sin, cos) = f64::sin_cos(10.0 * 0.15);
    let angle = std::f64::consts::FRAC_PI_6 + 4.0 * sin;
    bench.to(0.15).is("whole.A", angle, 1e-6).is("whole.W", 40.0 * cos, 1e-5);
    bench.is("part.A", angle - std::f64::consts::TAU, 1e-6);
    // On the way back it leaves the range at the other end.
    let (sin, cos) = f64::sin_cos(10.0 * 0.5);
    let angle = std::f64::consts::FRAC_PI_6 + 4.0 * sin;
    bench.to(0.5).is("whole.A", angle, 1e-6).is("whole.W", 40.0 * cos, 1e-5);
    bench.is("part.A", angle + std::f64::consts::TAU, 1e-6);
    let report = bench.audit(&[]);
    account(&report, "shaft", 25.0 * 16.0 * sin * sin, 0.0);
    account(&report, "rotor", -400.0 * sin * sin, 0.0);
}

/// Parts of both kinds of domains work together.
#[test]
fn interfaces_join_networks_with_and_without_positions() {
    let mut bench = Bench::new(
        &[],
        "components
            body = foundation.translational.mass(mass = {2, 'kg'}, x = {value = {0.3, 'm'},
              priority = priority.high});
            joint = foundation.translational.interface;
            push = foundation.mechanical.sources.constant_force(f0 = {6, 'N'});
            floor = foundation.mechanical.translational.reference;
            rotor = foundation.rotational.inertia(inertia = {2, 'kg*m^2'});
            coupling = foundation.rotational.interface;
            turn = foundation.mechanical.sources.constant_torque(t0 = {4, 'N*m'});
            frame = foundation.mechanical.rotational.reference;
          end
          connections
            connect(body.R, joint.P);
            connect(joint.R, push.R);
            connect(push.C, floor.V);
            connect(rotor.F, coupling.P);
            connect(coupling.R, turn.R);
            connect(turn.C, frame.W);
          end",
    );
    bench.to(2.0).is("body.x", 0.3 + 6.0, 1e-7).is("rotor.theta", 4.0, 1e-7);
    let report = bench.audit(&["push", "turn"]);
    account(&report, "joint", 0.0, 0.0);
    account(&report, "coupling", 0.0, 0.0);
    account(&report, "body", 36.0, 0.0);
    account(&report, "rotor", 16.0, 0.0);
}

/// A disc rolls down a slope without slipping.
#[test]
fn a_rolling_wheel_couples_angle_and_position() {
    for (reversed, sign) in [("false", 1.0), ("true", -1.0)] {
        let mut bench = Bench::new(
            &[],
            &format!(
                "components
                    disc = foundation.rotational.inertia(inertia = {{0.25, 'kg*m^2'}},
                      theta = {{value = {{0, 'rad'}}, priority = priority.high}});
                    body = foundation.translational.mass(mass = {{2, 'kg'}}, x = {{value = {{0, 'm'}},
                      priority = priority.high}}, v.priority = priority.none);
                    contact = foundation.rotational.mechanisms.wheel_axle(radius = {{0.5, 'm'}},
                      reversed = {reversed});
                    slope = foundation.translational.properties(beta = {{-30, 'deg'}},
                      gravity = {{9, 'm/s^2'}});
                  end
                  connections
                    connect(disc.F, contact.A);
                    connect(contact.P, body.R, slope.R);
                  end"
            ),
        );
        // A full disc has an inertia of m r^2 / 2, which leaves two thirds of
        // the acceleration g sin(30 deg).
        let t = 1.2;
        bench.to(t).is("body.x", 1.5 * t * t, 1e-7).is("disc.theta", sign * 3.0 * t * t, 1e-7);
        let report = bench.audit(&[]);
        account(&report, "contact", 0.0, 0.0);
        account(&report, "disc", 0.125 * (6.0 * t).powi(2), 0.0);
        account(&report, "body", -0.125 * (6.0 * t).powi(2), 0.0);
    }
}
