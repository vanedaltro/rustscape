//! Screws, racks, belts, cables and curves, given motions and sensors, each
//! against a formula from mechanics.

#![allow(clippy::many_single_char_names)]

mod common;

use std::f64::consts::{PI, TAU};

use common::{advance, all_near, assembled, march, near, precise, pushed, simulator, state, text};
use rustscape_ir::{Expr, UnaryOp};
use rustscape_multibody::{BodyId, Cable, Curve, Frame, Joint, MassProperties, Mechanism, Vector};

const G: f64 = 9.80665;
const GROUND: BodyId = BodyId::GROUND;
const O: Vector = [0.0; 3];
const Y: Vector = [0.0, 1.0, 0.0];
const Z: Vector = [0.0, 0.0, 1.0];

/// A disc with the axis y that turns about its centre.
fn disc(inertia: f64) -> MassProperties {
    MassProperties::principal(1.0, [inertia, inertia, inertia])
}

#[test]
fn a_screw_lifts_with_the_work_of_its_torque() {
    let (mass, inertia, lead, torque) = (3.0, 0.02, 0.01, 0.25);
    let mut m = Mechanism::new("lift");
    let nut = m.body("nut", MassProperties::principal(mass, [0.01, 0.01, inertia]));
    let screw = m.screw("screw", GROUND, nut, Joint::cylindrical(Z), lead);
    m.port_on("motor", screw, 1);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 1);
    let mut run = pushed(&own, &[("motor", torque)], precise(1e-10));
    let k = lead / TAU;
    let rate = (torque - mass * G * k) / (inertia + mass * k * k);
    for time in [0.5, 1.0, 2.0] {
        advance(&mut run, time);
        let value = |name| common::value(&run, name);
        let turn = 0.5 * rate * time * time;
        near(value("screw.q2"), turn, 1e-7 * turn);
        near(value("screw.q1"), lead * turn / TAU, 1e-7 * lead * turn);
        near(value("screw_thread.load"), mass * (G + k * rate), 1e-7);
        // What enters at the screw is all in the nut.
        let (kinetic, potential) = own.energy(&state(&own, &run)).unwrap();
        near(kinetic + potential, torque * value("screw.q2"), 1e-7 * torque * turn);
    }
    // The other way round: a force on the nut turns the screw.
    let mut m = Mechanism::new("spin");
    m.set_gravity(O);
    let nut = m.body("nut", MassProperties::principal(mass, [0.01, 0.01, inertia]));
    let screw = m.screw("screw", GROUND, nut, Joint::cylindrical(Z), -lead);
    m.port_on("push", screw, 0);
    let mut run = pushed(&assembled(&m), &[("push", 40.0)], precise(1e-10));
    advance(&mut run, 1.0);
    let turn = -0.5 * 40.0 * k / (inertia + mass * k * k);
    near(common::value(&run, "screw.q2"), turn, 1e-7 * turn.abs());
}

#[test]
fn a_pinion_pushes_its_rack() {
    let (mass, inertia, radius, torque) = (2.0, 0.003, 0.04, 0.5);
    let mut m = Mechanism::new("steering");
    let rack = m.body("rack", MassProperties::point(mass, O));
    let pinion = m.body("pinion", disc(inertia));
    let slide = m.joint("slide", GROUND, rack, Joint::prismatic([1.0, 0.0, 0.0]));
    let axle = m.joint("axle", GROUND, pinion, Joint::revolute(Y));
    m.rack("mesh", slide, axle, radius, 0.1);
    m.port(axle);
    let own = assembled(&m);
    let mut run = pushed(&own, &[("axle", torque)], precise(1e-10));
    let rate = torque / (inertia + mass * radius * radius);
    advance(&mut run, 0.7);
    let start = own.start().positions;
    near(start[0], radius * start[1] + 0.1, 1e-12);
    let angle = 0.5 * rate * 0.49;
    near(common::value(&run, "axle.q") - start[1], angle, 1e-7 * angle);
    near(common::value(&run, "slide.q") - start[0], radius * angle, 1e-7 * angle);
    near(common::value(&run, "mesh.load"), mass * radius * rate, 1e-7);
    let (kinetic, potential) = own.energy(&state(&own, &run)).unwrap();
    near(kinetic, torque * angle, 1e-7 * torque * angle);
    near(potential, 0.0, 1e-12);
}

#[test]
fn a_belt_gives_both_rims_one_speed() {
    let ([small, large], [first, second], torque) = ([0.05, 0.15], [0.002, 0.09], 0.4);
    for crossed in [false, true] {
        let mut m = Mechanism::new("belt");
        let [a, b] = [("a", first), ("b", second)].map(|(name, own)| m.body(name, disc(own)));
        let input = m.joint("input", GROUND, a, Joint::revolute(Y));
        let at = Frame::at([0.5, 0.0, 0.0]);
        let output = m.joint("output", GROUND, b, Joint::revolute(Y).on_parent(at));
        m.belt("belt", (output, large), (input, small), crossed);
        m.port(input);
        let own = assembled(&m);
        let mut run = pushed(&own, &[("input", torque)], precise(1e-10));
        advance(&mut run, 1.0);
        let sign = if crossed { -1.0 } else { 1.0 };
        let ratio = sign * small / large;
        let rate = torque / (first + second * ratio * ratio);
        near(common::value(&run, "input.w"), rate, 1e-7 * rate);
        near(common::value(&run, "output.w"), ratio * rate, 1e-7 * rate);
        near(common::value(&run, "belt.load"), second * ratio * rate, 1e-7);
        let (kinetic, _) = own.energy(&state(&own, &run)).unwrap();
        near(kinetic, torque * 0.5 * rate, 1e-7 * rate);
    }
}

#[test]
fn a_cable_over_a_pulley_balances_two_weights() {
    let ([heavy, light], radius) = ([3.0, 2.0], 0.1);
    let mut m = Mechanism::new("atwood");
    let a = m.body("a", MassProperties::point(heavy, O));
    let b = m.body("b", MassProperties::point(light, O));
    let side = |x: f64| Joint::prismatic(Z).on_parent(Frame::at([x, 0.0, 0.0]));
    m.joint("left", GROUND, a, side(-radius).starting_exactly_at(&[0.5]));
    m.joint("right", GROUND, b, side(radius));
    // From the left up, over the pulley and down again: clockwise about -y.
    let cable = Cable::from(a, O).over(GROUND, [0.0, 0.0, 2.0], radius).to(b, O);
    m.cable("rope", cable.in_plane(Y).of_length(1.5 + 1.2 + PI * radius));
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 1);
    // The length decides where the other one hangs.
    near(own.start().positions[1], 0.8, 1e-9);
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 0.6);
    let rate = (heavy - light) * G / (heavy + light);
    let way = 0.5 * rate * 0.36;
    near(common::value(&run, "left.q"), 0.5 - way, 1e-7);
    near(common::value(&run, "right.q"), 0.8 + way, 1e-7);
    near(common::value(&run, "rope.tension"), 2.0 * heavy * light * G / (heavy + light), 1e-6);
}

/// A load hangs in the loop of a rope that ends at the ceiling, so that it is
/// held by twice the tension.
#[test]
fn a_loose_pulley_doubles_the_force() {
    let ([load, weight], radius) = ([5.0, 2.0], 0.1);
    let mut m = Mechanism::new("tackle");
    let block = m.body("block", MassProperties::point(load, O));
    let b = m.body("weight", MassProperties::point(weight, O));
    m.joint("lift", GROUND, block, Joint::prismatic(Z));
    let at = Frame::at([3.0 * radius, 0.0, 0.0]);
    m.joint("fall", GROUND, b, Joint::prismatic(Z).on_parent(at).starting_at(&[0.3]));
    let cable = Cable::from(GROUND, [-radius, 0.0, 2.0])
        .over(block, O, -radius)
        .over(GROUND, [2.0 * radius, 0.0, 2.0], radius)
        .to(b, O)
        .in_plane(Y);
    m.cable("rope", cable);
    let own = assembled(&m);
    let start = own.start().positions;
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 0.5);
    let rate = (load - 2.0 * weight) * G / (load + 4.0 * weight);
    near(common::value(&run, "lift.q"), start[0] - 0.125 * rate, 1e-7);
    near(common::value(&run, "fall.q"), start[1] + 0.25 * rate, 1e-7);
    near(common::value(&run, "rope.tension"), weight * (G + 2.0 * rate), 1e-6);
}

/// A ball on a string that winds itself around a peg.
#[test]
fn a_string_winds_around_a_peg() {
    let (radius, long) = (0.2, 2.0);
    let mut m = Mechanism::new("peg");
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.01));
    let begin = [1.2, 0.0, 0.3];
    let joint = Joint::planar(Y).starting_at(&[0.0, 0.0, 0.0]);
    m.joint("plane", GROUND, ball, joint.on_parent(Frame::at(begin)));
    m.observe("place", ball, O);
    // Fixed to the peg at its left end, above it to the right.
    let cable = Cable::from(GROUND, [-radius, 0.0, 0.0])
        .over(GROUND, O, radius)
        .to(ball, O)
        .in_plane(Y)
        .of_length(long);
    m.cable("string", cable);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-10));
    let total = |own: &rustscape_multibody::Assembled, run: &rustscape_solve::Simulator| {
        let (kinetic, potential) = own.energy(&state(own, run)).unwrap();
        kinetic + potential
    };
    advance(&mut run, 0.0);
    let first = total(&own, &run);
    let mut farthest = 0.0_f64;
    for step in 1..=20 {
        advance(&mut run, 0.05 * f64::from(step));
        let [x, z] = ["place.x", "place.z"].map(|name| common::value(&run, name));
        // The tangent from the ball touches the peg at an angle from its left
        // end, clockwise as seen against y: over the top.
        let distance = x.hypot(z);
        let free = (distance * distance - radius * radius).sqrt();
        let touch = z.atan2(x) + (radius / distance).acos();
        near(free + radius * (PI - touch), long, 1e-7);
        near(total(&own, &run), first, 1e-6);
        farthest = farthest.max((touch - PI / 2.0).abs());
    }
    assert!(farthest > 0.5, "the string hardly moved: {farthest}");
    let expected = march(&own, &[0.0; 3], 1.0, 2000);
    all_near(&state(&own, &run).positions, &expected.positions, 1e-6);
}

#[test]
fn a_winch_lifts_a_load() {
    let (mass, inertia, radius, torque) = (4.0, 0.05, 0.08, 4.0);
    let mut m = Mechanism::new("winch");
    let drum = m.body("drum", disc(inertia));
    let load = m.body("load", MassProperties::point(mass, O));
    let axle = m.joint("axle", GROUND, drum, Joint::revolute(Y));
    let at = Frame::at([radius, 0.0, -1.0]);
    m.joint("lift", GROUND, load, Joint::prismatic(Z).on_parent(at));
    let rope = Cable::from(GROUND, [radius, 0.0, 0.0]).to(load, O).wound_on(axle, radius);
    m.cable("rope", rope);
    m.port(axle);
    let mut run = pushed(&assembled(&m), &[("axle", torque)], precise(1e-10));
    advance(&mut run, 0.5);
    let rate = (torque - mass * G * radius) / (inertia + mass * radius * radius);
    near(common::value(&run, "axle.q"), 0.125 * rate, 1e-7);
    near(common::value(&run, "lift.q"), 0.125 * rate * radius, 1e-7);
    near(common::value(&run, "rope.tension"), mass * (G + radius * rate), 1e-6);
}

/// Between two points a curve is a slope, for which there is a formula.
#[test]
fn a_point_slides_down_a_straight_wire() {
    let wire = || Curve::through(&[[0.0, 0.0, 3.0], [4.0, 0.0, 0.0]]);
    let mut m = Mechanism::new("slope");
    let bead = m.body("bead", MassProperties::sphere(0.3, 0.01));
    m.joint("wire", GROUND, bead, Joint::curve(wire()));
    let mut run = simulator(&assembled(&m), precise(1e-10));
    advance(&mut run, 1.0);
    near(common::value(&run, "wire.q"), 0.5 * G * 0.6, 1e-8);

    // The middle of a block that is on it by a ball moves in the same way.
    let mut m = Mechanism::new("hung");
    let block = m.body("block", MassProperties::block(2.0, [0.1, 0.2, 0.3]));
    m.joint("free", GROUND, block, Joint::free().starting_at(&[0.8, 0.0, 2.4, 1.0, 0.0, 0.0, 0.0]));
    m.follow("wire", GROUND, (block, O), wire(), 1.0);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 4);
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 0.8);
    near(common::value(&run, "wire.q"), 1.0 + 0.32 * G * 0.6, 1e-7);
    // The wire carries what gravity has across it.
    let force = ["fx", "fy", "fz"].map(|axis| common::value(&run, &format!("wire_hold.{axis}")));
    near(force.iter().map(|x| x * x).sum::<f64>().sqrt(), 2.0 * G * 0.8, 1e-6);
}

#[test]
fn a_bead_on_a_ring_swings_like_a_pendulum() {
    let radius = 0.8;
    let angle = |k: u32| TAU * f64::from(k) / 64.0;
    // From the lowest point.
    let points: Vec<Vector> =
        (0..64).map(|k| [radius * angle(k).sin(), 0.0, -radius * angle(k).cos()]).collect();
    let ring = Curve::around(&points);
    let begin = ring.length() * 0.3;
    let mut m = Mechanism::new("ring");
    let bead = m.body("bead", MassProperties::point(0.5, O));
    m.joint("ring", GROUND, bead, Joint::curve(ring).starting_at(&[begin]));
    m.sense("bead_place", bead, O);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-10));
    let first = own.energy(&own.start()).unwrap();
    // The pendulum by the method of Runge and Kutta.
    let slope = |q: f64| -G / radius * q.sin();
    let (mut q, mut w, h) = (TAU * 0.3, 0.0, 1e-4);
    for second in 1..=3 {
        for _ in 0..10_000 {
            let (a, b) = (w, slope(q));
            let (c, d) = (w + h / 2.0 * b, slope(q + h / 2.0 * a));
            let (e, f) = (w + h / 2.0 * d, slope(q + h / 2.0 * c));
            let (i, j) = (w + h * f, slope(q + h * e));
            q += h / 6.0 * (a + 2.0 * c + 2.0 * e + i);
            w += h / 6.0 * (b + 2.0 * d + 2.0 * f + j);
        }
        advance(&mut run, f64::from(second));
        near(common::value(&run, "bead_place.x"), radius * q.sin(), 1e-4);
        near(common::value(&run, "bead_place.z"), -radius * q.cos(), 1e-4);
        // Along the way gravity, and across it the turn.
        let ax = slope(q) * radius * q.cos() - w * w * radius * q.sin();
        near(common::value(&run, "bead_place.ax"), ax, 1e-2);
        let (kinetic, potential) = own.energy(&state(&own, &run)).unwrap();
        near(kinetic + potential, first.0 + first.1, 1e-6);
    }
}

/// Efforts of an arm with two links in a vertical plane, as in books on robots,
/// with angles from the axis x upwards.
struct Arm {
    mass: [f64; 2],
    length: [f64; 2],
}

impl Arm {
    fn build(&self) -> Mechanism {
        let mut m = Mechanism::new("arm");
        let rod = |k: usize| {
            let (mass, length) = (self.mass[k], self.length[k]);
            // Slender: only turns about y count in the plane.
            MassProperties::principal(
                mass,
                [0.0, 1.0, 1.0].map(|x| x * mass * length * length / 12.0),
            )
            .placed(&Frame::at([length / 2.0, 0.0, 0.0]))
        };
        let upper = m.body("upper", rod(0));
        let lower = m.body("lower", rod(1));
        m.joint("shoulder", GROUND, upper, Joint::revolute([0.0, -1.0, 0.0]));
        let elbow = Joint::revolute([0.0, -1.0, 0.0]);
        m.joint("elbow", upper, lower, elbow.on_parent(Frame::at([self.length[0], 0.0, 0.0])));
        m
    }

    fn efforts(&self, [a, b]: [f64; 2], [va, vb]: [f64; 2], [xa, xb]: [f64; 2]) -> [f64; 2] {
        let ([m1, m2], [l1, l2]) = (self.mass, self.length);
        let (first, second) = (m1 * l1 * l1 / 3.0 + m2 * l1 * l1, m2 * l2 * l2 / 3.0);
        let c = m2 * l1 * l2 / 2.0;
        let (sin, cos) = b.sin_cos();
        let weight = m2 * G * l2 / 2.0 * (a + b).cos();
        [
            (first + second + 2.0 * c * cos) * xa + (second + c * cos) * xb
                - c * sin * (2.0 * va * vb + vb * vb)
                + (m1 / 2.0 + m2) * G * l1 * a.cos()
                + weight,
            (second + c * cos) * xa + second * xb + c * sin * va * va + weight,
        ]
    }
}

fn wave(size: f64, speed: f64) -> Expr {
    let phase = Expr::time() * Expr::quantity(speed, "rad/s");
    Expr::quantity(size, "rad") * phase.apply(UnaryOp::Sin)
}

#[test]
fn driven_joints_report_the_efforts_of_inverse_dynamics() {
    let arm = Arm { mass: [3.0, 2.0], length: [0.5, 0.4] };
    let mut m = arm.build();
    let [shoulder, elbow] = ["shoulder", "elbow"].map(|name| m.find_joint(name).unwrap());
    let waves = [(0.8, 2.0), (1.1, 3.0)];
    m.drive(shoulder, 0, wave(waves[0].0, waves[0].1));
    m.drive(elbow, 0, wave(waves[1].0, waves[1].1));
    let lower = m.find_body("lower").unwrap();
    m.sense("tip", lower, [arm.length[1], 0.0, 0.0]);
    m.sense_force("foot", shoulder);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 0);
    let mut run = simulator(&own, precise(1e-9));
    for step in 0..=20 {
        let t = 0.1 * f64::from(step);
        advance(&mut run, t);
        let q = waves.map(|(size, speed)| size * (speed * t).sin());
        let v = waves.map(|(size, speed)| size * speed * (speed * t).cos());
        let x = waves.map(|(size, speed)| -size * speed * speed * (speed * t).sin());
        let found = ["shoulder.effort", "elbow.effort"].map(|name| common::value(&run, name));
        all_near(&found, &arm.efforts(q, v, x), 1e-6);
        let now = state(&own, &run);
        all_near(&found, &own.inverse_dynamics(&now, &x).unwrap(), 1e-6);

        // Places of the ends of the links with their derivatives.
        let ends = [(arm.length[0], q[0], v[0], x[0])];
        let angle = (arm.length[1], q[0] + q[1], v[0] + v[1], x[0] + x[1]);
        let parts = [ends[0], angle];
        let change = |(l, q, v, x): (f64, f64, f64, f64)| {
            [-l * (x * q.sin() + v * v * q.cos()), l * (x * q.cos() - v * v * q.sin())]
        };
        let [a, b] = parts.map(change);
        near(common::value(&run, "tip.ax"), a[0] + b[0], 1e-6);
        near(common::value(&run, "tip.ay"), 0.0, 1e-9);
        near(common::value(&run, "tip.az"), a[1] + b[1], 1e-6);
        // The ground carries both masses, each with the motion of its middle.
        let [m1, m2] = arm.mass;
        let force = |k: usize| m1 * a[k] / 2.0 + m2 * (a[k] + b[k] / 2.0);
        near(common::value(&run, "foot.fx"), force(0), 1e-6);
        near(common::value(&run, "foot.fz"), force(1) + (m1 + m2) * G, 1e-6);
        // The hinge turns against y.
        near(common::value(&run, "foot.ty"), -found[0], 1e-6);
    }
}

/// A sensor in a fixed joint divides what is otherwise one body.
#[test]
fn a_sensor_measures_the_force_in_a_weld() {
    let mut m = Mechanism::new("bracket");
    let post = m.body("post", MassProperties::block(5.0, [0.1, 0.1, 1.0]));
    let shelf = m.body("shelf", MassProperties::block(2.0, [0.6, 0.2, 0.02]));
    let lamp = m.body("lamp", MassProperties::point(1.5, O));
    let lift = m.joint("lift", GROUND, post, Joint::prismatic(Z));
    let side = Frame::at([0.05, 0.0, 0.3]);
    let shelf_side = Frame::at([-0.3, 0.0, 0.0]);
    let weld = m.joint("weld", post, shelf, Joint::fixed().on_parent(side).on_child(shelf_side));
    m.joint("hook", shelf, lamp, Joint::fixed().on_parent(Frame::at([0.3, 0.0, 0.0])));
    m.sense_force("cell", weld);
    let rise = Expr::quantity(0.5, "m/s^2") * Expr::time() * Expr::time();
    m.drive(lift, 0, rise);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 0);
    let mut run = simulator(&own, precise(1e-9));
    advance(&mut run, 0.5);
    let felt = G + 1.0;
    near(common::value(&run, "cell.fz"), 3.5 * felt, 1e-8);
    near(common::value(&run, "cell.fx"), 0.0, 1e-9);
    // Turning about y carries x into -z, so that it holds up with less than zero.
    near(common::value(&run, "cell.ty"), -(2.0 * 0.3 + 1.5 * 0.6) * felt, 1e-8);
    near(common::value(&run, "lift.effort"), 8.5 * felt, 1e-7);
}

#[test]
fn a_given_motion_turns_a_closed_loop() {
    let bar = |length: f64| {
        MassProperties::block(length, [length, 0.02, 0.02]).placed(&Frame::at([
            length / 2.0,
            0.0,
            0.0,
        ]))
    };
    let mut m = Mechanism::new("four_bar");
    let [a, b, c] = [("crank", 0.3), ("coupler", 0.9), ("rocker", 0.7)]
        .map(|(name, length)| m.body(name, bar(length)));
    let hinge = |at: f64, start: f64| {
        Joint::revolute([0.0, -1.0, 0.0]).on_parent(Frame::at([at, 0.0, 0.0])).starting_at(&[start])
    };
    let motor = m.joint("motor", GROUND, a, hinge(0.0, 0.4));
    let knee = m.joint("knee", a, b, hinge(0.3, 0.4));
    m.joint("heel", b, c, hinge(0.9, -1.8));
    let end = Joint::revolute(Y)
        .on_parent(Frame::at([0.7, 0.0, 0.0]))
        .on_child(Frame::at([1.0, 0.0, 0.0]));
    m.close("bearing", c, GROUND, end);
    let angle = Expr::quantity(0.4, "rad") + Expr::quantity(2.0, "rad/s") * Expr::time();
    m.drive(motor, 0, angle);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 0);
    let mut run = simulator(&own, precise(1e-10));
    let energy = |run: &rustscape_solve::Simulator| {
        let (kinetic, potential) = own.energy(&state(&own, run)).unwrap();
        kinetic + potential
    };
    // The work of the drive by Simpson's rule is what the energy gains.
    advance(&mut run, 0.0);
    let (first, count) = (energy(&run), 400);
    let mut work = 0.0;
    for step in 0..=count {
        let time = 2.0 * f64::from(step) / f64::from(count);
        advance(&mut run, time);
        near(common::value(&run, "motor.q"), 0.4 + 2.0 * time, 1e-9);
        let effort = common::value(&run, "motor.effort");
        let weight = if step % count == 0 { 1.0 } else { f64::from(2 + 2 * (step % 2)) };
        work += weight * effort * 2.0 * (2.0 / f64::from(count)) / 3.0;
        let expected = own.inverse_dynamics(&state(&own, &run), &[0.0; 3]).unwrap();
        near(effort, expected[0], 1e-5);
    }
    near(work, energy(&run) - first, 1e-5);

    // The knee cannot be anywhere, and where it fits it cannot rest.
    let mut other = m.clone();
    other.drive(knee, 0, Expr::quantity(0.4, "rad"));
    let shown = text(&other.assemble().unwrap_err());
    assert!(shown.contains("starts elsewhere") && shown.contains("`knee` must start"), "{shown}");
    m.drive(knee, 0, Expr::quantity(own.start().positions[1], "rad"));
    let errors = m.assemble().unwrap_err();
    let shown = text(&errors);
    assert!(shown.contains("do not let `motor` follow"), "{shown}");
}

#[test]
fn mistakes_are_found() {
    let mut m = Mechanism::new("wrong");
    let a = m.body("a", MassProperties::sphere(1.0, 0.1));
    let joint = m.joint("slide", GROUND, a, Joint::cylindrical(Z));
    m.drive(joint, 2, 0.0);
    m.drive(joint, 0, Expr::quantity(1.0, "m"));
    m.drive(joint, 0, Expr::quantity(1.0, "m"));
    m.cable("short", Cable::from(a, O));
    m.cable("round", Cable::from(a, O).over(GROUND, O, 0.1).to(a, O));
    m.cable("long", Cable::from(a, O).to(GROUND, O).of_length(-1.0));
    m.cable("drum", Cable::from(a, O).to(GROUND, [1.0; 3]).wound_on(joint, 0.1));
    m.follow("wire", GROUND, (a, O), Curve::through(&[O, O]), 0.0);
    m.belt("belt", (joint, 0.0), (joint, 1.0), false);
    m.screw("nut", GROUND, a, Joint::revolute(Z), 0.1);
    let shown = text(&m.assemble().unwrap_err());
    for part in [
        "`nut` needs a cylindrical joint",
        "no single motion 2 to drive",
        "is given twice",
        "`short` needs two ends",
        "`round` needs the direction",
        "`long` needs a length above zero",
        "a drum of `drum`",
        "same point twice",
        "`belt` needs two joints",
    ] {
        assert!(shown.contains(part), "{part} is not in\n{shown}");
    }
    let mut m = Mechanism::new("skew");
    let a = m.body("a", MassProperties::sphere(1.0, 0.1));
    m.joint("free", GROUND, a, Joint::free().starting_at(&[1.0, 0.5, 0.0, 1.0, 0.0, 0.0, 0.0]));
    m.cable(
        "rope",
        Cable::from(a, O).over(GROUND, O, 0.1).to(GROUND, [-1.0, 0.0, 0.0]).in_plane(Y),
    );
    assert!(text(&m.assemble().unwrap_err()).contains("not in one plane"));
}

/// Its length is measured along the plane of the pulleys, so that it means
/// nothing once a pulley or an end has left this plane.
#[test]
fn a_cable_that_leaves_its_plane_is_reported() {
    for (speed, wanted) in [(0.0, 0), (0.1, 1)] {
        let mut m = Mechanism::new("m");
        let load = m.body("load", MassProperties::sphere(1.0, 0.05));
        let free = Joint::free()
            .starting_at(&[0.1, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0])
            .moving_at(&[0.0, speed, 0.0, 0.0, 0.0, 0.0]);
        m.joint("j", GROUND, load, free);
        let rope = Cable::from(GROUND, [-0.1, 0.0, -0.5]).over(GROUND, O, -0.1).to(load, O);
        m.cable("rope", rope.in_plane(Y));
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-6));
        advance(&mut run, 0.5);
        let found = text(run.warnings());
        assert_eq!(run.warnings().len(), wanted, "{found}");
        assert_eq!(found.contains("`rope` leave their common plane"), wanted == 1, "{found}");
    }
}
