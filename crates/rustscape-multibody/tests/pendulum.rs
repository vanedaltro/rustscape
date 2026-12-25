//! Pendulums.

mod common;

use common::{advance, assembled, near, precise, simulator, state};
use rustscape_multibody::{BodyId, Frame, Joint, MassProperties, Mechanism};

/// The energy of a double pendulum stays the same for 100 s. The error is
/// compared with the largest kinetic energy, which does not depend on where the
/// potential energy is zero.
#[test]
fn a_double_pendulum_keeps_its_energy() {
    let mut m = Mechanism::new("double");
    let rod = MassProperties::cylinder(1.0, 0.02, 1.0).placed(&Frame::at([0.0, 0.0, -0.5]));
    let (upper, lower) = (m.body("upper", rod), m.body("lower", rod));
    let hinge = Joint::revolute([0.0, 1.0, 0.0]);
    m.joint("shoulder", BodyId::GROUND, upper, hinge.clone().starting_at(&[2.0]));
    let elbow = hinge.on_parent(Frame::at([0.0, 0.0, -1.0])).starting_at(&[0.5]);
    m.joint("elbow", upper, lower, elbow);
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, 0.0);
    // The centres are at half and at one and a half lengths.
    let height = -1.5 * 2.0_f64.cos() - 0.5 * 2.5_f64.cos();
    let (kinetic, before) = own.energy(&state(&own, &run)).unwrap();
    near(kinetic, 0.0, 1e-20);
    near(before, 9.806_65 * height, 1e-12);
    let (mut worst, mut largest) = (0.0_f64, 0.0_f64);
    for step in 1..=1000 {
        advance(&mut run, 0.1 * f64::from(step));
        let (kinetic, potential) = own.energy(&state(&own, &run)).unwrap();
        worst = worst.max((kinetic + potential - before).abs());
        largest = largest.max(kinetic);
    }
    assert!(worst < 1e-6 * largest, "{worst} of {largest}");
}

/// A pendulum with a large swing has the period 4 K(sin(a / 2)) sqrt(l / g).
#[test]
fn a_large_swing_has_the_known_period() {
    let mut m = Mechanism::new("pendulum");
    let bob = m.body("bob", MassProperties::point(2.0, [0.0, 0.0, -0.7]));
    m.joint("hinge", BodyId::GROUND, bob, Joint::revolute([1.0, 0.0, 0.0]).starting_at(&[1.5]));
    let own = assembled(&m);
    // The arithmetic-geometric mean gives the elliptic integral.
    let (mut a, mut b) = (1.0_f64, 0.75_f64.cos());
    for _ in 0..8 {
        (a, b) = (f64::midpoint(a, b), (a * b).sqrt());
    }
    let period = std::f64::consts::TAU / a * (0.7_f64 / 9.806_65).sqrt();
    let mut run = simulator(&own, precise(1e-10));
    advance(&mut run, period / 4.0);
    near(run.value("m.hinge.q").unwrap(), 0.0, 1e-7);
    advance(&mut run, period);
    near(run.value("m.hinge.q").unwrap(), 1.5, 1e-7);
}
