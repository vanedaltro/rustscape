//! An arm with two links, for which everything has a closed form.

mod common;

use common::{advance, all_near, assembled, near, precise, pushed, state, value};
use rustscape_multibody::{
    Assembled, BodyId, Frame, Joint, Limits, MassProperties, Mechanism, State, Target,
};

/// Lengths, masses and moments of inertia about the centres in the middle.
const L: [f64; 2] = [0.5, 0.4];
const M: [f64; 2] = [3.0, 2.0];
const I: [f64; 2] = [0.07, 0.03];
const G: f64 = 9.806_65;

/// The links move in the plane x-z, and angles grow from x to z.
fn arm() -> Mechanism {
    let mut m = Mechanism::new("arm");
    let link = |k: usize| {
        MassProperties::principal(M[k], [I[k]; 3]).placed(&Frame::at([L[k] / 2.0, 0.0, 0.0]))
    };
    let (upper, lower) = (m.body("upper", link(0)), m.body("lower", link(1)));
    let hinge = Joint::revolute([0.0, -1.0, 0.0]);
    let shoulder = m.joint("shoulder", BodyId::GROUND, upper, hinge.clone());
    let elbow = m.joint("elbow", upper, lower, hinge.on_parent(Frame::at([L[0], 0.0, 0.0])));
    m.port(shoulder);
    m.port(elbow);
    m
}

fn at(positions: [f64; 2], velocities: [f64; 2]) -> State {
    State { positions: positions.into(), velocities: velocities.into() }
}

/// The torques from the equations of Lagrange.
#[allow(clippy::many_single_char_names)]
fn torques([p, q]: [f64; 2], [v, w]: [f64; 2], [a, b]: [f64; 2]) -> [f64; 2] {
    let (c1, c2) = (L[0] / 2.0, L[1] / 2.0);
    let coupling = M[1] * L[0] * c2;
    let own = I[1] + M[1] * c2 * c2;
    let mixed = own + coupling * q.cos();
    let whole = I[0] + M[0] * c1 * c1 + own + M[1] * L[0] * L[0] + 2.0 * coupling * q.cos();
    let spin = coupling * q.sin();
    let (first, second) = (p.cos(), (p + q).cos());
    [
        whole * a + mixed * b - spin * (2.0 * v * w + w * w)
            + G * ((M[0] * c1 + M[1] * L[0]) * first + M[1] * c2 * second),
        mixed * a + own * b + spin * v * v + G * M[1] * c2 * second,
    ]
}

#[test]
fn inverse_dynamics_has_the_closed_form() {
    let own = assembled(&arm());
    for k in 0..20 {
        let x = f64::from(k);
        let (q, v, a) = ([0.7 * x, 2.0 - 0.9 * x], [x.sin(), 3.0 * x.cos()], [x - 9.0, 5.0 - x]);
        let found = own.inverse_dynamics(&at(q, v), &a).unwrap();
        all_near(&found, &torques(q, v, a), 1e-11);
        all_near(&own.forward_dynamics(&at(q, v), &found).unwrap(), &a, 1e-10);
    }
}

#[test]
fn inverse_kinematics_has_the_closed_form() {
    let own = assembled(&arm());
    let hand = own.mechanism().find_body("lower").unwrap();
    for (radius, angle) in [(0.6, 0.3), (0.35, 2.0), (0.89, -1.0), (0.11, 0.5)] {
        let (x, z) = (radius * f64::cos(angle), radius * f64::sin(angle));
        // From the triangle of both links and the way to the hand.
        let cos = (radius * radius - L[0] * L[0] - L[1] * L[1]) / (2.0 * L[0] * L[1]);
        for side in [1.0, -1.0] {
            let elbow = side * cos.acos();
            let shoulder = angle - (L[1] * elbow.sin()).atan2(L[0] + L[1] * elbow.cos());
            let target = Target::place(hand, [L[1], 0.0, 0.0], [x, 0.0, z]);
            let near_by = at([shoulder + 0.2, elbow - 0.15 * side], [0.0; 2]);
            let found = own.inverse_kinematics(&near_by, &[target]).unwrap();
            assert!(found.reached, "{found:?}");
            all_near(&found.state.positions, &[shoulder, elbow], 1e-8);
        }
    }
}

#[test]
fn targets_out_of_reach_give_the_nearest_position() {
    let own = assembled(&arm());
    let hand = own.mechanism().find_body("lower").unwrap();
    let target = Target::place(hand, [L[1], 0.0, 0.0], [0.6, 0.0, 0.8]);
    let found = own.inverse_kinematics(&at([0.3, 0.4], [0.0; 2]), &[target]).unwrap();
    assert!(!found.reached);
    near(found.distance, 0.1, 1e-6);

    // With a stop, the elbow can only bend one way.
    let mut m = arm();
    let elbow = m.find_joint("elbow").unwrap();
    let joint = m.joint_mut(elbow).unwrap();
    *joint = joint.clone().limited(Limits::new(0.0, 2.5));
    let own = assembled(&m);
    let target = Target::place(hand, [L[1], 0.0, 0.0], [0.5, 0.0, 0.3]);
    let found = own.inverse_kinematics(&at([1.0, 0.0], [0.0; 2]), &[target]).unwrap();
    assert!(found.reached && found.state.positions[1] > 0.0, "{found:?}");
}

/// A frame with an orientation, for an arm with six hinges.
#[test]
fn six_hinges_reach_any_frame() {
    let mut m = Mechanism::new("six");
    let mut last = BodyId::GROUND;
    let axes = [
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    for (k, axis) in axes.into_iter().enumerate() {
        let body = m.body(&format!("link{k}"), MassProperties::sphere(1.0, 0.05));
        let up = Frame::at([0.0, 0.0, 0.2]);
        m.joint(&format!("hinge{k}"), last, body, Joint::revolute(axis).on_parent(up));
        last = body;
    }
    let own: Assembled = assembled(&m);
    let state = |list: [f64; 6]| State { positions: list.into(), velocities: vec![0.0; 6] };
    let wanted = own.pose(&state([0.4, 0.7, 0.9, -0.5, 0.8, 1.2]), last).unwrap();
    let found = own.inverse_kinematics(&own.start(), &[Target::frame(last, &wanted)]).unwrap();
    assert!(found.reached, "{found:?}");
    let pose = own.pose(&found.state, last).unwrap();
    all_near(&pose.position, &wanted.position, 1e-8);
    all_near(&pose.rotation.concat(), &wanted.rotation.concat(), 1e-8);
}

/// The motor of a joint between two free bodies pushes both with opposite
/// torques, so that their common momentum does not change, and its work is all
/// the energy that they get.
#[test]
fn a_port_acts_on_both_bodies_and_balances_power() {
    let mut m = Mechanism::new("floating");
    m.set_gravity([0.0; 3]);
    let base = m.body("base", MassProperties::block(5.0, [0.4, 0.3, 0.2]));
    let link = MassProperties::block(1.0, [0.6, 0.05, 0.05]).placed(&Frame::at([0.3, 0.0, 0.0]));
    let link = m.body("link", link);
    m.joint("free", BodyId::GROUND, base, Joint::free());
    let place = Frame::at([0.2, 0.1, 0.1]);
    let joint = m.joint("joint", base, link, Joint::revolute([0.0, 1.0, 1.0]).on_parent(place));
    m.port(joint);
    let own = assembled(&m);
    let mut run = pushed(&own, &[("joint", 0.2)], precise(1e-9));
    advance(&mut run, 0.0);
    let begin = value(&run, "joint.q");
    advance(&mut run, 2.0);
    let now = state(&own, &run);
    let momentum = own.momentum(&now).unwrap();
    all_near(&momentum.angular, &[0.0; 3], 1e-7);
    all_near(&momentum.linear, &[0.0; 3], 1e-7);
    // The work of a constant torque is the torque times the angle.
    let work = 0.2 * (value(&run, "joint.q") - begin);
    near(own.energy(&now).unwrap().0, work, 1e-7);
    assert!(work > 0.1);
}
