//! Forward and inverse dynamics of trees.

mod common;

use common::{advance, all_near, assembled, kinds, march, near, precise, pushed, state, value};
use rustscape_multibody::{BodyId, Frame, Joint, Law, Limits, MassProperties, Mechanism, State};

const I1: [[f64; 3]; 3] = [[0.03, 0.002, -0.001], [0.002, 0.025, 0.003], [-0.001, 0.003, 0.02]];
const I2: [[f64; 3]; 3] = [[0.011, -0.001, 0.0], [-0.001, 0.012, 0.0005], [0.0, 0.0005, 0.006]];

/// A free trunk with a turning and sliding arm and a pendulum in two hinges.
fn tree() -> Mechanism {
    let mass = |mass, centre, inertia| MassProperties { mass, centre, inertia };
    let mut m = Mechanism::new("tree");
    let trunk = m.body("trunk", mass(2.0, [0.01, 0.02, -0.03], I1));
    let arm = m.body("arm", mass(1.0, [0.2, 0.0, 0.05], I2));
    let tool = m.body("tool", mass(0.5, [0.0, 0.1, 0.0], I1));
    let bob = m.body("bob", mass(0.8, [0.0, 0.0, -0.2], I2));
    let free = Joint::free().on_parent(Frame::at([0.1, 0.2, 0.3]));
    m.joint("free", BodyId::GROUND, trunk, free);
    let place = Frame::at([0.3, 0.0, 0.1]).turned([0.0, 0.0, 1.0], 0.7);
    let shoulder =
        m.joint("shoulder", trunk, arm, Joint::revolute([1.0, 2.0, 0.5]).on_parent(place));
    let place = Frame::at([0.4, 0.0, 0.0]).turned([1.0, 0.0, 0.0], -0.4);
    let slide = m.joint("slide", arm, tool, Joint::prismatic([0.0, 1.0, -1.0]).on_parent(place));
    let cardan = Joint::universal([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let cardan = m.joint("cardan", trunk, bob, cardan.on_parent(Frame::at([-0.3, 0.1, 0.0])));
    m.port(shoulder);
    m.port(slide);
    m.port_on("cardan_x", cardan, 0);
    m.port_on("cardan_y", cardan, 1);
    m
}

fn tree_state() -> State {
    let size = (0.04_f64 + 0.16 + 0.01 + 0.64).sqrt();
    let quaternion = [0.8, 0.2, -0.4, 0.1].map(|x| x / size);
    let mut positions = vec![0.05, -0.1, 0.2];
    positions.extend(quaternion);
    positions.extend([0.6, 0.15, -0.5, 0.9]);
    State { positions, velocities: vec![0.3, -0.2, 0.1, 0.5, -0.7, 0.9, 1.1, -0.4, 0.8, -1.3] }
}

/// The expected numbers come from the program pinocchio 4.1.0 for the same
/// tree.
#[test]
fn a_tree_agrees_with_another_program() {
    let own = assembled(&tree());
    assert_eq!(own.degrees_of_freedom(), 10);
    let state = tree_state();
    let efforts = [1.0, -2.0, 3.0, 0.1, 0.2, -0.3, 0.7, -0.6, 0.25, -0.15];
    let expected = [
        0.418519997499716,
        -1.07930662106172,
        -8.61060009867049,
        -0.480815921722596,
        0.1045815629849,
        2.75306788988317,
        10.9032593046108,
        -4.46055587215743,
        18.1913292727293,
        0.452160616067024,
    ];
    let found = own.forward_dynamics(&state, &efforts).unwrap();
    all_near(&found, &expected, 1e-11);
    all_near(&own.inverse_dynamics(&state, &found).unwrap(), &efforts, 1e-11);

    let wanted: Vec<f64> = (0..10).map(|k| 0.1 * f64::from(k) - 0.4).collect();
    let expected = [
        -1.79708753618015,
        -0.964601193086534,
        41.2823769438739,
        2.64936373027026,
        -2.76327728214498,
        -2.81189152887107,
        -2.97460892897109,
        -4.08362639832774,
        0.080150338513771,
        0.022742131791699,
    ];
    all_near(&own.inverse_dynamics(&state, &wanted).unwrap(), &expected, 1e-11);

    let (kinetic, potential) = own.energy(&state).unwrap();
    near(kinetic, 0.6618498919063638, 1e-13);
    near(potential, 23.09988816683043, 1e-12);
    let momentum = own.momentum(&state).unwrap();
    all_near(
        &momentum.angular,
        &[0.32752199199950655, -0.09987318130313005, -0.1236955700648737],
        1e-12,
    );
    all_near(
        &momentum.linear,
        &[0.9820370020202444, -0.6589162177632216, 0.3736376861207764],
        1e-12,
    );
    let poses = own.poses(&state).unwrap();
    all_near(&poses[3].position, &[0.415206106900946, 0.45053179070497, 0.805181536462614], 1e-13);
    all_near(
        &poses[4].rotation.concat(),
        &[
            0.999595907863053,
            0.0080340039501206,
            -0.0272667519878715,
            -0.0078665643577287,
            0.999949572775836,
            0.00624252117565107,
            0.0273155294410407,
            -0.0060255029625905,
            0.999608701025258,
        ],
        1e-13,
    );
}

/// The equations in the solver and the direct algorithm move alike, with
/// springs, damping, friction, stops and efforts at the ports.
#[test]
fn equations_and_algorithm_agree() {
    let mut m = tree();
    let State { positions, velocities } = tree_state();
    let laws = [
        ("shoulder", Law { stiffness: 3.0, rest: 0.2, damping: 0.1, ..Law::default() }),
        ("slide", Law { stiffness: 80.0, damping: 0.5, friction: 0.02, ..Law::default() }),
    ];
    for (name, law) in laws {
        let id = m.find_joint(name).unwrap();
        let joint = m.joint_mut(id).unwrap();
        *joint = joint.clone().with(0, law);
    }
    let mut first = 0;
    let mut speed = 0;
    for (name, q, v) in [("free", 7, 6), ("shoulder", 1, 1), ("slide", 1, 1), ("cardan", 2, 2)] {
        let id = m.find_joint(name).unwrap();
        let joint = m.joint_mut(id).unwrap();
        let own = joint.clone().starting_at(&positions[first..first + q]);
        *joint = own.moving_at(&velocities[speed..speed + v]);
        if name == "cardan" {
            *joint = joint.clone().limited(Limits { stiffness: 50.0, ..Limits::new(-1.0, 1.0) });
        }
        (first, speed) = (first + q, speed + v);
    }
    let own = assembled(&m);
    let efforts = [("shoulder", 0.7), ("slide", -0.6), ("cardan_x", 0.25), ("cardan_y", -0.15)];
    let mut run = pushed(&own, &efforts, precise(1e-9));
    advance(&mut run, 0.0);
    all_near(&state(&own, &run).positions, &positions, 1e-12);
    advance(&mut run, 1.0);
    let found = state(&own, &run);
    let list = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.7, -0.6, 0.25, -0.15];
    let expected = march(&own, &list, 1.0, 4000);
    all_near(&found.positions, &expected.positions, 1e-6);
    all_near(&found.velocities, &expected.velocities, 1e-5);
    near(value(&run, "shoulder.t"), 0.7, 1e-12);
}

/// The rank of the velocities that single motions give a body is the number of
/// ways in which the joint lets it move.
#[test]
fn joints_have_their_degrees_of_freedom() {
    for (name, joint, freedom) in kinds() {
        let mut m = Mechanism::new("one");
        let body = m.body("body", MassProperties::block(1.0, [0.1, 0.2, 0.3]));
        m.joint("joint", BodyId::GROUND, body, joint.clone());
        let own = assembled(&m);
        assert_eq!(
            (joint.degrees_of_freedom(), own.degrees_of_freedom()),
            (freedom, freedom),
            "{name}"
        );
        let start = own.start();
        assert_eq!(start.velocities.len(), freedom);
        let columns: Vec<Vec<f64>> = (0..freedom)
            .map(|k| {
                let mut state = start.clone();
                state.velocities[k] = 1.0;
                // Three points that are not on a line show every motion.
                let points = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
                points.iter().flat_map(|p| own.velocity(&state, body, *p).unwrap()).collect()
            })
            .collect();
        assert_eq!(rank(columns), freedom, "{name}");
    }
}

fn rank(mut rows: Vec<Vec<f64>>) -> usize {
    let mut rank = 0;
    for column in 0..9 {
        let size = |row: &Vec<f64>| row[column].abs();
        let best = (rank..rows.len()).max_by(|a, b| size(&rows[*a]).total_cmp(&size(&rows[*b])));
        let Some(best) = best.filter(|k| size(&rows[*k]) > 1e-9) else { continue };
        rows.swap(rank, best);
        let pivot = rows[rank].clone();
        for row in &mut rows[rank + 1..] {
            let factor = row[column] / pivot[column];
            row.iter_mut().zip(&pivot).for_each(|(x, p)| *x -= factor * p);
        }
        rank += 1;
    }
    rank
}

/// For a chain, the time of the algorithm and the number of variables in the
/// equations grow like the number of bodies.
#[test]
fn long_chains_stay_cheap() {
    let chain = |count: usize| {
        let mut m = Mechanism::new("chain");
        let link = MassProperties::cylinder(0.1, 0.01, 0.1).placed(&Frame::at([0.0, 0.0, -0.05]));
        let mut last = BodyId::GROUND;
        for k in 0..count {
            let body = m.body(&format!("link{k}"), link);
            let axis = if k % 2 == 0 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
            let joint = Joint::revolute(axis).on_parent(Frame::at([0.0, 0.0, -0.1]));
            m.joint(&format!("hinge{k}"), last, body, joint.starting_at(&[0.01]));
            last = body;
        }
        assembled(&m)
    };
    let time = |count: usize| {
        let own = chain(count);
        let (start, efforts) = (own.start(), vec![0.0; count]);
        let once = || {
            let begin = std::time::Instant::now();
            own.forward_dynamics(&start, &efforts).unwrap();
            begin.elapsed().as_secs_f64()
        };
        (0..9).map(|_| once()).fold(f64::INFINITY, f64::min)
    };
    let (short, long) = (time(200), time(1600));
    // Eight times the bodies. A quadratic algorithm would need 64 times as long.
    assert!(long < 24.0 * short, "{short} and {long}");
}
