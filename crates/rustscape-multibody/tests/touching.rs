//! Contact with friction.

mod common;

use common::{advance, all_near, assembled, march, near, precise, simulator, state, text};
use rustscape_multibody::{BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape};

const G: f64 = 9.80665;
/// 20 degrees.
const SLOPE: f64 = std::f64::consts::PI / 9.0;

/// A body on a slope that falls towards positive x. Its frame starts turned
/// with the slope, at a height above it where it rests.
fn on_slope(mass: MassProperties, shape: Shape, height: f64, contact: Contact) -> Mechanism {
    let mut m = Mechanism::new("slope");
    let body = m.body("body", mass);
    let slope = Frame::identity().turned([0.0, 1.0, 0.0], SLOPE);
    // The joint has the axes of the slope, so that x is along it.
    let free = Joint::free().on_parent(slope);
    let start = [0.0, 0.0, height, 1.0, 0.0, 0.0, 0.0];
    m.joint("free", BodyId::GROUND, body, free.starting_at(&start));
    m.contact("touch", (BodyId::GROUND, Shape::Plane.at(slope)), (body, shape), contact);
    m
}

/// How deep a contact is pressed by a force.
fn depth(force: f64, contact: &Contact) -> f64 {
    force / contact.stiffness
}

#[test]
fn a_block_stays_on_a_slope_with_enough_friction() {
    let size = [0.2, 0.2, 0.1];
    let contact = Contact::with_friction(0.6);
    // tan 20 degrees is 0.36. Four corners carry the weight.
    let height = 0.05 - depth(2.0 * G * SLOPE.cos() / 4.0, &contact);
    let m = on_slope(MassProperties::block(2.0, size), Shape::Block { size }, height, contact);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 0.0);
    advance(&mut run, 10.0);
    let moved = state(&own, &run).positions;
    assert!(moved[0].abs() < 1e-3 && moved[1].abs() < 1e-9, "{moved:?}");
    near(moved[2], height, 1e-5);
}

#[test]
fn a_block_slides_with_too_little_friction() {
    let size = [0.2, 0.2, 0.1];
    let contact = Contact::with_friction(0.2);
    let height = 0.05 - depth(2.0 * G * SLOPE.cos() / 4.0, &contact);
    let m = on_slope(MassProperties::block(2.0, size), Shape::Block { size }, height, contact);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 2.0);
    let expected = G * (SLOPE.sin() - 0.2 * SLOPE.cos());
    let found = state(&own, &run);
    // The creep velocity delays the friction by less than a millimetre.
    near(found.velocities[0], 2.0 * expected, 1e-3 * expected);
    near(found.positions[0], 2.0 * expected, 1e-3 * expected);
}

#[test]
fn a_ball_rolls_down_a_slope() {
    let contact = Contact::with_friction(0.5);
    let height = 0.05 - depth(0.3 * G * SLOPE.cos(), &contact);
    let ball = Shape::Sphere { radius: 0.05 };
    let m = on_slope(MassProperties::sphere(0.3, 0.05), ball, height, contact);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-7));
    advance(&mut run, 1.5);
    let found = state(&own, &run);
    let speed = 5.0 / 7.0 * G * SLOPE.sin() * 1.5;
    near(found.velocities[0], speed, 1e-3 * speed);
    // It rolls about y without sliding.
    let own = own.velocity(&found, m.find_body("body").unwrap(), [0.0; 3]).unwrap();
    let forward = own[0].hypot(own[2]);
    let spin =
        (found.velocities[3].powi(2) + found.velocities[4].powi(2) + found.velocities[5].powi(2))
            .sqrt();
    near(spin * 0.05, forward, 1e-3 * forward);
}

/// The solver and the direct algorithm agree while a tumbling capsule falls on
/// the ground and a ball hits it.
#[test]
fn equations_and_algorithm_agree_in_contact() {
    let mut m = Mechanism::new("falling");
    let (radius, height) = (0.05, 0.2);
    let rod = m.body("rod", MassProperties::capsule(1.0, radius, height));
    let ball = m.body("ball", MassProperties::sphere(0.5, 0.06));
    let start = [0.0, 0.0, 0.2, 0.8, 0.0, 0.6, 0.0];
    m.joint("rod_free", BodyId::GROUND, rod, Joint::free().starting_at(&start));
    let start = [0.02, 0.01, 0.4, 1.0, 0.0, 0.0, 0.0];
    let free = Joint::free().starting_at(&start).moving_at(&[0.0, 0.0, -1.0, 3.0, 0.0, 0.0]);
    m.joint("ball_free", BodyId::GROUND, ball, free);
    // Soft, so that the simple method can follow with moderate steps.
    let soft = Contact { stiffness: 2e4, braking: 0.5, creep: 0.01, ..Contact::with_friction(0.4) };
    let capsule = || Shape::Capsule { radius, height };
    m.contact("floor", (BodyId::GROUND, Shape::Plane), (rod, capsule()), soft);
    m.contact(
        "ball_floor",
        (BodyId::GROUND, Shape::Plane),
        (ball, Shape::Sphere { radius: 0.06 }),
        soft,
    );
    m.contact("hit", (ball, Shape::Sphere { radius: 0.06 }), (rod, capsule()), soft);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-9));
    advance(&mut run, 0.25);
    let expected = march(&own, &[0.0; 12], 0.25, 10_000);
    let found = state(&own, &run);
    all_near(&found.positions, &expected.positions, 1e-5);
    // The ball did hit the rod: it would be lower otherwise.
    let fallen = 0.4 - 0.25 - G / 2.0 * 0.0625;
    assert!(found.positions[9] > fallen + 0.05, "{found:?}");
}

/// Pushing down on one side of a block shows that each corner acts where it is.
#[test]
fn unsupported_pairs_are_refused_with_their_names() {
    let mut m = Mechanism::new("pair");
    let size = [0.1; 3];
    let block = m.body("block", MassProperties::block(1.0, size));
    m.joint("free", BodyId::GROUND, block, Joint::free());
    let solid = Shape::Block { size };
    m.contact("pair", (BodyId::GROUND, solid.clone()), (block, solid), Contact::default());
    let message = text(&m.assemble().unwrap_err());
    assert!(message.contains("contact between a block and a block"), "{message}");
}
