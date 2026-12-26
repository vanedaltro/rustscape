//! Contact between solids with sides, edges and round surfaces.

mod common;

use common::{advance, all_near, assembled, march, near, precise, simulator, state, value};
use rustscape_multibody::{
    Assembled, BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape, Solid, State,
};
use rustscape_solve::{EventSource, Simulator};

const G: f64 = 9.806_65;

/// The top of a thick solid at the origin, tilted about y. The axis x points
/// down the slope.
fn slope(degrees: f64) -> Frame {
    Frame::identity().turned([0.0, 1.0, 0.0], degrees.to_radians())
}

fn ramp(degrees: f64) -> Solid {
    Shape::Block { size: [4.0, 1.0, 0.2] }.at(slope(degrees).moved([0.0, 0.0, -0.1]))
}

/// One body on a slope at a distance above it, and turned.
fn on_slope(
    (floor, frame): (Solid, Frame),
    (shape, mass): (Shape, MassProperties),
    start: [f64; 7],
    contact: Contact,
) -> Assembled {
    let mut m = Mechanism::new("slope");
    let body = m.body("b", mass);
    let joint = Joint::free().on_parent(frame).starting_at(&start);
    m.joint("j", BodyId::GROUND, body, joint);
    m.contact("c", (BodyId::GROUND, floor), (body, shape.at(Frame::identity())), contact);
    assembled(&m)
}

fn upright(height: f64) -> [f64; 7] {
    [0.0, 0.0, height, 1.0, 0.0, 0.0, 0.0]
}

/// With the axis z along the axis y of the slope.
fn lying(height: f64) -> [f64; 7] {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    [0.0, 0.0, height, half, -half, 0.0, 0.0]
}

/// The force on the second solid of a contact with a level normal.
fn force(run: &Simulator, contact: &str, normal: [f64; 3]) -> [f64; 3] {
    let push = value(run, &format!("{contact}.push"));
    let rub = ["x", "y", "z"].map(|axis| value(run, &format!("{contact}.rub_{axis}")));
    std::array::from_fn(|k| push * normal[k] + rub[k])
}

#[test]
fn a_stack_of_blocks_stays_on_a_slope() {
    let mut m = Mechanism::new("stack");
    let mut below = (BodyId::GROUND, ramp(20.0));
    let blocks = [([0.3, 0.2, 0.1], 3.0, 0.05), ([0.2, 0.2, 0.1], 2.0, 0.15)];
    for (k, (size, mass, height)) in blocks.into_iter().enumerate() {
        let body = m.body(&format!("b{k}"), MassProperties::block(mass, size));
        let joint = Joint::free().on_parent(slope(20.0)).starting_at(&upright(height));
        m.joint(&format!("j{k}"), BodyId::GROUND, body, joint);
        let solid = Shape::Block { size }.at(Frame::identity());
        let contact = Contact::with_friction(0.6);
        m.contact(&format!("c{k}"), below, (body, solid.clone()), contact);
        below = (body, solid);
    }
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 3.0);
    let now = state(&own, &run).positions;
    // Friction creeps with up to 10 um/s, and the force sinks in by 50 um.
    for (start, moved) in [(upright(0.05), &now[..7]), (upright(0.15), &now[7..])] {
        all_near(moved, &start, 1.5e-4);
    }
    // Each contact carries what is above it.
    let up = slope(20.0).direction(&[0.0, 0.0, 1.0]);
    all_near(&force(&run, "c0", up), &[0.0, 0.0, 5.0 * G], 1e-2);
    all_near(&force(&run, "c1", up), &[0.0, 0.0, 2.0 * G], 1e-2);
}

/// Distance down the slope after half a second for a body that starts at rest.
fn distance(floor: Solid, body: (Shape, MassProperties), start: [f64; 7], friction: f64) -> f64 {
    let contact = Contact::with_friction(friction);
    let own = on_slope((floor, slope(20.0)), body, start, contact);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 0.5);
    state(&own, &run).positions[0]
}

#[test]
fn blocks_slide_on_steep_slopes() {
    let size = [0.3, 0.2, 0.1];
    let block = (Shape::Block { size }, MassProperties::block(3.0, size));
    let angle = 20.0_f64.to_radians();
    let expected = 0.125 * G * (angle.sin() - 0.2 * angle.cos());
    near(distance(ramp(20.0), block.clone(), upright(0.05), 0.2), expected, 1e-3 * expected);
    // The same with hulls that have the corners of the blocks.
    let hull = |size: [f64; 3]| {
        let corner = |k: usize| {
            std::array::from_fn(|axis| if k >> axis & 1 == 1 { 0.5 } else { -0.5 } * size[axis])
        };
        Shape::Hull { corners: (0..8).map(corner).collect() }
    };
    let floor = hull([4.0, 1.0, 0.2]).at(slope(20.0).moved([0.0, 0.0, -0.1]));
    let moved = distance(floor, (hull(size), block.1), upright(0.05), 0.2);
    near(moved, expected, 1e-3 * expected);
}

/// Without sliding, a part of the weight turns the body: `a = g sin / (1 + I / m r^2)`.
#[test]
fn round_bodies_roll_down_a_slope() {
    let (mass, radius, height) = (2.0, 0.1, 0.3);
    let cylinder = MassProperties::cylinder(mass, radius, height);
    let capsule = MassProperties::capsule(mass, radius, height);
    let ball = MassProperties::sphere(mass, radius);
    let shapes = [
        (Shape::Cylinder { radius, height }, cylinder, 0.5),
        (
            Shape::Capsule { radius, height },
            capsule,
            capsule.inertia[2][2] / (mass * radius * radius),
        ),
        (Shape::Sphere { radius }, ball, 0.4),
    ];
    for (shape, mass, part) in shapes {
        let expected = 0.125 * G * 20.0_f64.to_radians().sin() / (1.0 + part);
        let moved = distance(ramp(20.0), (shape, mass), lying(radius), 0.6);
        near(moved, expected, 2e-3 * expected);
    }
}

/// A block tips over when its centre is no longer above its side.
#[test]
fn tall_blocks_tip_over_on_steep_slopes() {
    let size = [0.1, 0.1, 0.3];
    // The limit is atan(0.1 / 0.3) = 18.43 degrees.
    for (degrees, falls) in [(17.5, false), (19.5, true)] {
        let block = (Shape::Block { size }, MassProperties::block(1.0, size));
        let floor = (ramp(degrees), slope(degrees));
        let own = on_slope(floor, block, upright(0.15), Contact::with_friction(1.0));
        let mut run = simulator(&own, precise(1e-6));
        advance(&mut run, 0.8);
        let turned = 1.0 - state(&own, &run).positions[3];
        assert_eq!(turned > 0.01, falls, "{degrees}: {turned}");
        assert!(falls || turned < 1e-6, "{turned}");
    }
}

/// A beam across two rails, with the forces from the balance of moments.
#[test]
fn a_beam_rests_on_two_rails() {
    let rails = [
        Shape::Cylinder { radius: 0.05, height: 1.0 },
        Shape::Capsule { radius: 0.05, height: 1.0 },
        Shape::Block { size: [0.1, 0.1, 1.0] },
    ];
    let size = [1.0, 0.1, 0.06];
    for rail in rails {
        let mut m = Mechanism::new("beam");
        let body = m.body("b", MassProperties::block(4.0, size));
        m.joint("j", BodyId::GROUND, body, Joint::free().starting_at(&upright(0.08)));
        for (name, x) in [("left", -0.3), ("right", 0.2)] {
            // Along the axis y, with the top at 0.05 m.
            let frame = Frame::at([x, 0.0, 0.0]).turned([1.0, 0.0, 0.0], 90.0_f64.to_radians());
            let beam = Shape::Block { size }.at(Frame::identity());
            let rail = (BodyId::GROUND, rail.clone().at(frame));
            m.contact(name, rail, (body, beam), Contact::with_friction(0.5));
        }
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-6));
        advance(&mut run, 0.5);
        // The rail with sides touches along its width, so that the place of
        // the force is known within half of it.
        let slack = if matches!(rail, Shape::Block { .. }) { 0.1 } else { 1e-3 };
        near(value(&run, "left.push") + value(&run, "right.push"), 4.0 * G, 1e-3);
        near(value(&run, "left.push"), 4.0 * G * 0.4, 4.0 * G * slack);
    }
}

/// Edges that cross touch in one point.
#[test]
fn edges_carry_edges() {
    let size = [0.4, 0.1, 0.1];
    let eighth = std::f64::consts::FRAC_PI_4;
    let mut m = Mechanism::new("edges");
    let body = m.body("b", MassProperties::block(2.0, size));
    let height = 0.1 * std::f64::consts::SQRT_2;
    m.joint("j", BodyId::GROUND, body, Joint::prismatic([0.0, 0.0, 1.0]).starting_at(&[height]));
    let x = [1.0, 0.0, 0.0];
    let lower = Shape::Block { size }.at(Frame::identity().turned(x, eighth));
    let across = Frame::identity().turned([0.0, 0.0, 1.0], 2.0 * eighth).turned(x, eighth);
    let upper = Shape::Block { size }.at(across);
    m.contact("c", (BodyId::GROUND, lower), (body, upper), Contact::with_friction(0.5));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-7));
    advance(&mut run, 0.5);
    near(value(&run, "c.push"), 2.0 * G, 1e-4);
    near(value(&run, "c.gap"), -2.0 * G / 1e6, 1e-9);
}

/// A log in the groove between two others presses them apart: each carries
/// `W / (2 cos)` along the line between the axes.
#[test]
fn logs_lie_in_a_groove() {
    let (radius, height, apart) = (0.1, 0.5, 0.12);
    let logs = [
        (Shape::Cylinder { radius, height }, MassProperties::cylinder(5.0, radius, height)),
        (Shape::Capsule { radius, height }, MassProperties::capsule(5.0, radius, height)),
    ];
    let above = f64::sqrt(4.0 * radius * radius - apart * apart);
    for (log, mass) in logs {
        let mut m = Mechanism::new("logs");
        let body = m.body("b", mass);
        m.joint("j", BodyId::GROUND, body, Joint::free().starting_at(&lying(above)));
        for (name, x) in [("left", -apart), ("right", apart)] {
            let frame = Frame::at([x, 0.0, 0.0]).turned([1.0, 0.0, 0.0], 90.0_f64.to_radians());
            let below = Shape::Cylinder { radius, height: 1.0 }.at(frame);
            let log = (body, log.clone().at(Frame::identity()));
            m.contact(name, (BodyId::GROUND, below), log, Contact::smooth());
        }
        let own = assembled(&m);
        let mut run = simulator(&own, precise(1e-6));
        advance(&mut run, 0.5);
        let expected = 5.0 * G / (2.0 * above / (2.0 * radius));
        near(value(&run, "left.push"), expected, 1e-3 * expected);
        near(value(&run, "right.push"), expected, 1e-3 * expected);
    }
}

/// The equations agree with the recursive algorithm and another integrator.
#[test]
fn impacts_agree_with_another_method() {
    let size = [0.3, 0.2, 0.1];
    let block = (Shape::Block { size }, MassProperties::block(1.0, size));
    let round =
        (Shape::Cylinder { radius: 0.1, height: 0.2 }, MassProperties::cylinder(1.0, 0.1, 0.2));
    for (body, height) in [(block, 0.17), (round, 0.145)] {
        // Tilted, so that a corner or the rim touches first.
        let start = [0.0, 0.0, height, 0.95, 0.2, 0.2, 0.1];
        let contact = Contact { stiffness: 1e4, ..Contact::smooth() };
        let own = on_slope((ramp(0.0), Frame::identity()), body, start, contact);
        let mut run = simulator(&own, precise(1e-9));
        advance(&mut run, 0.15);
        let now = state(&own, &run);
        assert!(now.velocities[5].abs() + now.velocities[3].abs() > 0.1, "it did not touch");
        let other = march(&own, &[0.0; 6], 0.15, 6000);
        all_near(&now.positions, &other.positions, 1e-5);
    }
}

/// Bodies that fall on a corner come to rest, with their weight as the force.
#[test]
fn dropped_bodies_come_to_rest() {
    let corners = vec![
        [0.1, 0.0, 0.0],
        [-0.1, 0.05, 0.0],
        [0.0, 0.12, 0.01],
        [0.0, -0.11, 0.0],
        [0.01, 0.0, 0.1],
        [0.0, 0.02, -0.09],
    ];
    let size = [0.3, 0.2, 0.1];
    let bodies = [
        (Shape::Block { size }, MassProperties::block(1.0, size)),
        (Shape::Hull { corners }, MassProperties::sphere(1.0, 0.09)),
        (Shape::Capsule { radius: 0.05, height: 0.2 }, MassProperties::capsule(1.0, 0.05, 0.2)),
        (Shape::Cylinder { radius: 0.1, height: 0.2 }, MassProperties::cylinder(1.0, 0.1, 0.2)),
    ];
    let floors =
        [Shape::Block { size: [2.0, 2.0, 0.2] }, Shape::Cylinder { radius: 1.0, height: 0.2 }];
    for (k, body) in bodies.into_iter().enumerate() {
        let floor = floors[k % 2].clone().at(Frame::at([0.0, 0.0, -0.1]));
        let turn = Frame::identity().moved([0.05, 0.1, 0.35]).turned([1.0, 0.4, 0.2], 0.7);
        let contact = Contact::with_friction(0.5);
        let own = on_slope((floor, turn), body, upright(0.0), contact);
        let mut run = simulator(&own, precise(1e-5));
        advance(&mut run, 1.6);
        near(value(&run, "c.push"), G, 1e-2);
        let fast = state(&own, &run).velocities.iter().any(|speed| speed.abs() > 1e-3);
        assert!(!fast, "{:?}", state(&own, &run));
    }
}

/// The forces between solids have no potential, so that braking has to take
/// more energy than they can add.
#[test]
fn bounces_with_little_braking_add_no_energy() {
    let size = [0.3, 0.2, 0.1];
    let bodies = [
        (Shape::Block { size }, MassProperties::block(1.0, size)),
        (Shape::Cylinder { radius: 0.1, height: 0.2 }, MassProperties::cylinder(1.0, 0.1, 0.2)),
    ];
    for body in bodies {
        // Almost level, and far from it.
        for start in
            [[0.05, 0.03, 0.25, 1.0, 0.01, 0.0, 0.0], [0.05, 0.03, 0.25, 0.8, 0.5, 0.3, 0.1]]
        {
            let contact = Contact { stiffness: 1e4, braking: 0.1, ..Contact::smooth() };
            let own = on_slope((ramp(0.0), Frame::identity()), body.clone(), start, contact);
            let energy = |state: &State| {
                let (moving, high) = own.energy(state).unwrap();
                moving + high
            };
            let all = energy(&own.start());
            let mut least = all;
            for part in 1..=8 {
                let time = 0.1 * f64::from(part);
                let now = energy(&march(&own, &[0.0; 6], time, 1000 * part));
                assert!(now < all + 1e-3, "{now} J at {time} s, and {all} J at the start");
                least = least.min(now);
            }
            assert!(least < 0.9 * all, "it did not touch");
        }
    }
}

/// The accelerations, and the friction on the second body of the contact, do not
/// depend on which body is named first.
#[test]
fn the_order_of_bodies_does_not_matter() {
    let corners = vec![[0.1, 0.0, -0.1], [-0.1, 0.1, -0.1], [-0.1, -0.1, -0.1], [0.0, 0.0, 0.1]];
    let shapes = [
        Shape::Block { size: [0.2, 0.3, 0.1] },
        Shape::Cylinder { radius: 0.1, height: 0.2 },
        Shape::Cylinder { radius: 0.1, height: 0.2 },
        Shape::Capsule { radius: 0.05, height: 0.1 },
        Shape::Hull { corners },
    ];
    let contact = Contact { stiffness: 1e3, braking: 1.0, ..Contact::with_friction(0.4) };
    for (one, two) in (0..5).flat_map(|one| (0..5).map(move |two| (one, two))) {
        for turn in 0..4 {
            let angle = 0.7 * f64::from(turn);
            let results = [false, true].map(|swapped| {
                let mut m = Mechanism::new("m");
                let [a, b] = ["a", "b"].map(|name| m.body(name, MassProperties::sphere(1.0, 0.1)));
                let (sin, cos) = (0.5 * angle).sin_cos();
                let start = [0.02, 0.03, 0.05, cos, 0.6 * sin, 0.0, 0.8 * sin];
                let speed = [0.1, 0.2, -0.3, 0.3, 0.1, -0.1];
                m.joint("ja", BodyId::GROUND, a, Joint::free());
                m.joint(
                    "jb",
                    BodyId::GROUND,
                    b,
                    Joint::free().starting_at(&start).moving_at(&speed),
                );
                let (a, b) = ((a, shapes[one].clone()), (b, shapes[two].clone()));
                let (a, b) = if swapped { (b, a) } else { (a, b) };
                m.contact("c", a, b, contact);
                let own = assembled(&m);
                let moved = own.forward_dynamics(&own.start(), &[0.0; 12]).unwrap();
                let shown = (turn == 1).then(|| {
                    let mut run = simulator(&own, precise(1e-5));
                    advance(&mut run, 0.0);
                    ["c.gap", "c.push", "c.rub_x", "c.rub_y", "c.rub_z"].map(|k| value(&run, k))
                });
                (moved, shown)
            });
            let [(first, shown), (second, other)] = results;
            all_near(&first, &second, 1e-9);
            if let (Some([gap, push, x, y, z]), Some(other)) = (shown, other) {
                assert!(gap < 0.0 && push > 1.0 && x.hypot(y).hypot(z) > 0.1, "{shown:?}");
                all_near(&[gap, push, -x, -y, -z], &other, 1e-6);
            }
        }
    }
}

/// Two solids at the same place still push each other apart.
#[test]
fn solids_at_one_place_push_each_other() {
    let corners = vec![[0.1, 0.0, -0.1], [-0.1, 0.1, -0.1], [-0.1, -0.1, -0.1], [0.0, 0.0, 0.1]];
    let shapes = [
        Shape::Block { size: [0.2; 3] },
        Shape::Cylinder { radius: 0.1, height: 0.2 },
        Shape::Capsule { radius: 0.05, height: 0.1 },
        Shape::Hull { corners },
    ];
    for (one, two) in (0..4).flat_map(|one| (0..4).map(move |two| (one, two))) {
        let mut m = Mechanism::new("m");
        m.set_gravity([0.0; 3]);
        let bodies = ["a", "b"].map(|name| {
            let body = m.body(name, MassProperties::sphere(1.0, 0.1));
            m.joint(&format!("j{name}"), BodyId::GROUND, body, Joint::free());
            body
        });
        let contact = Contact { stiffness: 1e3, ..Contact::smooth() };
        m.contact("c", (bodies[0], shapes[one].clone()), (bodies[1], shapes[two].clone()), contact);
        let own = assembled(&m);
        let moved = own.forward_dynamics(&own.start(), &[0.0; 12]).unwrap();
        let size = moved[..3].iter().map(|x| x * x).sum::<f64>().sqrt();
        // Between 0.2 m for blocks and 0.0827 m for a capsule and the hull, whose
        // steepest side is 0.1 / sqrt(21) m from the origin.
        assert!((82.0..201.0).contains(&size), "{one} and {two}: {moved:?}");
        all_near(&moved[..3], &[-moved[6], -moved[7], -moved[8]], 1e-9);
    }
}

/// Without braking, the forces between solids can add energy; see
/// `bounces_with_little_braking_add_no_energy`.
#[test]
fn contacts_without_braking_are_reported() {
    let ball = || Shape::Sphere { radius: 0.1 };
    let block = || Shape::Block { size: [0.2; 3] };
    for (shape, braking, wanted) in
        [(block(), 0.0, true), (block(), 0.09, true), (block(), 0.1, false), (ball(), 0.0, false)]
    {
        let contact = Contact { braking, ..Contact::smooth() };
        let body = (shape, MassProperties::sphere(1.0, 0.1));
        let start = [0.0, 0.0, 0.3, 1.0, 0.0, 0.0, 0.0];
        let own = on_slope((ramp(0.0), Frame::identity()), body, start, contact);
        let found = own.warnings().iter().any(|own| own.code.as_deref() == Some("little-braking"));
        assert_eq!(found, wanted, "{:?}", own.warnings());
    }
}

#[test]
fn the_cause_of_an_event_is_readable() {
    let size = [0.2; 3];
    let body = (Shape::Block { size }, MassProperties::block(1.0, size));
    let start = [0.0, 0.0, 0.11, 1.0, 0.0, 0.0, 0.0];
    let own = on_slope((ramp(0.0), Frame::identity()), body, start, Contact::smooth());
    let mut run = simulator(&own, precise(1e-5));
    advance(&mut run, 0.1);
    let sources = run.event_sources();
    let found = |own: &EventSource| own.description.contains("c.gap");
    assert!(!sources.is_empty() && sources.iter().all(found), "{sources:?}");
}
