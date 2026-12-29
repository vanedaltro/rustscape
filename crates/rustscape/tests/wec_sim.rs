//! Two wave energy converters against WEC-Sim: the point absorber RM3 against
//! the results that its regression cases store, and the flap OSWEC against the
//! answer for one frequency from the same table.
//!
//! `wec_sim/README.md` says where the numbers are from. Its cases let the bodies
//! of RM3 act on each other through the generator only, so the tables lose the
//! part between the bodies here as well, unless a test says otherwise.

use std::collections::HashMap;
use std::path::Path;

use rustscape::multibody::{
    AddedMass, BodyId, Buoyancy, Frame, Joint, MassProperties, Mechanism, Memory as Wake, Waves,
};
use rustscape::session::{CompileOptions, Options, Project};
use rustscape::waves::{
    Body, Coefficients, Complex, FitOptions, Floating, Harmonic, Hull, Matrix, Memory, ReadOptions,
    Sea, SeaOptions, Wave, open,
};

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DENSITY: f64 = 1000.0;
const G: f64 = 9.81;
/// Of the generator of RM3, in N s/m.
const DAMPING: f64 = 1.2e6;
/// Heights of the centres of mass of the float and the spar.
const CENTRES: [f64; 2] = [-0.72, -21.29];
const VOLUMES: [f64; 2] = [725.833, 886.687];
const STIFFNESS: [f64; 2] = [2_800_951.2, 277_014.78];

type Columns = HashMap<String, Vec<f64>>;

/// A table with a name for each column.
fn columns(name: &str) -> Columns {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wec_sim").join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines = text.lines();
    let names: Vec<&str> = lines.next().unwrap().split(',').collect();
    let mut own: Vec<Vec<f64>> = vec![Vec::new(); names.len()];
    for line in lines {
        for (column, value) in own.iter_mut().zip(line.split(',')) {
            column.push(value.parse().unwrap());
        }
    }
    names.iter().map(|name| (*name).to_owned()).zip(own).collect()
}

/// Coefficients without any numbers. Only a file can make some, so one of our
/// own is emptied.
fn empty(names: &[&str], frequencies: &[f64], directions: &[f64], depth: f64) -> Coefficients {
    let path = "../rustscape-waves/tests/data/one_body.nc";
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    let mut own = open(&path, &ReadOptions::default()).unwrap();
    let (size, count) = (6 * names.len(), frequencies.len());
    own.source = "WEC-Sim".into();
    (own.density, own.gravity, own.depth) = (DENSITY, G, depth);
    let first = own.bodies[0].clone();
    own.bodies = names.iter().map(|name| Body { name: (*name).into(), ..first.clone() }).collect();
    (own.frequencies, own.directions) = (frequencies.to_vec(), directions.to_vec());
    own.added_mass = vec![Matrix::zeros(size, size); count];
    own.damping.clone_from(&own.added_mass);
    (own.added_mass_infinite, own.added_mass_zero, own.froude_krylov) = (None, None, None);
    own.excitation = vec![vec![vec![Complex::ZERO; count]; size]; directions.len()];
    own
}

/// A matrix that is zero but for some places.
fn matrix(list: &[(usize, usize, f64)]) -> Matrix {
    let mut own = Matrix::zeros(6, 6);
    for (row, column, value) in list {
        own[(*row, *column)] = *value;
    }
    own
}

/// RM3 in heave.
fn rm3(coupled: bool) -> Coefficients {
    let table = columns("rm3_heave.csv");
    let names = ["float", "spar"];
    let mut own = empty(&names, &table["w"], &[0.0], f64::INFINITY);
    let places = [(2, "f"), (8, "s")];
    for (row, to) in places {
        for (column, from) in places {
            if row != column && !coupled {
                continue;
            }
            for k in 0..own.frequencies.len() {
                own.added_mass[k][(row, column)] = table[&format!("a_{to}{from}")][k];
                own.damping[k][(row, column)] = table[&format!("b_{to}{from}")][k];
            }
        }
    }
    for (k, name) in names.into_iter().enumerate() {
        let parts = ["re", "im"].map(|part| &table[&format!("f_{name}_{part}")]);
        let force = parts[0].iter().zip(parts[1]).map(|(re, im)| Complex::new(*re, *im));
        own.excitation[0][6 * k + 2] = force.collect();
        let centre = Some([0.0, 0.0, CENTRES[k]]);
        let body = &mut own.bodies[k];
        (body.reference, body.centre_of_gravity, body.centre_of_buoyancy) =
            (centre, centre, centre);
        (body.volume, body.stiffness) = (Some(VOLUMES[k]), Some(matrix(&[(2, 2, STIFFNESS[k])])));
    }
    own
}

/// The memory of the bodies in heave.
fn fitted(own: &Coefficients, error: f64) -> (Coefficients, Memory) {
    // The damping is a little below zero at the end of the table.
    let own = own.repair(&own.check()).unwrap().coefficients;
    let options = FitOptions { error, ..FitOptions::default() };
    let memory = Memory::fit(&own, &[2, 8], &options).unwrap();
    // Fewer than one percent is out of reach: at its end the table contradicts
    // itself.
    assert!(memory.is_passive() && memory.errors.mean < 0.035, "{:?}", memory.errors);
    (own, memory)
}

/// The heights of the float and of the spar over their rest at times that are
/// half a second apart, for 200 s.
fn heights(project: &Project) -> [Vec<f64>; 2] {
    let model = project.model(Some("rm3"), &[]).unwrap_or_else(|error| panic!("{error}"));
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-6, atol: 1e-7, interval: Some(0.5), ..Options::until(200.0) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    let column = |name: &str| run.results().values(name, Some("m")).unwrap();
    let (slide, spar) = (column("float_joint.q"), column("spar_joint.q"));
    [slide.iter().zip(&spar).map(|(a, b)| a + b).collect(), spar]
}

/// The mechanism that the writer makes, with a generator between the bodies.
fn written(own: &Coefficients, memory: &Memory, sea: &Sea) -> [Vec<f64>; 2] {
    let hulls = [0, 1].map(|body| Hull { body, ..Hull::default() });
    let floating =
        Floating { name: "rm3", coefficients: own, hulls: &hulls, memory, sea: Some(sea) };
    let text = floating.text().unwrap();
    let old = "prismatic(ground, float, [0 0 1], on_parent = {[0.0 0.0 -0.72], 'm'})";
    let new = "prismatic(spar, float, [0 0 1], on_parent = {[0 0 20.57], 'm'}, \
               damping = {1.2e6, 'N*s/m'})";
    assert!(text.contains(old), "{text}");
    heights(&Project::from_text("rm3.scape", &text.replace(old, new)))
}

/// The largest difference between two curves and the largest value of the
/// second.
fn apart(own: &[f64], known: &[f64]) -> f64 {
    assert_eq!(own.len(), known.len());
    let most = known.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    own.iter().zip(known).fold(0.0_f64, |most, (a, b)| most.max((a - b).abs())) / most
}

/// Fails if a run is further from a stored case than a part of its largest
/// value.
fn close(found: &[Vec<f64>; 2], case: &str, limits: [f64; 2]) {
    let known = columns("rm3_motions.csv");
    for ((own, name), limit) in found.iter().zip(["float", "spar"]).zip(limits) {
        let error = apart(own, &known[&format!("{case}_{name}")]);
        println!("{case}: {name} differs by {:.2} %", 100.0 * error);
        assert!(error < limit, "{case}: {name} differs by {error}");
    }
    // The generator takes the difference of both.
    let slide = |float: &[f64], spar: &[f64]| -> Vec<f64> {
        let place: Vec<f64> = float.iter().zip(spar).map(|(a, b)| a - b).collect();
        place.windows(3).map(|own| DAMPING * (own[2] - own[0])).collect()
    };
    let known = ["float", "spar"].map(|name| &known[&format!("{case}_{name}")]);
    let forces = [slide(&found[0], &found[1]), slide(known[0], known[1])];
    let error = apart(&forces[0], &forces[1]);
    let power = forces.map(|own| own[200..].iter().map(|x| x * x / DAMPING).sum::<f64>());
    let power = power[0] / power[1] - 1.0;
    println!("{case}: force differs by {:.2} %, power by {:.2} %", 100.0 * error, 100.0 * power);
    assert!(error < limits[0] && power.abs() < 2.0 * limits[0], "{case}: {error} {power}");
}

fn regular() -> Sea {
    let options = SeaOptions { depth: f64::INFINITY, soft_start: 100.0, ..SeaOptions::default() };
    Sea::regular(2.5, 8.0, &options).unwrap()
}

/// The waves of the stored cases with an irregular sea.
fn irregular() -> Sea {
    let table = columns("rm3_waves.csv");
    let one = |k: usize| Wave {
        frequency: table["w"][k],
        amplitude: table["amplitude"][k],
        phase: table["phase"][k],
        direction: 0.0,
    };
    let mut sea = Sea::of((0..table["w"].len()).map(one).collect(), f64::INFINITY, G);
    sea.soft_start = 100.0;
    sea
}

#[test]
fn rm3_moves_in_a_regular_wave_as_in_wec_sim() {
    let (own, memory) = fitted(&rm3(false), 0.01);
    let found = written(&own, &memory, &regular());
    close(&found, "regular", [0.01, 0.015]);
    close(&found, "regular_cic", [0.01, 0.015]);
    // The cases of WEC-Sim with few states are further from both.
    let known = columns("rm3_motions.csv");
    let few = &known["regular_ss_float"];
    let ways = [apart(&found[0], few), apart(&known["regular_cic_float"], few)];
    println!("few states: {ways:?}");
    assert!(ways.iter().all(|way| *way > 0.02), "{ways:?}");
}

#[test]
fn rm3_moves_in_an_irregular_sea_as_in_wec_sim() {
    let (own, memory) = fitted(&rm3(false), 0.01);
    let found = written(&own, &memory, &irregular());
    close(&found, "irregular_cic", [0.015, 0.02]);
    let known = columns("rm3_motions.csv");
    let few = &known["irregular_ss_float"];
    let ways = [apart(&found[0], few), apart(&known["irregular_cic_float"], few)];
    println!("few states: {ways:?}");
    assert!(ways.iter().all(|way| *way > 0.02), "{ways:?}");
}

/// RM3 with the equations of two states for each body that WEC-Sim has in its
/// file for the cases with a state space.
fn with_few_states(sea: &Sea, own: &Coefficients) -> [Vec<f64>; 2] {
    let mut m = Mechanism::new("rm3");
    m.set_gravity([0.0, 0.0, -G]);
    let bodies = [("float", 0), ("spar", 1)]
        .map(|(name, k)| m.body(name, MassProperties::sphere(DENSITY * VOLUMES[k], 1.0)));
    let [float, spar] = bodies;
    let slide = |z: f64| Joint::prismatic(UP).on_parent(Frame::at([0.0, 0.0, z]));
    m.joint("spar_joint", BodyId::GROUND, spar, slide(CENTRES[1]));
    let generator = slide(CENTRES[0] - CENTRES[1]).damped(DAMPING);
    m.joint("float_joint", spar, float, generator);
    let seats = bodies.map(|body| (body, Frame::identity()));
    let mut added = vec![vec![0.0; 12]; 12];
    (added[2][2], added[8][8]) = (1_232_838.0, 8_918_842.0);
    m.added_mass("added", AddedMass::new(&seats, added));
    for (k, body) in bodies.into_iter().enumerate() {
        let mut stiffness = vec![vec![0.0; 6]; 6];
        stiffness[2][2] = STIFFNESS[k];
        let lift = Buoyancy::new(body, Frame::identity(), stiffness);
        let rest = Frame::at([0.0, 0.0, CENTRES[k]]);
        m.buoyancy(["one", "two"][k], lift.lifting(DENSITY * VOLUMES[k] * G).resting_at(rest));
    }
    let states = [
        (
            [[-0.934_979_020_7, -1.004_833_940_5], [1.004_833_940_5, -0.001_576_963_2]],
            [-6.407_686_718_6, 0.253_469_364_4],
            [-106.794_778_642_6, -4.224_489_406_7],
        ),
        (
            [[-0.421_408_069_0, 0.767_644_052_8], [-0.767_644_052_8, -0.000_030_919_6]],
            [-1.837_535_990_0, -0.015_668_524_5],
            [-30.625_599_833_6, 0.261_142_074_6],
        ),
    ];
    for (k, (rates, input, output)) in states.into_iter().enumerate() {
        let from = input.map(|x: f64| (0..6).map(|i| if i == 2 { x } else { 0.0 }).collect());
        let mut to = vec![vec![0.0; 2]; 6];
        to[2] = output.map(|x: f64| DENSITY * x).to_vec();
        let rates = rates.map(|row| row.to_vec()).to_vec();
        let wake = Wake::new(&seats[k..=k], rates, from.to_vec(), to, vec![vec![0.0; 6]; 6]);
        m.memory(["wake", "trail"][k], wake);
    }
    let none = |own: &Wave| Harmonic { frequency: own.frequency, amplitude: 0.0, phase: 0.0 };
    let mut forces = vec![sea.waves.iter().map(none).collect::<Vec<_>>(); 12];
    for place in [2, 8] {
        forces[place] = sea.force(own, place).unwrap();
    }
    m.waves("sea", Waves::new(sea).pushing(&bodies.map(|body| (body, [0.0; 3])), &forces));
    let mut project = Project::new();
    project.add_mechanism(m);
    heights(&project)
}

/// Two states are few. They alone are the reason why these cases of WEC-Sim are
/// up to 3 percent away from its others, and from ours.
#[test]
fn few_states_explain_the_other_cases() {
    let own = rm3(false);
    close(&with_few_states(&regular(), &own), "regular_ss", [0.01, 0.015]);
    close(&with_few_states(&irregular(), &own), "irregular_ss", [0.01, 0.02]);
}

/// Solves two complex equations.
fn pair(m: [[Complex; 2]; 2], right: [Complex; 2]) -> [Complex; 2] {
    let cross = |a: Complex, b: Complex, c: Complex, d: Complex| a * d + (b * c).times(-1.0);
    let whole = cross(m[0][0], m[0][1], m[1][0], m[1][1]);
    let over = |own: Complex| (own * whole.conjugate()).times(1.0 / (whole.size() * whole.size()));
    [
        over(cross(right[0], m[0][1], right[1], m[1][1])),
        over(cross(m[0][0], right[0], m[1][0], right[1])),
    ]
}

/// With the forces between the bodies, which the cases of WEC-Sim leave out, the
/// spar moves by a third more.
#[test]
fn rm3_with_all_forces_follows_the_table() {
    let (own, memory) = fitted(&rm3(true), 0.01);
    let found = written(&own, &memory, &regular());
    let w = 2.0 * std::f64::consts::PI / 8.0;
    let (low, high) = {
        let k = own.frequencies.partition_point(|x| *x < w);
        (k - 1, k)
    };
    let part = (w - own.frequencies[low]) / (own.frequencies[high] - own.frequencies[low]);
    let mix = |list: &[Matrix], place| list[low][place] * (1.0 - part) + list[high][place] * part;
    let places = [2, 8];
    let one = |i: usize, k: usize| {
        let place = (places[i], places[k]);
        let (mut mass, mut loss) = (mix(&own.added_mass, place), mix(&own.damping, place));
        loss += if i == k { DAMPING } else { -DAMPING };
        let mut still = 0.0;
        if i == k {
            mass += DENSITY * VOLUMES[i];
            still = STIFFNESS[i];
        }
        Complex::new(still - w * w * mass, w * loss)
    };
    let m = [[one(0, 0), one(0, 1)], [one(1, 0), one(1, 1)]];
    let force = places.map(|place| own.wave_force(place, w, 0.0).unwrap().times(1.25));
    let known = pair(m, force);
    for ((own, known), limit) in found.iter().zip(known).zip([0.01, 0.02]) {
        // The last five periods, at sixteen moments each.
        let most = own[320..].iter().fold(0.0_f64, |most, x| most.max(x.abs()));
        println!("coupled: {most} {}", known.size());
        assert!((most / known.size() - 1.0).abs() < limit, "{most} {}", known.size());
    }
    assert!((known[1].size() - 0.1635).abs() < 1e-3, "{known:?}");
}

/// The mass, the moment of inertia, the height above the hinge and the damping of
/// the flap of OSWEC, which stands on a hinge below its centre of mass and is
/// lighter than the water that it displaces.
const FLAP: [f64; 4] = [127_000.0, 1.85e6, 5.0, 12_000.0];
/// The volume of the flap and its stiffness against pitch.
const UPWARDS: [f64; 2] = [297.376, -1_933_551.0];

/// The flap in surge, heave and pitch, with its memory.
fn flap() -> (Coefficients, Memory) {
    let table = columns("oswec_flap.csv");
    let angles = [0.0_f64, 30.0, 90.0];
    let mut own = empty(&["flap"], &table["w"], &angles.map(f64::to_radians), 10.9);
    let rows = [0, 2, 4];
    for row in rows {
        for column in rows {
            for k in 0..own.frequencies.len() {
                let name = format!("{}{}", row + 1, column + 1);
                own.added_mass[k][(row, column)] = table[&format!("a_{name}")][k];
                own.damping[k][(row, column)] = table[&format!("b_{name}")][k];
            }
        }
        for (heading, angle) in angles.iter().enumerate() {
            let part = |own: &str| &table[&format!("f{angle}_{}_{own}", row + 1)];
            let force = part("re").iter().zip(part("im")).map(|(re, im)| Complex::new(*re, *im));
            own.excitation[heading][row] = force.collect();
        }
    }
    let [volume, turning] = UPWARDS;
    let body = &mut own.bodies[0];
    let centre = Some([0.0, 0.0, -3.9]);
    (body.reference, body.centre_of_gravity) = (centre, centre);
    body.centre_of_buoyancy = Some([0.0, 0.0, -4.591_477]);
    body.volume = Some(volume);
    body.stiffness = Some(matrix(&[(2, 2, 317_844.0), (4, 4, turning)]));
    let own = own.repair(&own.check()).unwrap().coefficients;
    let options = FitOptions { error: 0.02, most_states: 40, ..FitOptions::default() };
    let memory = Memory::fit(&own, &rows, &options).unwrap();
    println!("{} states, {:?}", memory.states(), memory.errors);
    (own, memory)
}

/// The flap on its hinge in a sea.
fn hinged(own: &Coefficients, memory: &Memory, sea: &Sea) -> Project {
    let [mass, inertia, ..] = FLAP;
    let hulls = [Hull { mass: Some(mass), inertia: Some([inertia; 3]), ..Hull::default() }];
    let floating =
        Floating { name: "oswec", coefficients: own, hulls: &hulls, memory, sea: Some(sea) };
    let text = floating.text().unwrap();
    let start = text.find("flap_joint = ").unwrap();
    let end = start + text[start..].find(';').unwrap();
    let hinge = "flap_joint = revolute(ground, flap, [0 1 0], on_parent = {[0 0 -8.9], 'm'}, \
                 on_child = {[0 0 -5], 'm'}, damping = {12000, 'N*m*s/rad'})";
    Project::from_text("oswec.scape", &format!("{}{hinge}{}", &text[..start], &text[end..]))
}

#[test]
fn a_flap_on_a_hinge_follows_its_table() {
    let (own, memory) = flap();
    let ([mass, inertia, arm, damping], [volume, turning]) = (FLAP, UPWARDS);
    for (period, direction) in [(8.0, 0.0), (6.0, 30.0_f64.to_radians())] {
        let options = SeaOptions { direction, soft_start: 40.0, ..SeaOptions::of(&own) };
        let sea = Sea::regular(0.05, period, &options).unwrap();
        let project = hinged(&own, &memory, &sea);
        let model = project.model(None, &[]).unwrap_or_else(|error| panic!("{error}"));
        let model = model.compile(&CompileOptions::default()).unwrap();
        let options = Options { rtol: 1e-7, atol: 1e-9, ..Options::until(300.0) };
        let mut run = model.simulate(&options).unwrap();

        // The turn about the hinge moves the centre of mass along x.
        let w = sea.waves[0].frequency;
        let k = own.frequencies.partition_point(|x| *x < w);
        let part = (w - own.frequencies[k - 1]) / (own.frequencies[k] - own.frequencies[k - 1]);
        let about = |list: &[Matrix]| {
            let at = |m: &Matrix| m[(4, 4)] + arm * (m[(0, 4)] + m[(4, 0)]) + arm * arm * m[(0, 0)];
            at(&list[k - 1]) * (1.0 - part) + at(&list[k]) * part
        };
        let still = turning + (DENSITY * volume - mass) * G * arm;
        let whole = inertia + mass * arm * arm + about(&own.added_mass);
        let under = (still - w * w * whole).hypot(w * (about(&own.damping) + damping));
        let force = |row| own.wave_force(row, w, direction).unwrap();
        let known = 0.025 * (force(4) + force(0).times(arm)).size() / under;
        let mut most = 0.0_f64;
        for k in 0..64 {
            run.advance_to(280.0 + period * f64::from(k) / 64.0).unwrap();
            most = most.max(run.value("flap_joint.q", None).unwrap().abs());
        }
        println!("flap: {most} {known}");
        assert!((most / known - 1.0).abs() < 0.02, "{most} {known}");
    }
}

/// The part of a curve over 200 s that swings with 0.47 to 0.72 rad/s, under a
/// window that begins and ends at zero.
fn band(curve: &[f64]) -> Vec<f64> {
    let count = curve.len();
    let number = |k: usize| f64::from(u32::try_from(k).unwrap());
    let turn = |k: usize| 2.0 * std::f64::consts::PI * number(k) / number(count - 1);
    let window = |k: usize| 0.42 - 0.5 * turn(k).cos() + 0.08 * (2.0 * turn(k)).cos();
    let mut found = vec![0.0; count];
    for n in 15..=23 {
        let part = |wave: fn(f64) -> f64| {
            let own = |k: usize| curve[k] * window(k) * wave(number(n) * turn(k));
            (0..count).map(own).sum::<f64>() * 2.0 / number(count)
        };
        let parts = [part(f64::cos), part(f64::sin)];
        for (k, sum) in found.iter_mut().enumerate() {
            let (sine, cosine) = (number(n) * turn(k)).sin_cos();
            *sum += parts[0] * cosine + parts[1] * sine;
        }
    }
    found
}

/// The stored case of OSWEC has a sea from three directions with 500 waves each.
/// Known are the phases of the first 166 of each, up to 0.81 rad/s. So the curves
/// have to agree in what is slower than that.
#[test]
fn the_flap_moves_in_an_irregular_sea_as_in_wec_sim() {
    let (own, memory) = flap();
    let table = columns("oswec_waves.csv");
    let waves = |(angle, part): (f64, f64)| {
        let phases = &table[&format!("phase{angle}")];
        let rows = table["w"].iter().zip(&table["amplitude"]).zip(phases);
        let one = |((w, amplitude), phase): ((&f64, &f64), &f64)| Wave {
            frequency: *w,
            amplitude: amplitude * f64::sqrt(part),
            phase: *phase,
            direction: angle.to_radians(),
        };
        rows.map(one).collect::<Vec<_>>()
    };
    let mut sea = Sea::of([(0.0, 0.1), (30.0, 0.2), (90.0, 0.7)].map(waves).concat(), own.depth, G);
    sea.soft_start = 100.0;
    let model = hinged(&own, &memory, &sea).model(None, &[]).unwrap();
    let model = model.compile(&CompileOptions::default()).unwrap();
    let options = Options { rtol: 1e-6, atol: 1e-8, interval: Some(0.5), ..Options::until(200.0) };
    let mut run = model.simulate(&options).unwrap();
    run.run().unwrap_or_else(|error| panic!("{error}"));
    let found = run.results().values("flap_joint.q", Some("rad")).unwrap();
    let known = &columns("oswec_motion.csv")["angle"];
    let error = apart(&band(&found), &band(known));
    println!("flap: from 0.47 to 0.72 rad/s it differs by {:.2} %", 100.0 * error);
    assert!(error < 0.03, "{error}");
}
