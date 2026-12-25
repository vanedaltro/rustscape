//! Contact with friction.

mod common;

use common::{advance, all_near, assembled, march, near, precise, simulator, state, text};
use rustscape_multibody::{BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape};

const G: f64 = 9.806_65;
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

#[test]
fn unsupported_pairs_are_refused_with_their_names() {
    let mut m = Mechanism::new("pair");
    let size = [0.1; 3];
    let block = m.body("block", MassProperties::block(1.0, size));
    m.joint("free", BodyId::GROUND, block, Joint::free());
    let flat = Shape::Hull { corners: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] };
    let solid = Shape::Block { size };
    let attempt = |a: &Shape, b: &Shape| {
        let mut m = m.clone();
        m.contact("pair", (BodyId::GROUND, a.clone()), (block, b.clone()), Contact::default());
        m.assemble().map(|_| ()).map_err(|errors| text(&errors))
    };
    let message = attempt(&Shape::Plane, &Shape::Plane).unwrap_err();
    assert!(message.contains("contact between a plane and a plane"), "{message}");
    // A plane touches corners, but a block needs an inside.
    assert_eq!(attempt(&Shape::Plane, &flat), Ok(()));
    let message = attempt(&solid, &flat).unwrap_err();
    assert!(message.contains("contact between a block and a hull"), "{message}");
}

/// A ball that hits a soft block sinks in deeper than its radius. It
/// swings on a spring until it is thrown back, k d^2 / 2 = m g (h + d).
#[test]
fn a_ball_can_sink_into_a_shape_and_returns() {
    let (radius, stiffness) = (0.02, 1e3);
    for shape in
        [Shape::Block { size: [1.0, 1.0, 0.2] }, Shape::Cylinder { radius: 0.5, height: 0.2 }]
    {
        let mut m = Mechanism::new("soft");
        let ball = m.body("ball", MassProperties::sphere(1.0, radius));
        // Its lowest point is 0.2 m above the top.
        let start = [0.1, 0.05, 0.1 + radius + 0.2, 1.0, 0.0, 0.0, 0.0];
        m.joint("free", BodyId::GROUND, ball, Joint::free().starting_at(&start));
        let contact = Contact { stiffness, braking: 0.0, ..Contact::smooth() };
        let sphere = Shape::Sphere { radius };
        m.contact("hit", (BodyId::GROUND, shape), (ball, sphere), contact);
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-8));
        let fall = (2.0 * 0.2 / G).sqrt();
        // From the start of the contact to the deepest point and back.
        let (rate, still) = ((stiffness / 1.0_f64).sqrt(), G / stiffness);
        let speed = G * fall;
        let deepest = still + (still * still + (speed / rate).powi(2)).sqrt();
        assert!(deepest > 2.0 * radius);
        let time = fall + ((-speed / (rate * still)).atan() + std::f64::consts::PI) / rate;
        advance(&mut run, time);
        near(run.value("m.hit.gap").unwrap(), -deepest, 1e-6);
        near(run.value("m.free.v3").unwrap(), 0.0, 1e-4);
        // Nothing was lost: it returns to where it began.
        let back = 2.0 * time;
        advance(&mut run, back);
        all_near(&state(&own, &run).positions[..3], &start[..3], 1e-5);
    }
}

/// A sliding ball hits the ground and begins to roll with 5/7 of its speed,
/// whatever the friction is, with the usual contact and tolerances.
#[test]
fn a_ball_that_falls_begins_to_roll() {
    let mut m = Mechanism::new("bowling");
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
    let start = [0.0, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0];
    let free = Joint::free().starting_at(&start).moving_at(&[0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.joint("free", BodyId::GROUND, ball, free);
    let sphere = Shape::Sphere { radius: 0.1 };
    m.contact("floor", (BodyId::GROUND, Shape::Plane), (ball, sphere), Contact::default());
    let own = assembled(&m);
    let mut run = simulator(&own, rustscape_solve::Settings::default());
    advance(&mut run, 1.0);
    let found = state(&own, &run).velocities;
    near(found[0], 0.5 * 5.0 / 7.0, 1e-6);
    near(found[4], 0.5 * 5.0 / 7.0 / 0.1, 1e-5);
}

/// A cylinder that is set down askew comes to rest on its end.
#[test]
fn a_cylinder_settles_on_its_end() {
    let mut m = Mechanism::new("tin");
    let tin = m.body("tin", MassProperties::cylinder(1.0, 0.1, 0.1));
    let start = [0.0, 0.0, 0.055, 1.0, 0.02, 0.0, 0.0];
    m.joint("free", BodyId::GROUND, tin, Joint::free().starting_at(&start));
    let shape = Shape::Cylinder { radius: 0.1, height: 0.1 };
    m.contact("floor", (BodyId::GROUND, Shape::Plane), (tin, shape), Contact::default());
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 1.0);
    let now = state(&own, &run);
    near(now.positions[2], 0.05, 1e-4);
    let up = own.pose(&now, tin).unwrap().rotation[2][2];
    assert!(up > 0.999_99, "{up}");
}
