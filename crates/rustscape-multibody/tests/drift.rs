//! The memory of the water keeps level axes while its body tilts, so that it
//! does not push a body that heaves and pitches in waves to one side.
#![allow(clippy::many_single_char_names)]

mod common;

use common::{advance, all_near, assembled, near, precise, simulator, text, value};
use rustscape_multibody::{
    BodyId, Buoyancy, Frame, Joint, MassProperties, Mechanism, Memory, Waves,
};
use rustscape_waves::{Harmonic, Sea, SeaOptions};

const G: f64 = 9.80665;
const GROUND: BodyId = BodyId::GROUND;
const UP: [f64; 3] = [0.0, 0.0, 1.0];

type Rows = Vec<Vec<f64>>;

fn diagonal(own: [f64; 6]) -> Rows {
    (0..6).map(|i| (0..6).map(|k| if i == k { own[k] } else { 0.0 }).collect()).collect()
}

/// A damping without states.
fn damping(body: BodyId, frame: Frame, own: [f64; 6]) -> Memory {
    Memory::new(&[(body, frame)], vec![], vec![], vec![Vec::new(); 6], diagonal(own))
}

/// The converter RM3 drifted by some metres a minute against the waves, because
/// the memory turned its force on heave with the pitch of the float: the mean of
/// their product is not zero, although each has none. Here the waves, the lift
/// and the memory have no part to the side, so nothing may move there.
#[test]
fn a_body_that_heaves_and_pitches_is_not_pushed_to_the_side() {
    let mut m = Mechanism::new("float");
    let hull = m.body("hull", MassProperties::principal(1000.0, [900.0, 800.0, 700.0]));
    m.joint("free", GROUND, hull, Joint::free());
    let stiffness = diagonal([0.0, 0.0, 9e3, 7e3, 7e3, 0.0]);
    m.buoyancy("lift", Buoyancy::new(hull, Frame::identity(), stiffness).lifting(1000.0 * G));
    // One state that follows heave, and a damping of heave and pitch.
    let part = |x: f64| (0..6).map(|k| if k == 2 { x } else { 0.0 }).collect::<Vec<f64>>();
    let back = part(1000.0).into_iter().map(|x| vec![x]).collect();
    let loss = diagonal([0.0, 0.0, 900.0, 0.0, 600.0, 0.0]);
    let seat = (hull, Frame::identity());
    m.memory("wake", Memory::new(&[seat], vec![vec![-1.0]], vec![part(1.0)], back, loss));
    let sea = Sea::regular(0.4, 3.0, &SeaOptions::default()).unwrap();
    let wave = |amplitude: f64, phase: f64| {
        let frequency = sea.waves[0].frequency;
        vec![Harmonic { frequency, amplitude, phase }]
    };
    let still = || wave(0.0, 0.0);
    let forces = [still(), still(), wave(1500.0, 0.3), still(), wave(900.0, -1.2), still()];
    m.waves("sea", Waves::new(&sea).pushing(&[(hull, [0.0; 3])], &forces));
    let mut run = simulator(&assembled(&m), precise(1e-9));
    let (mut heave, mut pitch) = (0.0_f64, 0.0_f64);
    for step in 1..=400 {
        advance(&mut run, 0.25 * f64::from(step));
        heave = heave.max(value(&run, "free.q3").abs());
        pitch = pitch.max(2.0 * value(&run, "free.Q2").abs());
    }
    assert!(heave > 0.15 && pitch > 0.15, "{heave} {pitch}");
    let way = value(&run, "free.q1");
    // With axes that tilt, this is several metres.
    assert!(way.abs() < 1e-6, "{way} m to the side");
}

/// The force of a damping for a body with a heading and a tilt.
#[test]
fn a_memory_turns_with_the_heading_only() {
    let (heading, tilt) = (0.7_f64, 0.4_f64);
    let speed = [0.8, -0.3, 0.5, 0.2, 0.1, -0.4];
    let loss = [5.0, 2.0, 11.0, 3.0, 0.7, 1.9];
    // The same with gravity along another axis: `turn` takes z to there.
    for turn in [Frame::identity(), Frame::identity().turned([0.6, 0.8, 0.0], 1.9)] {
        for own in [Frame::identity(), Frame::identity().turned(UP, -0.9)] {
            let mut m = Mechanism::new("float");
            m.set_gravity(turn.direction(&[0.0, 0.0, -G]));
            let hull = m.body("hull", MassProperties::principal(1.0, [1.0; 3]));
            let free = Joint::free().on_parent(turn);
            m.joint("free", GROUND, hull, free);
            m.memory("wake", damping(hull, own, loss));
            let made = assembled(&m);
            let mut state = made.start();
            // First the tilt about a level axis, then the heading.
            let axis = [0.6, -0.8];
            let (s, c) = (0.5 * tilt).sin_cos();
            let (sh, ch) = (0.5 * heading).sin_cos();
            let q = [
                ch * c,
                s * (ch * axis[0] - sh * axis[1]),
                s * (ch * axis[1] + sh * axis[0]),
                sh * c,
            ];
            state.positions[3..7].copy_from_slice(&q);
            // Velocities of the joint: shifts along the parent, turns on the body.
            let pose = Frame::identity()
                .turned(UP, heading)
                .then(&Frame::identity().turned([axis[0], axis[1], 0.0], tilt));
            let inward = |v: [f64; 3]| pose.inverse().direction(&v);
            let (shift, spin) = ([speed[0], speed[1], speed[2]], [speed[3], speed[4], speed[5]]);
            state.velocities[..3].copy_from_slice(&shift);
            state.velocities[3..].copy_from_slice(&inward(spin));
            let found = made.forward_dynamics(&state, &[0.0; 6]).unwrap();

            let upright = Frame::identity().turned(UP, heading).then(&own);
            let force = |v: [f64; 3], first: usize| {
                let seen = upright.inverse().direction(&v);
                upright.direction(&std::array::from_fn(|k| -loss[first + k] * seen[k]))
            };
            let mut wanted = force(shift, 0);
            wanted[2] -= G;
            all_near(&found[..3], &wanted, 1e-12);
            // With equal moments of inertia, a turn has no moment of its own.
            all_near(&found[3..], &inward(force(spin, 3)), 1e-12);
        }
    }
}

/// A body that has turned over has no heading, and still finite forces.
#[test]
fn a_body_that_turns_over_has_finite_forces() {
    let mut m = Mechanism::new("flap");
    let flap = m.body("flap", MassProperties::principal(1.0, [1.0; 3]));
    m.joint("hinge", GROUND, flap, Joint::revolute([0.0, 1.0, 0.0]).moving_at(&[3.0]));
    m.memory("wake", damping(flap, Frame::identity(), [0.5; 6]));
    let mut run = simulator(&assembled(&m), precise(1e-8));
    advance(&mut run, 4.0);
    // The damping of this turn is the same about all axes.
    near(value(&run, "hinge.w"), 3.0 * (-2.0_f64).exp(), 1e-6);
    assert!(value(&run, "hinge.q") > 5.0);
}

#[test]
fn the_frame_of_a_memory_has_to_point_upwards_at_rest() {
    let made = |frame: Frame, floats: bool, start: f64| {
        let mut m = Mechanism::new("float");
        let hull = m.body("hull", MassProperties::principal(1.0, [1.0; 3]));
        let across = [0.0, 1.0, 0.0];
        m.joint("hinge", GROUND, hull, Joint::revolute(across).starting_at(&[start]));
        if floats {
            let stiffness = diagonal([0.0, 0.0, 1.0, 1.0, 1.0, 0.0]);
            m.buoyancy("lift", Buoyancy::new(hull, Frame::identity(), stiffness));
        }
        m.memory("wake", damping(hull, frame, [1.0; 6]));
        m.assemble().map(|_| ()).map_err(|errors| text(&errors))
    };
    let turned = |angle: f64| Frame::identity().turned([0.0, 1.0, 0.0], angle);
    // A tilt at the start is no mistake.
    assert!(made(Frame::identity(), true, 1.0).is_ok());
    assert!(made(Frame::identity(), false, 1.0).is_ok());
    let found = made(turned(0.1), true, 0.0).unwrap_err();
    assert!(found.contains("the axis z of `wake` does not point upwards"), "{found}");
    assert!(found.contains("`hull` is at rest"), "{found}");
    assert!(made(turned(1.6), false, 0.0).is_err());
}

/// The same about the vertical. In waves from one side, a body that is longer than
/// wide sways and yaws. Its memory must then keep the heading for which the
/// forces of the waves are given. Here nothing pushes along x.
#[test]
fn a_body_that_sways_and_yaws_in_waves_is_not_pushed_ahead() {
    for heading in [0.0, 0.5] {
        let mut m = Mechanism::new("barge");
        let hull = m.body("hull", MassProperties::principal(1000.0, [900.0, 800.0, 700.0]));
        let start = Frame::identity().turned(UP, heading);
        m.joint("free", GROUND, hull, Joint::free().on_parent(start));
        let stiffness = diagonal([0.0, 0.0, 9e3, 7e3, 7e3, 5e3]);
        let lift = Buoyancy::new(hull, Frame::identity(), stiffness).resting_at(start);
        m.buoyancy("lift", lift.lifting(1000.0 * G));
        m.memory("wake", damping(hull, Frame::identity(), [0.0, 900.0, 0.0, 0.0, 0.0, 600.0]));
        let sea = Sea::regular(0.4, 3.0, &SeaOptions::default()).unwrap();
        let aside = start.direction(&[0.0, 1.0, 0.0]);
        let wave = |amplitude: f64, phase: f64| {
            let frequency = sea.waves[0].frequency;
            vec![Harmonic { frequency, amplitude, phase }]
        };
        let still = || wave(0.0, 0.0);
        let forces = [
            wave(1500.0 * aside[0], 0.3),
            wave(1500.0 * aside[1], 0.3),
            still(),
            still(),
            still(),
            wave(900.0, -1.2),
        ];
        m.waves("sea", Waves::new(&sea).pushing(&[(hull, [0.0; 3])], &forces));
        let mut run = simulator(&assembled(&m), precise(1e-9));
        let mut yaw = 0.0_f64;
        for step in 1..=400 {
            advance(&mut run, 0.25 * f64::from(step));
            yaw = yaw.max(2.0 * value(&run, "free.Q3").abs());
        }
        assert!(yaw > 0.1, "{yaw}");
        // The coordinates of the joint are along the axes of rest.
        let way = value(&run, "free.q1");
        assert!(way.abs() < 1e-6, "{way} m ahead");
    }
}
