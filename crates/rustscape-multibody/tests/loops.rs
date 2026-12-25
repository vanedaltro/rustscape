//! Closed mechanisms.

mod common;

use common::{advance, all_near, assembled, march, near, precise, pushed, simulator, state, text};
use rustscape_multibody::{BodyId, Frame, Joint, MassProperties, Mechanism, State, Target};

const Y: [f64; 3] = [0.0, 1.0, 0.0];
/// Crank, coupler, rocker and the distance of the fixed hinges.
const BARS: [f64; 4] = [0.3, 0.9, 0.7, 1.0];

/// Four bars in the plane x-z, connected by hinges about y in a chain and
/// closed at the second fixed hinge.
fn four_bar(starts: [f64; 3]) -> Mechanism {
    let mut m = Mechanism::new("four_bar");
    let bar = |length: f64| {
        MassProperties::block(length, [length, 0.02, 0.02]).placed(&Frame::at([
            length / 2.0,
            0.0,
            0.0,
        ]))
    };
    let [crank, coupler, rocker, ground] = BARS;
    let a = m.body("crank", bar(crank));
    let b = m.body("coupler", bar(coupler));
    let c = m.body("rocker", bar(rocker));
    // Angles grow from x to z.
    let hinge = |at: f64, start: f64| {
        Joint::revolute([0.0, -1.0, 0.0]).on_parent(Frame::at([at, 0.0, 0.0])).starting_at(&[start])
    };
    let motor = m.joint("motor", BodyId::GROUND, a, hinge(0.0, starts[0]).damped(0.2));
    m.joint("knee", a, b, hinge(crank, starts[1]));
    m.joint("heel", b, c, hinge(coupler, starts[2]));
    let end = Joint::revolute(Y)
        .on_parent(Frame::at([rocker, 0.0, 0.0]))
        .on_child(Frame::at([ground, 0.0, 0.0]));
    m.close("bearing", c, BodyId::GROUND, end);
    m.port(motor);
    m.observe("tip", b, [coupler, 0.0, 0.0]);
    m
}

/// Where the end of the coupler is for an angle of the crank: the upper one of
/// the two points at the right distances from both sides.
fn tip(angle: f64) -> [f64; 2] {
    let [crank, coupler, rocker, ground] = BARS;
    let (px, pz) = (crank * angle.cos(), crank * angle.sin());
    let (dx, dz) = (ground - px, -pz);
    let distance = dx.hypot(dz);
    let along = (coupler.powi(2) - rocker.powi(2) + distance.powi(2)) / (2.0 * distance);
    let aside = (coupler.powi(2) - along.powi(2)).sqrt();
    [px + (along * dx - aside * dz) / distance, pz + (along * dz + aside * dx) / distance]
}

#[test]
fn a_four_bar_turns_with_one_freedom() {
    let own = assembled(&four_bar([0.4, 0.4, -1.8]));
    assert_eq!(own.degrees_of_freedom(), 1);
    assert_eq!(own.redundant_conditions(), 3);
    let note = text(own.warnings());
    assert!(note.contains("3 of the 5 conditions of `bearing` follow from the others"), "{note}");
    let mut run = pushed(&own, &[("motor", 3.0)], precise(1e-8));
    let mut last = 0.0;
    for step in 0..=60 {
        advance(&mut run, 0.05 * f64::from(step));
        let angle = run.value("m.motor.q").unwrap();
        let [x, z] = tip(angle);
        near(run.value("m.tip.x").unwrap(), x, 1e-7);
        near(run.value("m.tip.y").unwrap(), 0.0, 1e-12);
        near(run.value("m.tip.z").unwrap(), z, 1e-7);
        last = angle;
    }
    // It has turned more than once.
    assert!(last > 7.0, "{last}");
}

/// The equations with reactions and the direct solution move alike, also in
/// space: a table on three balls whose legs are rods.
#[test]
fn equations_and_algorithm_agree_in_loops() {
    let own = assembled(&four_bar([0.4, 0.4, -1.8]));
    let mut run = pushed(&own, &[("motor", 1.5)], precise(1e-10));
    advance(&mut run, 1.0);
    let expected = march(&own, &[1.5, 0.0, 0.0], 1.0, 2000);
    let found = state(&own, &run);
    all_near(&found.positions, &expected.positions, 1e-6);
    all_near(&found.velocities, &expected.velocities, 1e-5);

    let mut m = Mechanism::new("swing");
    let table = m.body("table", MassProperties::block(3.0, [0.8, 0.6, 0.05]));
    let start = [0.1, 0.05, -1.0, 1.0, 0.0, 0.0, 0.0];
    m.joint("free", BodyId::GROUND, table, Joint::free().starting_at(&start));
    for (k, [x, y]) in [[0.4, 0.3], [-0.4, 0.3], [0.0, -0.3]].into_iter().enumerate() {
        m.rod(&format!("leg{k}"), (BodyId::GROUND, [x, y, 0.0]), (table, [x, y, 0.0]), 1.0);
    }
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 3);
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 0.0);
    // Rods of equal length keep the table level: it swings like a point.
    let position = own.start().positions;
    near(position[0].hypot(position[1]).hypot(position[2]), 1.0, 1e-9);
    advance(&mut run, 1.0);
    let expected = march(&own, &[0.0; 6], 1.0, 1000);
    let found = state(&own, &run);
    all_near(&found.positions, &expected.positions, 1e-6);
    let (gap, angle) = own.loop_gap(&found).unwrap();
    assert!(gap < 1e-7 && angle == 0.0, "{gap}");
}

/// The bearing carries a share of the weight that follows from statics.
#[test]
fn reactions_carry_the_weight() {
    // A beam on two hinges, held at both ends. Only the smallest reactions are
    // unique: along the beam there is none, and the weight is shared.
    let mut m = Mechanism::new("beam");
    let beam = m.body("beam", MassProperties::block(10.0, [2.0, 0.1, 0.1]));
    let left = Joint::revolute(Y).on_child(Frame::at([-1.0, 0.0, 0.0]));
    m.joint("left", BodyId::GROUND, beam, left);
    let right = Joint::revolute(Y)
        .on_parent(Frame::at([1.0, 0.0, 0.0]))
        .on_child(Frame::at([2.0, 0.0, 0.0]));
    m.close("right", beam, BodyId::GROUND, right);
    let own = assembled(&m);
    assert_eq!(own.degrees_of_freedom(), 0);
    let reactions = own.reactions(&own.start(), &[0.0]).unwrap();
    // On the second body, the ground: half the weight downwards. The axes of
    // the hinge have z along y, so that the size is what matters.
    let force: f64 = reactions
        .iter()
        .filter(|own| own.direction.starts_with('f'))
        .map(|own| own.value * own.value)
        .sum();
    near(force.sqrt(), 5.0 * 9.806_65, 1e-9);
}

#[test]
fn gears_and_exact_starts_hold() {
    let mut m = Mechanism::new("gears");
    let wheel = MassProperties::cylinder(1.0, 0.1, 0.02);
    let (a, b) = (m.body("a", wheel), m.body("b", wheel));
    let axle = Joint::revolute([0.0, 0.0, 1.0]);
    let first = m.joint("first", BodyId::GROUND, a, axle.clone().starting_exactly_at(&[0.5]));
    let second = m.joint("second", BodyId::GROUND, b, axle.on_parent(Frame::at([0.3, 0.0, 0.0])));
    m.gear("teeth", second, first, -2.0, 0.1);
    m.port(first);
    let own = assembled(&m);
    all_near(&own.start().positions, &[0.5, -0.9], 1e-12);
    // I (1 + 2^2) is accelerated, with I = m r^2 / 2.
    let rates = own.forward_dynamics(&own.start(), &[0.3, 0.0]).unwrap();
    all_near(&rates, &[0.3 / 0.025, -0.6 / 0.025], 1e-9);
    let mut run = pushed(&own, &[("first", 0.3)], precise(1e-9));
    advance(&mut run, 1.0);
    near(run.value("m.second.w").unwrap(), -24.0, 1e-6);
}

#[test]
fn impossible_loops_name_the_joint_and_the_gap() {
    let mut m = Mechanism::new("short");
    let arm = m.body("arm", MassProperties::cylinder(1.0, 0.02, 0.5));
    m.joint("hinge", BodyId::GROUND, arm, Joint::revolute(Y));
    // The arm reaches 0.5 m, the rod 0.2 m, and the point is 1 m away.
    m.rod("strut", (arm, [0.5, 0.0, 0.0]), (BodyId::GROUND, [1.0, 0.0, 0.0]), 0.2);
    let errors = m.assemble().unwrap_err();
    let message = text(&errors);
    assert_eq!(errors.len(), 1, "{message}");
    assert!(message.contains("`strut`") && message.contains("300.0000 mm"), "{message}");
}

/// A body that is free and then held by a closing joint moves like one behind
/// the same joint in a tree. Both ways have different equations.
#[test]
fn closing_joints_act_like_those_of_a_tree() {
    let axis = [0.3, -0.5, 0.8];
    let across = [0.5, 0.3, 0.0];
    let kinds = [
        ("fixed", Joint::fixed(), 0),
        ("revolute", Joint::revolute(axis), 1),
        ("prismatic", Joint::prismatic(axis), 1),
        ("cylindrical", Joint::cylindrical(axis), 2),
        ("universal", Joint::universal(axis, across), 2),
        ("planar", Joint::planar(axis), 3),
        ("spherical", Joint::spherical(), 3),
    ];
    let mass = MassProperties::block(2.0, [0.2, 0.3, 0.5]).placed(&Frame::at([0.1, 0.0, 0.05]));
    let there = Frame::at([0.2, 0.1, -0.3]).turned([1.0, 2.0, 0.5], 0.7);
    let here = Frame::at([-0.4, 0.2, 0.1]).turned([0.0, 1.0, 0.3], -0.4);
    for (name, joint, freedom) in kinds {
        let mut m = Mechanism::new("m");
        let body = m.body("body", mass);
        m.joint("held", BodyId::GROUND, body, joint.clone().on_parent(there).on_child(here));
        let tree = assembled(&m);
        let begin = tree.pose(&tree.start(), body).unwrap();

        let mut m = Mechanism::new("m");
        let body = m.body("body", mass);
        let mut start = begin.position.to_vec();
        start.extend(begin.quaternion());
        // A little beside it, so that the loop has to be closed first.
        start[0] += 0.05;
        start[4] += 0.05;
        m.joint("free", BodyId::GROUND, body, Joint::free().starting_at(&start));
        m.close("held", BodyId::GROUND, body, joint.on_parent(there).on_child(here));
        let closed = assembled(&m);
        assert_eq!(
            (closed.degrees_of_freedom(), closed.redundant_conditions()),
            (freedom, 0),
            "{name}"
        );
        // Begin the tree where the loop has closed: compare energies instead of
        // places, which hold for every start.
        let mut run = simulator(&closed, precise(1e-9));
        advance(&mut run, 0.0);
        let before = closed.energy(&state(&closed, &run)).unwrap();
        advance(&mut run, 0.5);
        let after = state(&closed, &run);
        let now = closed.energy(&after).unwrap();
        near(now.0 + now.1, before.0 + before.1, 1e-6);
        assert!(freedom == 0 || now.0 > 1e-3, "{name}: {now:?}");
        // The tree reaches the same place, and moves there with the same speed.
        let pose = closed.pose(&after, body).unwrap();
        let found = tree.inverse_kinematics(&tree.start(), &[Target::frame(body, &pose)]).unwrap();
        assert!(found.distance < 1e-6 && found.angle < 1e-6, "{name}: {found:?}");
    }
}

/// Lifting a flat parallelogram takes the weight of its bars, m g dz/dq, also
/// very close to the position where it can fold in two ways. In that position,
/// nothing is certain.
#[test]
fn efforts_are_right_near_a_branching_position() {
    let mut m = Mechanism::new("parallelogram");
    let bar = |length: f64| {
        let shape = MassProperties::block(length, [length, 0.02, 0.02]);
        shape.placed(&Frame::at([length / 2.0, 0.0, 0.0]))
    };
    let (a, b, c) = (m.body("a", bar(0.3)), m.body("b", bar(1.0)), m.body("c", bar(0.3)));
    let hinge = |x: f64, start: f64| {
        let axis = Joint::revolute([0.0, -1.0, 0.0]);
        axis.on_parent(Frame::at([x, 0.0, 0.0])).starting_at(&[start])
    };
    let pi = std::f64::consts::PI;
    let motor = m.joint("motor", BodyId::GROUND, a, hinge(0.0, 0.5));
    m.joint("knee", a, b, hinge(0.3, -0.5));
    m.joint("heel", b, c, hinge(1.0, 0.5 + pi));
    let end = Joint::revolute(Y).on_parent(Frame::at([0.3, 0.0, 0.0]));
    m.close("bearing", c, BodyId::GROUND, end.on_child(Frame::at([1.0, 0.0, 0.0])));
    m.port(motor);
    let own = assembled(&m);
    assert_eq!(own.independent_velocities(), [0]);
    let at = |q: f64| State { positions: vec![q, -q, q + pi], velocities: vec![0.0; 3] };
    // The cranks have their centres at half of the height, the coupler at all.
    let weight = 9.806_65 * (0.3 * 0.15 + 1.0 * 0.3 + 0.3 * 0.15);
    for q in [0.5, 1e-3, 1e-5, 1e-6, 1e-7] {
        let found = own.inverse_dynamics(&at(q), &[0.0; 3]).unwrap();
        all_near(&found, &[weight * q.cos(), 0.0, 0.0], 1e-7);
    }
    for error in [
        own.inverse_dynamics(&at(0.0), &[0.0; 3]).unwrap_err(),
        own.forward_dynamics(&at(0.0), &[0.0; 3]).unwrap_err(),
    ] {
        assert!(error.message.contains("lock or branch"), "{error}");
    }
}

/// A small ball on a long rod starts far from where the rod fits.
#[test]
fn long_rods_reach_small_bodies() {
    for (radius, length) in [(1e-3, 2.0), (1e-4, 100.0)] {
        let mut m = Mechanism::new("plumb");
        let bob = m.body("bob", MassProperties::sphere(1.0, radius));
        let start = [0.0, 0.0, -0.4 * length, 1.0, 0.0, 0.0, 0.0];
        m.joint("free", BodyId::GROUND, bob, Joint::free().starting_at(&start));
        m.rod("rod", (BodyId::GROUND, [0.0; 3]), (bob, [0.0; 3]), length);
        let place = assembled(&m).start().positions;
        near(place[2], -length, 1e-9 * length);
    }
}

#[test]
fn tiny_gaps_are_not_shown_as_zero() {
    let mut m = Mechanism::new("tight");
    let arm = m.body("arm", MassProperties::cylinder(1.0, 0.02, 0.5));
    m.joint("hinge", BodyId::GROUND, arm, Joint::revolute(Y));
    let short = 0.5 - 1e-9;
    m.rod("strut", (arm, [0.5, 0.0, 0.0]), (BodyId::GROUND, [1.0, 0.0, 0.0]), short);
    let message = text(&m.assemble().unwrap_err());
    assert!(message.contains("a gap of 1.0e-6 mm remains"), "{message}");
}
