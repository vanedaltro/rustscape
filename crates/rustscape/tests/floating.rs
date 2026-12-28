//! From a file with coefficients and a sea to a mechanism that runs, against
//! the answer of the linear equations for one frequency.

use std::path::Path;

use rustscape::session::{CompileOptions, Options, Project, Simulation};
use rustscape::waves::{
    Coefficients, Complex, FitOptions, Floating, Hull, MOTIONS, Matrix, Memory, Motion,
    ReadOptions, Sea, SeaOptions, open,
};

/// Two half spheres, and the numbers that their file lacks. The centres of mass
/// are above the points about which the file takes moments.
fn bodies() -> (Coefficients, [Hull; 2]) {
    let path = "../rustscape-waves/tests/data/two_bodies.nc";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let mut own = open(&path, &ReadOptions::default()).unwrap();
    let numbers = [(56.5, 2.8e5, 0.4, [0.0, 0.0]), (7.0, 7.1e4, 0.1, [9.0, 0.0])];
    let mut hulls = [0, 1].map(|body| Hull { body, ..Hull::default() });
    for (k, (volume, heave, above, [x, y])) in numbers.into_iter().enumerate() {
        let body = &mut own.bodies[k];
        let deep = body.reference.unwrap()[2];
        body.volume = Some(volume);
        body.centre_of_gravity = Some([x, y, deep + above]);
        body.centre_of_buoyancy = Some([x, y, deep]);
        let mut stiffness = Matrix::zeros(6, 6);
        // It includes the weight, as those of all programs do.
        // Turning alone makes hardly any waves, so its own swing dies slowly. It is
        // far from that of the wave.
        let turning = heave * volume.cbrt();
        for (place, value) in [(2, heave), (3, turning), (4, turning)] {
            stiffness[(place, place)] = value;
        }
        body.stiffness = Some(stiffness);
        let round = own.density * volume * 0.4 * (volume / 2.1).powf(2.0 / 3.0);
        hulls[k].inertia = Some([round, 1.2 * round, 1.5 * round]);
    }
    (own, hulls)
}

fn places(motions: &[Motion]) -> Vec<usize> {
    let each = |body| motions.iter().map(move |own| Coefficients::place(body, *own));
    (0..2).flat_map(each).collect()
}

fn run(name: &str, text: &str, time: f64) -> Simulation {
    let project = Project::from_text(&format!("{name}.scape"), text);
    let model = project.model(None, &[]).unwrap_or_else(|error| panic!("{error}\n{text}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-7, atol: 1e-10, ..Options::until(time) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// Solves complex linear equations.
fn solved(mut m: Vec<Vec<Complex>>, mut right: Vec<Complex>) -> Vec<Complex> {
    let less = |a: Complex, b: Complex| a + b.times(-1.0);
    let over = |a: Complex, b: Complex| (a * b.conjugate()).times(1.0 / (b.size() * b.size()));
    let size = right.len();
    for k in 0..size {
        let best = (k..size).max_by(|a, b| m[*a][k].size().total_cmp(&m[*b][k].size())).unwrap();
        m.swap(k, best);
        right.swap(k, best);
        for i in (0..size).filter(|i| *i != k) {
            let factor = over(m[i][k], m[k][k]);
            let row = m[k].clone();
            m[i].iter_mut().zip(&row).for_each(|(x, y)| *x = less(*x, factor * *y));
            right[i] = less(right[i], factor * right[k]);
        }
    }
    (0..size).map(|k| over(right[k], m[k][k])).collect()
}

/// How far the points move about which the file takes moments, for a wave with
/// an amplitude of one metre. `added` and `damping` belong to the frequency.
fn answer(
    own: &Coefficients,
    hulls: &[Hull; 2],
    places: &[usize],
    (added, damping): (&Matrix, &Matrix),
    (w, direction): (f64, f64),
) -> Vec<Complex> {
    let size = places.len();
    let mut m = vec![vec![Complex::ZERO; size]; size];
    for (i, row) in places.iter().enumerate() {
        for (k, column) in places.iter().enumerate() {
            let (body, to, from) = (row / 6, row % 6, column % 6);
            let mut still = -w * w * added[(i, k)];
            if column / 6 == body {
                let hull = &own.bodies[body];
                let mass = own.density * hull.volume.unwrap();
                let above = hull.centre_of_gravity.unwrap()[2] - hull.reference.unwrap()[2];
                // The mass about a point below the centre of mass.
                let inertia = match (to, from) {
                    (0..3, _) if to == from => mass,
                    (0, 4) | (4, 0) => mass * above,
                    (1, 3) | (3, 1) => -mass * above,
                    (3 | 4, _) if to == from => {
                        hulls[body].inertia.unwrap()[to - 3] + mass * above * above
                    }
                    (5, 5) => hulls[body].inertia.unwrap()[2],
                    _ => 0.0,
                };
                still += hull.stiffness.as_ref().unwrap()[(to, from)] - w * w * inertia;
            }
            m[i][k] = Complex::new(still, w * damping[(i, k)]);
        }
    }
    let force = |place: &usize| own.wave_force(*place, w, direction).unwrap();
    solved(m, places.iter().map(force).collect())
}

/// The bodies and the memory of some of their motions in a small wave, run and
/// compared with the answer for its frequency.
fn compare(motions: &[Motion], direction: f64) {
    let (own, hulls) = bodies();
    let places = places(motions);
    let options = FitOptions { error: 0.1, most_states: 40, ..FitOptions::default() };
    let memory = Memory::fit(&own, &places, &options).unwrap();
    // Small enough for a linear answer.
    let (height, period) = (2e-4, 4.5);
    let options = SeaOptions { direction, soft_start: 40.0, ..SeaOptions::of(&own) };
    let sea = Sea::regular(height, period, &options).unwrap();
    let mechanism = Floating {
        name: "pair",
        coefficients: &own,
        hulls: &hulls,
        memory: &memory,
        sea: Some(&sea),
    };
    let text = mechanism.text().unwrap();
    let (time, half) = (150.0, 0.5 * period);
    // The results before half a period, now, and after it.
    let runs = [time - half, time, time + half].map(|time| run("pair", &text, time));
    let w = 2.0 * std::f64::consts::PI / period;
    let (damping, added) = memory.at(w);
    let known = answer(&own, &hulls, &places, (&added, &damping), (w, direction));

    // Nothing holds the bodies sideways, so they may go on slowly. This takes
    // everything out that grows evenly, and leaves the swing at `time`.
    let swing = |name: &str| {
        let [before, now, after] = [0, 1, 2].map(|k| runs[k].value(name, None).unwrap());
        (2.0 * now - before - after) / 4.0
    };
    let whole = motions.len() == 6;
    let largest = known.iter().fold(0.0_f64, |most, own| most.max(own.size()));
    let mut moved = 0;
    for (k, place) in places.iter().enumerate() {
        let (name, body) = (["large", "small"][place / 6], &own.bodies[place / 6]);
        let motion = MOTIONS[place % 6];
        let above = body.centre_of_gravity.unwrap()[2] - body.reference.unwrap()[2];
        let turn = |k: usize| 2.0 * swing(&format!("{name}_joint.Q{k}"));
        let found = match (motion, whole) {
            (Motion::Heave, false) => swing(&format!("{name}_joint.q")),
            (Motion::Surge, _) => swing(&format!("{name}_joint.q1")) - above * turn(2),
            (Motion::Sway, _) => swing(&format!("{name}_joint.q2")) + above * turn(1),
            (Motion::Heave, _) => swing(&format!("{name}_joint.q3")),
            _ => turn(place % 6 - 2),
        };
        let turned = known[k] * Complex::polar(1.0, w * time);
        let wanted = 0.5 * height * turned.re;
        assert!(
            (found - wanted).abs() < 2e-3 * 0.5 * height * largest,
            "{motion} of {name}: {found} {wanted}"
        );
        moved += usize::from(known[k].size() > 0.05 * largest);
    }
    assert!(moved >= motions.len(), "{known:?}");
}

#[test]
fn two_bodies_from_a_file_swing_as_the_frequency_domain_says() {
    // The wave comes from the side, so that all twelve motions take part.
    compare(&MOTIONS, 60.0_f64.to_radians());
}

#[test]
fn two_bodies_in_heave_swing_as_the_frequency_domain_says() {
    compare(&[Motion::Heave], 0.0);
}

/// Water at rest, and bodies that float: nothing moves, so the weight counts
/// once and in the right place.
#[test]
fn a_body_that_floats_stays_at_rest() {
    let (own, hulls) = bodies();
    let motions = [Motion::Surge, Motion::Heave, Motion::Pitch];
    let options = FitOptions { error: 0.1, ..FitOptions::default() };
    let memory = Memory::fit(&own, &places(&motions), &options).unwrap();
    let mechanism =
        Floating { name: "still", coefficients: &own, hulls: &hulls, memory: &memory, sea: None };
    let text = mechanism.text().unwrap();
    assert!(!text.contains("waves("), "{text}");
    let run = run("still", &text, 20.0);
    for name in ["q1", "q2", "q3"] {
        for body in ["large", "small"] {
            let found = run.value(&format!("{body}_joint.{name}"), None).unwrap();
            assert!(found.abs() < 1e-9, "{body} {name} {found}");
        }
    }
}

#[test]
fn what_is_not_known_is_asked_for() {
    let (own, hulls) = bodies();
    let all = places(&MOTIONS);
    let asked = |change: &dyn Fn(&mut Coefficients, &mut [Hull; 2])| {
        let (mut own, mut hulls) = (own.clone(), hulls.clone());
        change(&mut own, &mut hulls);
        Floating::check(&own, &hulls, &all).unwrap_err().to_string()
    };
    assert!(Floating::check(&own, &hulls, &all).is_ok());
    let found = asked(&|own, _| own.bodies[1].reference = None);
    assert!(found.contains("the point for the moments of `small`"), "{found}");
    let found = asked(&|own, _| own.bodies[0].centre_of_gravity = None);
    assert!(found.contains("the centre of mass of `large`"), "{found}");
    let found = asked(&|own, _| own.bodies[0].volume = None);
    assert!(found.contains("the volume of `large`"), "{found}");
    let found = asked(&|own, _| own.bodies[1].stiffness = None);
    assert!(found.contains("the hydrostatic stiffness of `small`"), "{found}");
    let found = asked(&|_, hulls| hulls[1].inertia = None);
    assert!(found.contains("the moments of inertia of `small`"), "{found}");
    let found = asked(&|_, hulls| hulls[1].inertia = Some([1.0, 1.0, 3.0]));
    assert!(found.contains("no body can have"), "{found}");
    let found = asked(&|_, hulls| hulls[0].reference = Some([1.0, 0.0, 0.0]));
    assert!(found.contains("the file takes the moments of `large` about"), "{found}");
    let found = asked(&|_, hulls| hulls[0].centre = Some([0.5, 0.0, 0.0]));
    assert!(found.contains("`large` does not float level"), "{found}");
    let found = asked(&|own, _| own.source = "NEMOH".into());
    assert!(found.contains("NEMOH takes the stiffness"), "{found}");
    let found = asked(&|own, _| own.bodies[1].motions[5] = false);
    assert!(found.contains("the yaw of `small`"), "{found}");
    // What the file lacks can be said.
    let (mut other, mut given) = (own.clone(), hulls.clone());
    given[1].reference = other.bodies[1].reference.take();
    given[1].centre = other.bodies[1].centre_of_gravity.take();
    assert!(Floating::check(&other, &given, &all).is_ok());
    // Two motions for which there is no joint, and motions of only one body.
    let found = Floating::check(&own, &hulls, &places(&[Motion::Surge, Motion::Heave]));
    assert!(found.unwrap_err().to_string().contains("no joint has just these motions"));
    assert!(Floating::check(&own, &hulls, &[2, 9]).is_err());
}
