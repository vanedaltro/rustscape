//! Beams in motion, with the solver.

use rustscape_multibody::{Assembled, Beam, BodyId, Joint, MassProperties, Mechanism, State};
use rustscape_solve::Settings;

use crate::common::{advance, assembled, near, precise, simulator, state, value};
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

/// Without a value for the damping, only waves as short as two sections are
/// suppressed. The first vibration of twist then has the damping ratio
/// `1 / (2 n)`, and so loses `1 - exp(-4 pi ratio)` of its energy in a period.
#[test]
fn a_slender_rod_rings_when_it_is_twisted() {
    use std::f64::consts::{FRAC_PI_2, PI};

    use rustscape_multibody::{Material, Profile};
    let steel = Material::steel();
    let count = 10_u32;
    let (mut m, own) = held(Beam::new(1.0, Profile::round(0.005), steel));
    m.set_gravity([0.0; 3]);
    let form = |k: u32| (FRAC_PI_2 * f64::from(k) / f64::from(count)).sin();
    for (k, joint) in (0..count).zip(m.sections(own)) {
        let own = m.joint_mut(joint).unwrap();
        let spin = form(k + 1) - form(k);
        *own = own.clone().moving_at(&[0.0, 0.0, 0.0, spin, 0.0, 0.0]);
    }
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-6));
    let first = total(&own, &own.start());
    advance(&mut run, 4.0 / (steel.shear / steel.density).sqrt());
    let left = total(&own, &state(&own, &run)) / first;
    near(left, (-4.0 * PI / (2.0 * f64::from(count))).exp(), 0.02);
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

/// A load of 5 kg swings on a steel wire of 1 mm. It is let go without stretch,
/// so it stretches the wire by at most twice `m g L / (E A)`, and a little more
/// by its speed. Its pull is far beyond the stiffness of a section against
/// bending, and the wire hardly weighs anything next to it.
#[test]
fn a_heavy_load_swings_on_a_thin_wire() {
    use rustscape_multibody::{Frame, Material, Profile};
    let mut m = Mechanism::new("m");
    let wire = m.beam("wire", Beam::new(1.0, Profile::round(5e-4), Material::steel()).divided(4));
    let (start, _) = m.on_beam(wire, [0.0; 3]);
    let angle = std::f64::consts::FRAC_PI_2 - 0.1;
    let hinge = Joint::revolute([0.0, 1.0, 0.0]).starting_at(&[angle]);
    m.joint("hinge", BodyId::GROUND, start, hinge);
    let (end, place) = m.on_beam(wire, [1.0, 0.0, 0.0]);
    let load = m.body("load", MassProperties::sphere(5.0, 0.02));
    m.joint("hook", end, load, Joint::fixed().on_parent(Frame::at(place)));
    let own = assembled(&m);
    let mut run = simulator(&own, precise(1e-5));
    let stretch = 5.0 * 9.80665 / (210e9 * std::f64::consts::PI * 25e-8);
    let mut longest = 0.0_f64;
    for step in 1..=20 {
        advance(&mut run, 0.025 * f64::from(step));
        let place = own.pose(&state(&own, &run), load).unwrap().position;
        longest = longest.max(place.iter().map(|x| x * x).sum::<f64>().sqrt() - 1.0);
    }
    assert!((stretch..2.1 * stretch).contains(&longest), "{longest} for {stretch}");
    assert_eq!(run.warnings().len(), 0, "{:?}", run.warnings());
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

/// A steel rod that is suddenly under its own weight bends by the sum of
/// `4 s g / (b w^2) (1 - e^(-z w t) (cos(v t) + z w / v sin(v t)))` over its
/// vibrations, with changing sign: `cos b cosh b = -1`,
/// `s = (sinh b - sin b) / (cosh b + cos b)`, `w = b^2 (E I / (rho A))^0.5 / L^2`,
/// the usual damping `z = (h b / (pi L))^2` and `v = w (1 - z^2)^0.5`. The
/// values are from evaluating this.
///
/// The waves along the rod are far too small to matter. Formulas of the orders
/// four and five are unstable for them, which took 4717 steps.
#[test]
fn waves_that_do_not_matter_do_not_shorten_the_steps() {
    use rustscape_multibody::{Material, Profile};
    let (mut m, own) = held(Beam::new(1.0, Profile::round(0.005), Material::steel()));
    let (end, place) = m.on_beam(own, [1.0, 0.0, 0.0]);
    m.observe("tip", end, place);
    let mut run = simulator(&assembled(&m), precise(1e-5));
    let expected = [-0.001_313_59, -0.004_762_92, -0.008_959_21, -0.012_402_96];
    for (time, expected) in [0.125, 0.25, 0.375, 0.5].into_iter().zip(expected) {
        advance(&mut run, time);
        near(value(&run, "tip.z"), expected, 5e-4 * 0.007_33);
    }
    let steps = run.statistics().steps;
    assert!(steps < 3500, "{steps} steps");
}
