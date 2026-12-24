//! Translation: elements, sources, sensors and mechanisms.

use rustscape::compiler::InputDerivative;

use crate::bench::{Bench, account, supplied};

const USED: &[&str] = &[
    "foundation.mechanical.translational.*",
    "foundation.mechanical.sources.*",
    "foundation.mechanical.sensors.*",
    "foundation.mechanical.mechanisms.*",
];

#[test]
fn a_force_speeds_a_mass_up_against_a_damper() {
    let mut bench = Bench::new(
        USED,
        "components
            body = mass(mass = {2, 'kg'});
            brake = damper(D = {4, 'N*s/m'});
            push = constant_force(f0 = {10, 'N'});
            frame = reference;
            motion = translational_motion(x.value = {3, 'm'});
          end
          connections
            connect(push.R, body.M, brake.R, motion.R);
            connect(push.C, brake.C, motion.C, frame.V);
          end",
    );
    let (f, d, m, t) = (10.0_f64, 4.0, 2.0, 0.8);
    let decay = f64::exp(-d * t / m);
    let v = f / d * (1.0 - decay);
    let way = f / d * (t - m / d * (1.0 - decay));
    bench.to(t).is("body.v", v, 1e-7).is("motion.V", v, 1e-7).is("motion.P", 3.0 + way, 1e-7);
    let report = bench.audit(&["push"]);
    let kinetic = m / 2.0 * v * v;
    supplied(&report, "push", f * way);
    account(&report, "body", kinetic, 0.0);
    account(&report, "brake", 0.0, f * way - kinetic);
}

#[test]
fn a_mass_swings_on_a_spring() {
    let mut bench = Bench::new(
        USED,
        "components
            body = mass(mass = {0.5, 'kg'});
            elastic = spring(spr_rate = {200, 'N/m'}, x.value = {0.1, 'm'});
            meter = foundation.mechanical.sensors.force;
            frame = reference;
          end
          connections
            connect(body.N, meter.R);
            connect(meter.C, elastic.R);
            connect(elastic.C, frame.V);
          end",
    );
    let (sin, cos) = f64::sin_cos(20.0 * 0.33);
    bench.to(0.33).is("elastic.x", 0.1 * cos, 1e-6).is("body.v", -2.0 * sin, 1e-5);
    // The force that the body passes on to the spring.
    bench.is("meter.F", 20.0 * cos, 1e-4);
    let report = bench.audit(&[]);
    account(&report, "body", sin * sin, 0.0);
    account(&report, "elastic", cos * cos - 1.0, 0.0);
    account(&report, "meter", 0.0, 0.0);
}

#[test]
fn a_body_slides_down_a_rail() {
    let mut bench = Bench::new(
        USED,
        "components
            body = weighted_mass(mass = {3, 'kg'}, incline = {30, 'deg'}, x.value = {1, 'm'});
            tip = free_end;
          end
          connections
            connect(body.M, tip.V);
          end",
    );
    let (g, t) = (9.81, 0.7);
    bench.to(t).is("body.v", -g / 2.0 * t, 1e-7).is("body.x", 1.0 - g / 4.0 * t * t, 1e-7);
    bench.is("tip.f", 0.0, 0.0);
}

#[test]
fn the_weight_of_a_body_is_stored_as_energy_of_position() {
    let mut bench = Bench::new(
        USED,
        "components
            body = weighted_mass(mass = {3, 'kg'}, v.priority = priority.none);
            lift = constant_velocity(v0 = {0.5, 'm/s'});
            frame = reference;
          end
          connections
            connect(body.M, lift.R);
            connect(lift.C, frame.V);
          end",
    );
    bench.to(2.0).is("body.x", 1.0, 1e-9).is("lift.f", -3.0 * 9.81, 1e-9);
    let report = bench.audit(&["lift"]);
    account(&report, "body", 3.0 * 9.81, 0.0);
    supplied(&report, "lift", 3.0 * 9.81);
}

#[test]
fn sources_follow_their_signals() {
    let mut bench = Bench::following(
        USED,
        "pace",
        InputDerivative::Supplied,
        "inputs
            pull = {0, 'N'};
            pace = {0, 'm/s'};
          end
          components
            body = mass(mass = {2, 'kg'});
            push = foundation.mechanical.sources.force;
            other = mass(mass = {4, 'kg'}, v.priority = priority.none);
            guide = velocity;
            frame = reference;
          end
          connections
            connect(pull, push.S);
            connect(pace, guide.S);
            connect(push.R, body.M);
            connect(guide.R, other.M);
            connect(push.C, guide.C, frame.V);
          end",
    );
    bench.run.set_input_ramp("pull", 1.0, 6.0).unwrap();
    bench.run.set_input_ramp("pace", 0.0, 3.0).unwrap();
    // 2 v' = 1 + 6 t, and a force of 4 kg times 3 m/s^2.
    let v = 0.5 * 2.0 + 1.5 * 4.0;
    bench.to(2.0).is("body.v", v, 1e-7).is("other.v", 6.0, 1e-9).is("guide.f", -12.0, 1e-7);
    let report = bench.audit(&["push", "guide"]);
    supplied(&report, "push", v * v);
    supplied(&report, "guide", 2.0 * 36.0);
}

#[test]
fn a_velocity_that_jumps_gives_its_energy_at_once() {
    let mut bench = Bench::following(
        USED,
        "pace",
        InputDerivative::Zero,
        "inputs
            pace = {1, 'm/s'};
          end
          components
            body = mass(mass = {4, 'kg'}, v.priority = priority.none);
            guide = velocity;
            frame = reference;
          end
          connections
            connect(pace, guide.S);
            connect(guide.R, body.M);
            connect(guide.C, frame.V);
          end",
    );
    bench.to(1.0);
    bench.run.set_input("pace", 3.0).unwrap();
    bench.to(2.0).is("body.v", 3.0, 1e-12);
    let report = bench.audit(&["guide"]);
    account(&report, "body", 16.0, 0.0);
    supplied(&report, "guide", 16.0);
}

#[test]
fn a_lever_balances_forces_and_moves_in_proportion() {
    let mut bench = Bench::new(
        USED,
        "components
            bar = lever(AC = {0.3, 'm'}, BC = {0.1, 'm'});
            push = constant_force(f0 = {8, 'N'});
            body = mass(mass = {2, 'kg'});
            frame = reference;
          end
          connections
            connect(push.R, bar.A);
            connect(bar.B, push.C, frame.V);
            connect(bar.C, body.M);
          end",
    );
    // With B fixed, C has a quarter of the velocity of A and four times its
    // force.
    bench.to(1.5).is("body.v", 32.0 / 2.0 * 1.5, 1e-7).is("bar.f_B", 24.0, 1e-9);
    bench.is("bar.A.v", 4.0 * 24.0, 1e-6);
    let report = bench.audit(&["push"]);
    account(&report, "bar", 0.0, 0.0);
    account(&report, "body", 24.0 * 24.0, 0.0);
}
