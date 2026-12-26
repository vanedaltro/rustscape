//! Beams at rest.

use std::f64::consts::{PI, TAU};

use rustscape_multibody::{Beam, BodyId, Frame, Joint, MassProperties, Material, Profile};

use crate::common::{advance, assembled, near, precise, pushed, state, text, value};
use crate::{balanced, held, thin};

const G: f64 = 9.80665;

/// The tip of a beam that carries a weight in N there, with its angle.
fn loaded(beam: Beam, weight: f64) -> [f64; 3] {
    let (mut m, own) = held(beam);
    let (end, place) = m.on_beam(own, [beam.length, 0.0, 0.0]);
    let load = m.body("load", MassProperties::sphere(weight / G, 0.01));
    m.joint("hook", end, load, Joint::fixed().on_parent(Frame::at(place)));
    let own = assembled(&m);
    let rest = balanced(&own, &own.start(), &[]);
    let pose = own.pose(&rest, load).unwrap();
    let along = pose.direction(&[1.0, 0.0, 0.0]);
    [pose.position[0], pose.position[2], (-along[2]).atan2(along[0])]
}

/// `P L^3 / (3 E I)` and what shear adds, `P L / (G A)`, for any number of
/// sections.
#[test]
fn a_small_load_at_the_end_bends_as_theory_says() {
    let (young, shear) = (210e9, 210e9 / 2.6);
    // Flat and upright, short and long.
    for (y, z, long) in [(0.04, 0.01_f64, 1.0_f64), (0.01, 0.04, 1.0), (0.05, 0.05, 0.2)] {
        let second = y * z.powi(3) / 12.0;
        for sections in [1, 3, 10] {
            let mut steel = Material::steel();
            // Its own weight is another case.
            steel.density = 1e-6;
            let beam = Beam::new(long, Profile::rectangle(y, z), steel).divided(sections);
            let p = 3e-4 * 3.0 * young * second / long.powi(2);
            let [x, sunk, angle] = loaded(beam, p);
            // The factor of Cowper for a ratio of Poisson of 0.3.
            let sheared = p * long / (shear * y * z * 0.849_673);
            let bent = p * long.powi(3) / (3.0 * young * second);
            near(-sunk / (bent + sheared), 1.0, 1e-5);
            near(angle / (p * long * long / (2.0 * young * second)), 1.0, 1e-5);
            assert!(x < long && x > long * (1.0 - 1e-6));
        }
    }
}

/// `q L^4 / (8 E I)`, with `q L^2 / (2 G A)` from shear.
#[test]
fn a_beam_bends_under_its_own_weight() {
    let (r, long, young) = (0.004, 0.7, 210e9);
    let beam = Beam::new(long, Profile::round(r), Material::steel());
    let (area, second) = (PI * r * r, PI * r.powi(4) / 4.0);
    let q = 7850.0 * area * G;
    let sheared = q * long * long / (2.0 * 210e9 / 2.6 * area * 0.886_364);
    let whole = q * long.powi(4) / (8.0 * young * second) + sheared;
    for (sections, tolerance) in [(4, 2e-3), (10, 2e-4)] {
        let (m, _) = held(beam.divided(sections));
        let own = assembled(&m);
        let rest = balanced(&own, &own.start(), &[]);
        let end = own.pose(&rest, m.find_body(&format!("arm_plate{sections}")).unwrap()).unwrap();
        near(-end.position[2] / whole, 1.0, tolerance);
    }
}

/// K. Mattiasson, *Numerical results from large deflection beam and frame
/// problems analysed by means of elliptic integrals*, Int. J. Numer. Methods
/// Eng. 17, 145 (1981): the way down and back of the end in parts of the length,
/// and its angle, for the load `P L^2 / (E I)`. The same numbers follow from the
/// differential equation of the elastic line.
#[test]
fn large_loads_bend_as_published() {
    const TABLE: [(f64, [f64; 3]); 4] = [
        (1.0, [0.301_72, 0.056_43, 0.461_35]),
        (2.0, [0.493_46, 0.160_64, 0.781_75]),
        (5.0, [0.713_79, 0.387_63, 1.215_37]),
        (10.0, [0.810_61, 0.555_00, 1.430_29]),
    ];
    for (load, expected) in TABLE {
        for (sections, tolerance) in [(4, 5e-3), (10, 1e-3), (20, 2.5e-4)] {
            let mut beam = thin(sections);
            beam.material.density = 1e-6;
            // The solution leaves stretch out.
            beam.profile.area = 1e2;
            let [x, z, angle] = loaded(beam, load);
            for (own, expected) in [-z, 1.0 - x, angle].into_iter().zip(expected) {
                near(own, expected, tolerance);
            }
        }
    }
}

/// A torque `2 pi E I / L` at the end makes a full circle, with the solver.
#[test]
fn a_torque_at_the_end_makes_a_circle() {
    let mut beam = thin(8);
    beam.material.damping = Some(0.5);
    let (mut m, own) = held(beam);
    m.set_gravity([0.0; 3]);
    let (end, _) = m.on_beam(own, [1.0, 0.0, 0.0]);
    m.spin_port("motor", end, [0.0, 0.0, 1.0]);
    let own = assembled(&m);
    let mut run = pushed(&own, &[("motor", TAU / 2.0)], precise(1e-7));
    advance(&mut run, 20.0);
    let half = own.pose(&state(&own, &run), end).unwrap();
    // Half a circle with the length 1.
    near(half.position[0], 0.0, 1e-3);
    near(half.position[1], 2.0 / PI, 1e-3);
    // Everywhere the same torque and nothing else.
    for k in 1..=8 {
        near(value(&run, &format!("arm_{k}.tz")), PI, 1e-3);
        near(value(&run, &format!("arm_{k}.fx")), 0.0, 1e-3);
        near(value(&run, &format!("arm_{k}.fy")), 0.0, 1e-3);
    }
    let mut run = pushed(&own, &[("motor", TAU)], precise(1e-7));
    advance(&mut run, 20.0);
    let circle = own.pose(&state(&own, &run), end).unwrap();
    near(circle.position[0], 0.0, 1e-3);
    near(circle.position[1], 0.0, 1e-3);
}

/// `T L / (G J)`, and the stretch `F L / (E A)`, with the solver.
#[test]
fn beams_twist_and_stretch() {
    let mut steel = Material::steel();
    steel.damping = Some(1e-3);
    let mut m = rustscape_multibody::Mechanism::new("m");
    m.set_gravity([0.0; 3]);
    let own = m.beam("arm", Beam::new(0.5, Profile::rectangle(0.02, 0.01), steel).divided(5));
    let (start, _) = m.on_beam(own, [0.0; 3]);
    m.joint("wall", BodyId::GROUND, start, Joint::fixed());
    let (end, place) = m.on_beam(own, [0.5, 0.0, 0.0]);
    m.spin_port("turn", end, [1.0, 0.0, 0.0]);
    m.push_port("pull", (end, place), [1.0, 0.0, 0.0]);
    let own = assembled(&m);
    let mut run = pushed(&own, &[("turn", 10.0), ("pull", 5000.0)], precise(1e-7));
    advance(&mut run, 0.5);
    let pose = own.pose(&state(&own, &run), end).unwrap();
    // The factor 0.229 for sides of 2 to 1 is in books about elasticity.
    let expected = 10.0 * 0.5 / (210e9 / 2.6 * 0.2287 * 0.02 * 0.01_f64.powi(3));
    near(pose.rotation[2][1].atan2(pose.rotation[1][1]) / expected, 1.0, 1e-3);
    near((pose.position[0] - 0.5) / (5000.0 * 0.5 / (210e9 * 2e-4)), 1.0, 1e-3);
    near(value(&run, "arm_3.tx"), 10.0, 1e-3);
    near(value(&run, "arm_3.fx"), 5000.0, 0.5);
}

/// A beam held at both ends sinks by `P L^3 / (192 E I)` under a load in the
/// middle; it closes a loop, and the load hangs on a plate between the ends. The
/// load is small, since such a beam also stretches as it sinks.
#[test]
fn a_beam_between_two_walls_carries_a_load() {
    let mut beam = thin(6);
    beam.material.damping = Some(0.05);
    let (mut m, own) = held(beam);
    m.set_gravity([0.0; 3]);
    let (end, place) = m.on_beam(own, [1.0, 0.0, 0.0]);
    let wall = Joint::fixed().on_parent(Frame::at([1.0, 0.0, 0.0])).on_child(Frame::at(place));
    m.close("other", BodyId::GROUND, end, wall);
    let (middle, place) = m.on_beam(own, [0.5, 0.0, 0.0]);
    m.push_port("load", (middle, place), [0.0, 0.0, -1.0]);
    let own = assembled(&m);
    assert_eq!(own.redundant_conditions(), 0);
    let mut run = pushed(&own, &[("load", 0.01)], precise(1e-8));
    advance(&mut run, 20.0);
    let sunk = -own.pose(&state(&own, &run), middle).unwrap().position[2];
    near(sunk / (0.01 / 192.0), 1.0, 1e-4);
    // Each wall carries half, with the torque P L / 8.
    near(value(&run, "arm_1.fz"), -0.005, 1e-7);
    near(value(&run, "arm_1.ty"), 0.01 / 8.0 - 0.005 / 12.0, 1e-7);
}

/// It does not matter which plate the joint leads to.
#[test]
fn a_beam_can_be_held_anywhere() {
    let beam = thin(6);
    let place = |held: f64, seen: f64| {
        let mut m = rustscape_multibody::Mechanism::new("m");
        let own = m.beam("arm", beam);
        let (plate, on) = m.on_beam(own, [held, 0.0, 0.0]);
        m.joint("wall", BodyId::GROUND, plate, Joint::fixed().on_child(Frame::at(on)));
        let (end, on) = m.on_beam(own, [seen, 0.0, 0.0]);
        let own = assembled(&m);
        let rest = balanced(&own, &own.start(), &[]);
        own.pose(&rest, end).unwrap().point(&on)
    };
    let (from_start, from_end) = (place(0.0, 1.0), place(1.0, 0.0));
    near(from_start[0], -from_end[0], 1e-9);
    near(from_start[2], from_end[2], 1e-9);
    assert!(from_start[2] < -1e-3);
    // Two halves hang from the middle: (1/2)^4 of the way down.
    let (left, right) = (place(0.5, 0.0), place(0.5, 1.0));
    near(left[2], right[2], 1e-12);
    near(left[2] / from_start[2], 1.0 / 16.0, 1e-3);
}

/// Each piece of a beam has its own place in a film.
#[test]
fn a_film_shows_a_bent_beam() {
    let mut beam = thin(4);
    beam.material.density = 300.0;
    let (m, _) = held(beam);
    let own = assembled(&m);
    let rest = balanced(&own, &own.start(), &[]);
    let mut film = own.record();
    film.add(0.0, &own.start()).unwrap();
    film.add(1.0, &rest).unwrap();
    let film = film.to_glb().unwrap();
    let holds = |bytes: &[u8]| film.windows(bytes.len()).any(|own| own == bytes);
    for name in ["arm", "arm_plate1", "arm_plate2", "arm_plate3", "arm_plate4"] {
        assert!(holds(format!("\"{name}\"").as_bytes()), "{name}");
        let sunk = -own.pose(&rest, m.find_body(name).unwrap()).unwrap().position[2];
        assert!(name == "arm" || sunk > 0.01);
        #[allow(clippy::cast_possible_truncation)]
        let shown = (-sunk) as f32;
        assert!(name == "arm" || holds(&shown.to_le_bytes()), "{name} is not at {shown}");
    }
}

/// Tension `T` pulls a beam straight: a small load `P` across its end shifts it
/// by `P / T (L - tanh(k L) / k)` with `k^2 = T / (E I)`. Beyond `12 E I / h^2`
/// for sections of the length `h`, the pull must not push the plates aside.
#[test]
fn tension_holds_a_beam_straight() {
    let cases =
        [(1, 2.0, 0.01), (4, 20.0, 0.01), (10, 400.0, 0.01), (2, 1e4, 0.12), (10, 1e5, 0.12)];
    for (sections, pull, tolerance) in cases {
        let k = f64::sqrt(pull);
        let expected = 1e-3 / pull * (1.0 - k.tanh() / k);
        near(-pulled(sections, pull) / expected, 1.0, tolerance);
    }
}

/// A beam that is pressed gives way at `pi^2 E I / (4 L^2)`: before that, a load
/// `P` across its end shifts it by `P / N (tan(k L) / k - L)`.
#[test]
fn a_pressed_beam_gives_way_as_euler_says() {
    for (sections, tolerance) in [(2, 0.02), (4, 5e-3)] {
        let push = 0.9 * PI * PI / 4.0;
        let k = push.sqrt();
        let expected = 1e-3 / push * (k.tan() / k - 1.0);
        near(-pulled(sections, -push) / expected, 1.0, tolerance);
    }
}

/// How far the end of a thin beam with `E I = 1` and `L = 1` rises under a load
/// of 1e-3 N downward and a pull along the beam.
fn pulled(sections: usize, pull: f64) -> f64 {
    let mut beam = thin(sections);
    beam.material.density = 1e-9;
    // The formulas leave stretch out.
    beam.profile.area = 1e6;
    let (mut m, own) = held(beam);
    m.set_gravity([pull, 0.0, -1e-3]);
    let (end, place) = m.on_beam(own, [1.0, 0.0, 0.0]);
    let load = m.body("load", MassProperties::sphere(1.0, 1e-3));
    m.joint("hook", end, load, Joint::fixed().on_parent(Frame::at(place)));
    let own = assembled(&m);
    let rest = balanced(&own, &own.start(), &[]);
    own.pose(&rest, load).unwrap().position[2]
}

/// What acts in a section needs all motions, so it cannot be another joint.
#[test]
fn sections_stay_sections() {
    let found = |change: &dyn Fn(Joint) -> Joint| {
        let (mut m, own) = held(thin(3));
        let last = m.sections(own).last().unwrap();
        let section = m.joint_mut(last).unwrap();
        *section = change(section.clone());
        m.assemble().map_or_else(|errors| errors[0].message.clone(), |_| String::new())
    };
    let y = [0.0, 1.0, 0.0];
    let others = [Joint::revolute(y), Joint::spherical(), Joint::fixed(), Joint::free()];
    for other in others {
        let message = found(&|_| other.clone());
        assert!(message.contains("`arm_3` is a section of the beam `arm`"), "{message}");
    }
    let moved = found(&|own| own.on_child(Frame::at([0.1, 0.0, 0.0])));
    assert!(moved.contains("was replaced"), "{moved}");
    assert_eq!(found(&|own| own.moving_at(&[0.1; 6])), "");
}

type Change<'a> = &'a dyn Fn(&mut Beam);

#[test]
fn beams_that_cannot_be_are_refused() {
    let found = |change: Change| {
        let mut beam = Beam::new(1.0, Profile::round(0.01), Material::steel());
        change(&mut beam);
        let (m, own) = held(beam);
        // Places on it can still be asked for.
        assert_eq!(m.sections(own).count(), beam.sections.clamp(1, 100));
        let errors = m.assemble().map_or_else(|errors| errors, |_| Vec::new());
        errors.first().map_or(String::new(), |error| error.message.clone())
    };
    assert_eq!(found(&|_| ()), "");
    let cases: [(Change, &str); 9] = [
        (&|own| own.sections = 0, "1 to 100 sections, not 0"),
        (&|own| own.sections = usize::MAX, "1 to 100 sections"),
        (&|own| own.length = -1.0, "length"),
        (&|own| own.length = f64::NAN, "length"),
        (&|own| own.material.young = 0.0, "moduli"),
        (&|own| own.material.damping = Some(-1.0), "damping"),
        (&|own| own.material.density = f64::INFINITY, "density"),
        (&|own| (own.material.young, own.length) = (1e308, 1e-3), "too large or too small"),
        (&|own| own.profile = Profile::tube(0.02, 0.01), "area and moments"),
    ];
    for (change, expected) in cases {
        let message = found(change);
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

/// Wrong units are the usual reason.
#[test]
fn places_far_beside_a_beam_are_reported() {
    let warnings = |place: [f64; 3]| {
        let (mut m, own) = held(Beam::new(1.0, Profile::round(0.01), Material::steel()));
        let (plate, at) = m.on_beam(own, place);
        m.observe("tip", plate, at);
        m.push_port("pull", (plate, at), [0.0, 0.0, 1.0]);
        text(assembled(&m).warnings())
    };
    for place in [[0.33, 0.0, 0.0], [1.0, 0.0, 0.02], [1.05, 0.1, 0.0], [-0.05, 0.0, 0.0]] {
        assert_eq!(warnings(place), "");
    }
    let far = warnings([5.0, 0.0, 0.0]);
    let wanted = "`tip` is at [5, 0, 0] m on the beam `arm`, which is only 1 m long";
    assert!(far.contains(wanted) && far.contains("`pull` is at"), "{far}");
    assert!(warnings([-0.2, 0.0, 0.0]).contains("[-0.2, 0, 0]"));
    assert!(warnings([0.5, 3.0, 0.0]).contains("[0.5, 3, 0]"));
}

/// The user has never written the names of the plates.
#[test]
fn messages_name_the_beam_and_not_its_plates() {
    let (mut m, own) = held(Beam::new(1.0, Profile::round(0.01), Material::steel()));
    let (end, place) = m.on_beam(own, [1.0, 0.0, 0.0]);
    m.joint("other", BodyId::GROUND, end, Joint::fixed().on_child(Frame::at(place)));
    let found = text(&m.assemble().unwrap_err());
    assert!(found.contains("the end of the beam `arm` is the child of two joints"), "{found}");
    assert!(!found.contains("plate"), "{found}");
}
