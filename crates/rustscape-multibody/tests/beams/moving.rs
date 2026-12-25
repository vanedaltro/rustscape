//! Beams in motion, with the solver.

use rustscape_multibody::{Assembled, Beam, BodyId, Joint, MassProperties, Mechanism, State};
use rustscape_solve::Settings;

use crate::common::{advance, assembled, near, precise, simulator, state};
use crate::{held, thin};

fn total(own: &Assembled, state: &State) -> f64 {
    let (kinetic, potential) = own.energy(state).unwrap();
    kinetic + potential + own.strain_energy(state).unwrap()
}

/// A soft beam that falls on its hinge keeps its energy while it bends a lot.
#[test]
fn energy_stays_without_damping() {
    let mut m = Mechanism::new("m");
    let own = m.beam("arm", soft(6));
    let (start, _) = m.on_beam(own, [0.0; 3]);
    m.joint("hinge", BodyId::GROUND, start, Joint::revolute([0.0, 1.0, 0.0]));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-7));
    let first = total(&own, &own.start());
    let (mut strained, mut moving) = (0.0_f64, 0.0_f64);
    for step in 1..=40 {
        advance(&mut run, 0.05 * f64::from(step));
        let now = state(&own, &run);
        strained = strained.max(own.strain_energy(&now).unwrap());
        moving = moving.max(own.energy(&now).unwrap().0);
        near(total(&own, &now), first, 1e-4 * moving);
    }
    // Both kinds of energy matter: 4.9 J is what a rigid one would free down to
    // the lowest place.
    assert!(strained > 0.02 * moving && moving > 2.0, "{strained} of {moving}");
}

/// Rubber-like, with 1 kg on 1 m.
fn soft(sections: usize) -> Beam {
    let mut beam = thin(sections);
    beam.material.density = 100.0;
    beam
}

/// A beam that flies and tumbles keeps its momentum and its angular momentum.
#[test]
fn a_free_beam_keeps_its_momentum() {
    let mut m = Mechanism::new("m");
    m.set_gravity([0.0; 3]);
    let own = m.beam("arm", soft(5));
    let (middle, _) = m.on_beam(own, [0.4, 0.0, 0.0]);
    let start = [0.3, -0.2, 0.1, 4.0, 3.0, -5.0];
    m.joint("flight", BodyId::GROUND, middle, Joint::free().moving_at(&start));
    for section in m.sections(own) {
        let section = m.joint_mut(section).unwrap();
        *section = section.clone().moving_at(&[0.0, 0.0, 0.0, 1.0, 3.0, 2.0]);
    }
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-7));
    let (first, energy) = (own.momentum(&own.start()).unwrap(), total(&own, &own.start()));
    let mut strained = 0.0_f64;
    for step in 1..=10 {
        advance(&mut run, 0.1 * f64::from(step));
        let now = state(&own, &run);
        let own_momentum = own.momentum(&now).unwrap();
        for k in 0..3 {
            near(own_momentum.linear[k], first.linear[k], 1e-6);
            near(own_momentum.angular[k], first.angular[k], 1e-5);
        }
        strained = strained.max(own.strain_energy(&now).unwrap());
        near(total(&own, &now), energy, 1e-4 * energy);
    }
    assert!(strained > 0.02 * energy, "{strained} of {energy}");
}

/// The first vibration of a beam that starts in its form: the period agrees with
/// theory within 1%, and it dies away with the ratio `damping * w / 2`.
#[test]
fn a_free_vibration_has_the_right_period_and_loss() {
    // E I = 1 and 0.01 kg/m.
    let expected = 10.0 * 1.875_104_07_f64.powi(2);
    let mut beam = thin(6);
    let ratio = 0.02;
    beam.material.damping = Some(2.0 * ratio / expected);
    let (mut m, own) = held(beam);
    m.set_gravity([0.0; 3]);
    let (end, place) = m.on_beam(own, [1.0, 0.0, 0.0]);
    m.observe("tip", end, place);
    // The velocities of the first form at the plates.
    let (k, s) = (1.875_104_07_f64, 0.734_095_5);
    let form = |x: f64| {
        let x = k * x;
        let slope = k * (x.sinh() + x.sin() - s * (x.cosh() - x.cos()));
        (x.cosh() - x.cos() - s * (x.sinh() - x.sin()), slope)
    };
    for (index, joint) in m.sections(own).enumerate() {
        let at = |k: usize| form(f64::from(u32::try_from(k).unwrap()) / 6.0);
        let ((a, slope_a), (b, slope_b)) = (at(index), at(index + 1));
        // Relative to the plate before, whose turn carries the next one.
        let along_z = 0.01 * (b - a - slope_a / 6.0);
        let start = [0.0, 0.0, along_z, 0.0, -0.01 * (slope_b - slope_a), 0.0];
        let own = m.joint_mut(joint).unwrap();
        *own = own.clone().moving_at(&start);
    }
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-7));
    let (mut crossings, mut peaks) = (Vec::new(), Vec::new());
    let read = |run: &rustscape_solve::Simulator| crate::common::value(run, "tip.z");
    let (mut before, mut last) = (0.0, 0.0);
    for step in 1..=2000 {
        let time = 5e-4 * f64::from(step);
        advance(&mut run, time);
        let now = read(&run);
        if last < 0.0 && now >= 0.0 {
            crossings.push(time - 5e-4 * now / (now - last));
        }
        if last > before && last > now {
            peaks.push(last);
        }
        (before, last) = (last, now);
    }
    let periods = f64::from(u32::try_from(crossings.len() - 1).unwrap());
    let period = (crossings.last().unwrap() - crossings[0]) / periods;
    let damped = expected * (1.0 - ratio * ratio).sqrt();
    near(period * damped / std::f64::consts::TAU, 1.0, 0.002);
    let cycles = f64::from(u32::try_from(peaks.len() - 1).unwrap());
    let loss = (peaks[0] / peaks.last().unwrap()).ln() / cycles / std::f64::consts::TAU;
    near(loss / ratio, 1.0, 0.02);
}

/// The arm of J. C. Simo and L. Vu-Quoc, *On the dynamics of flexible beams
/// under large overall motions, the plane case: part II*, J. Appl. Mech. 53,
/// 855 (1986), which is brought to 6 rad/s in 15 s. Its first vibration has only
/// 3.8 rad/s at rest, so without stiffening it would bend without end. The
/// stretch in the end is `w^2 m L^3 / (3 E A)`.
#[test]
fn an_arm_turns_up_to_speed() {
    use rustscape_ir::{Expr, UnaryOp};
    use rustscape_multibody::{Material, Profile};
    // E A = 2.8e7 N, E I = 1.4e4 N*m^2, G A = 1e7 N, 1.2 kg/m, 6e-4 kg*m.
    let mut profile = Profile::general(1.0, [5e-4; 2], 1e-3);
    profile.shear = [1.0; 2];
    let material = Material { young: 2.8e7, shear: 1e7, density: 1.2, damping: None };
    let mut m = Mechanism::new("m");
    m.set_gravity([0.0; 3]);
    let hub = m.body("hub", MassProperties::sphere(1.0, 0.1));
    let axle = m.joint("axle", BodyId::GROUND, hub, Joint::revolute([0.0, 0.0, 1.0]));
    let per = |k: f64| Expr::time() * Expr::quantity(k, "rad/s");
    let phase = per(std::f64::consts::TAU / 15.0);
    let factor = (15.0 / std::f64::consts::TAU).powi(2);
    let up = per(1.0) * per(1.0) * 0.5 + (phase.apply(UnaryOp::Cos) - 1.0) * factor;
    m.drive(axle, 0, up * Expr::quantity(0.4, "rad"));
    let arm = m.beam("arm", Beam::new(10.0, profile, material).divided(8));
    let (start, _) = m.on_beam(arm, [0.0; 3]);
    m.joint("root", hub, start, Joint::fixed());
    let (end, _) = m.on_beam(arm, [10.0, 0.0, 0.0]);
    let own = assembled(&m);
    let settings = Settings { relative_tolerance: 1e-6, ..Settings::default() };
    let mut run = simulator(&own, settings);
    let seen = |run: &rustscape_solve::Simulator| {
        let now = state(&own, run);
        let hub = own.pose(&now, hub).unwrap();
        hub.inverse().point(&own.pose(&now, end).unwrap().position)
    };
    let mut back = 0.0_f64;
    for step in 1..=60 {
        advance(&mut run, 0.25 * f64::from(step));
        back = back.min(seen(&run)[1]);
    }
    // It lags by a good half metre on the way, as published.
    assert!((-0.65..-0.5).contains(&back), "{back}");
    let now = seen(&run);
    near(now[0] - 10.0, 36.0 * 1.2 * 1000.0 / (3.0 * 2.8e7), 3e-5);
    near(now[1], 0.0, 0.01);
}

/// The accelerations of the plates of a steel rod hardly matter next to its
/// stiffness, but a run still begins with a straight rod.
#[test]
fn a_stiff_rod_starts_straight() {
    use rustscape_multibody::{Material, Profile};
    let mut m = Mechanism::new("m");
    let rod = m.beam("rod", Beam::new(1.0, Profile::round(0.005), Material::steel()));
    let (start, _) = m.on_beam(rod, [0.0; 3]);
    m.joint("hinge", BodyId::GROUND, start, Joint::revolute([0.0, 1.0, 0.0]));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    advance(&mut run, 1e-9);
    assert_eq!(run.warnings().len(), 0, "{:?}", run.warnings());
    let (found, wanted) = (state(&own, &run), own.start());
    for (own, wanted) in found.positions.iter().zip(&wanted.positions) {
        near(*own, *wanted, 1e-10);
    }
}
