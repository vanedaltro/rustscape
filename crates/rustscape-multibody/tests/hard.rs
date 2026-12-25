//! Motions that are hard to follow, at tight tolerances.

mod common;

use common::{advance, assembled, near, precise, pushed, simulator, state, text};
use rustscape_multibody::{
    Assembled, BodyId, Contact, Frame, Joint, MassProperties, Mechanism, Shape,
};
use rustscape_solve::Simulator;

/// Four bars in a loop: crank, coupler, rocker and the distance of the bearings.
/// The angles are those between one bar and the next.
fn four_bars([crank, coupler, rocker, ground]: [f64; 4], starts: [f64; 3]) -> Assembled {
    let mut m = Mechanism::new("four_bars");
    let bar = |length: f64| {
        let mass = MassProperties::block(length, [length, 0.02, 0.02]);
        mass.placed(&Frame::at([length / 2.0, 0.0, 0.0]))
    };
    let (a, b, c) = (
        m.body("crank", bar(crank)),
        m.body("coupler", bar(coupler)),
        m.body("rocker", bar(rocker)),
    );
    let hinge = |at: f64, start: f64| {
        let axis = Joint::revolute([0.0, -1.0, 0.0]);
        axis.on_parent(Frame::at([at, 0.0, 0.0])).starting_at(&[start])
    };
    let motor = m.joint("motor", BodyId::GROUND, a, hinge(0.0, starts[0]));
    m.joint("knee", a, b, hinge(crank, starts[1]));
    m.joint("heel", b, c, hinge(coupler, starts[2]));
    let end = Joint::revolute([0.0, 1.0, 0.0]);
    let end = end.on_parent(Frame::at([rocker, 0.0, 0.0])).on_child(Frame::at([ground, 0.0, 0.0]));
    m.close("bearing", c, BodyId::GROUND, end);
    m.port(motor);
    assembled(&m)
}

/// The energy of all bodies in joules.
fn energy(own: &Assembled, run: &Simulator) -> f64 {
    let (kinetic, potential) = own.energy(&state(own, run)).unwrap();
    kinetic + potential
}

/// Without friction, the energy is the work of the motor. The crank turns
/// quicker and quicker.
#[test]
fn a_driven_loop_without_damping_keeps_its_energy_at_a_tight_tolerance() {
    let own = four_bars([0.3, 0.9, 0.7, 1.0], [0.4, 0.4, -1.8]);
    let mut run = pushed(&own, &[("motor", 6.0)], precise(1e-9));
    advance(&mut run, 0.0);
    let (energy_before, angle_before) = (energy(&own, &run), state(&own, &run).positions[0]);
    advance(&mut run, 1.9);
    let turned = state(&own, &run).positions[0] - angle_before;
    assert!(turned > 50.0, "{turned}");
    near(energy(&own, &run) - energy_before, 6.0 * turned, 2e-4);
}

/// A parallelogram whose bars all lie in one line can go on as a parallelogram
/// or with crossed bars. Nothing in the model decides this.
#[test]
fn a_loop_that_can_go_on_in_two_ways_says_so() {
    let own = four_bars([0.3, 1.0, 0.3, 1.0], [0.5, -0.5, 0.5 + std::f64::consts::PI]);
    let mut run = simulator(&own, precise(1e-8));
    let error = text(&run.advance(1.0).unwrap_err());
    assert!(error.contains("stop being independent here"), "{error}");
    let angle = state(&own, &run).positions[0];
    assert!(angle.sin().abs() < 0.02, "{angle}");
    assert!(run.statistics().steps < 10_000, "{}", run.statistics().steps);
}

/// A ball that falls while it moves sideways slides and hops until it rolls. The
/// friction at its lowest point leaves the angular momentum about that point as
/// it is, so that 5/7 of the speed stay for a full ball.
#[test]
fn a_ball_that_falls_sideways_rolls_in_the_end() {
    let mut m = Mechanism::new("bowling");
    let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
    let start = [0.0, 0.0, 0.5, 1.0, 0.0, 0.0, 0.0];
    let free = Joint::free().starting_at(&start).moving_at(&[0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
    m.joint("free", BodyId::GROUND, ball, free);
    let shapes = ((BodyId::GROUND, Shape::Plane), (ball, Shape::Sphere { radius: 0.1 }));
    m.contact("floor", shapes.0, shapes.1, Contact::with_friction(0.4));
    let own = assembled(&m);
    let mut settings = precise(1e-8);
    settings.absolute_tolerance = 1e-10;
    let mut run = simulator(&own, settings);
    advance(&mut run, 2.0);
    let found = state(&own, &run).velocities;
    // The creep takes a little.
    near(found[0], 0.5 * 5.0 / 7.0, 1e-4);
    near(found[4], 5.0 * 5.0 / 7.0, 1e-3);
    assert!(run.statistics().steps < 5000, "{}", run.statistics().steps);
}

/// A tilted cylinder is set down on its rim and rolls around. It loses energy
/// and never gains any, but for what the floor gives back: with a stiffness of
/// 1e6 N/m, a force of 45 N, almost five times the weight, stores 1 mJ.
///
/// The slip at the contact settles in about a microsecond, and the forces depend
/// on it so strongly that errors of the formula in the accelerations once kept
/// the steps at that length: more than 376000 steps. Now they are about 1300.
fn roll_on_the_rim(tolerance: f64, most: u64) {
    let mut m = Mechanism::new("coin");
    let (radius, height) = (0.1_f64, 0.1);
    let tin = m.body("tin", MassProperties::cylinder(1.0, radius, height));
    let tilt: f64 = 0.05;
    let z = radius * tilt.sin() + height / 2.0 * tilt.cos();
    let start = [0.0, 0.0, z, (tilt / 2.0).cos(), (tilt / 2.0).sin(), 0.0, 0.0];
    let free = Joint::free().starting_at(&start).moving_at(&[0.0, 0.0, 0.0, 0.0, 3.0, 3.0]);
    m.joint("free", BodyId::GROUND, tin, free);
    let cylinder = Shape::Cylinder { radius, height };
    m.contact("floor", (BodyId::GROUND, Shape::Plane), (tin, cylinder), Contact::default());
    let own = assembled(&m);
    let mut run = simulator(&own, precise(tolerance));
    advance(&mut run, 0.0);
    let mut before = energy(&own, &run);
    for k in 1..=10 {
        advance(&mut run, 0.05 * f64::from(k));
        let now = energy(&own, &run);
        assert!(now <= before + 1e-3, "{now} after {before}");
        before = now;
    }
    let steps = run.statistics().steps;
    assert!(steps < most, "{steps}");
}

#[test]
fn a_cylinder_on_its_rim_goes_on() {
    roll_on_the_rim(1e-6, 20_000);
    // Steps that double must not lose the refined forces of the contact, or
    // hundreds of thousands are needed.
    roll_on_the_rim(1e-8, 10_000);
}
