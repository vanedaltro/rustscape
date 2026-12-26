//! Small vibrations of beams.

use std::f64::consts::PI;

use rustscape_multibody::{
    Assembled, Beam, BodyId, Joint, MassProperties, Material, Mechanism, Profile, State,
};

use crate::common::{assembled, near};
use crate::{balanced, held, solved, stiffness, thin};

/// The angular frequencies of small vibrations of some motions, lowest first.
/// The stiffness and the masses follow from the inverse dynamics.
fn frequencies(own: &Assembled, state: &State, motions: &[usize]) -> Vec<f64> {
    let n = state.velocities.len();
    let (rest, stiff) = stiffness(own, state);
    let mass: Vec<Vec<f64>> = motions
        .iter()
        .map(|k| {
            let mut change = vec![0.0; n];
            change[*k] = 1.0;
            let all = own.inverse_dynamics(state, &change).unwrap();
            motions.iter().map(|i| all[*i] - rest[*i]).collect()
        })
        .collect();
    let stiff: Vec<Vec<f64>> =
        motions.iter().map(|i| motions.iter().map(|k| stiff[*i][*k]).collect()).collect();
    // Of the product of the inverse stiffness and the mass, the largest
    // eigenvalues are the lowest frequencies. With the factors of the mass the
    // product is symmetric.
    let factor = lower(&mass);
    let count = motions.len();
    let columns: Vec<Vec<f64>> = (0..count)
        .map(|k| {
            let column: Vec<f64> = (0..count).map(|i| factor[i][k]).collect();
            solved(stiff.clone(), column)
        })
        .collect();
    let mut product: Vec<Vec<f64>> = (0..count)
        .map(|i| {
            (0..count).map(|k| (0..count).map(|j| factor[j][i] * columns[k][j]).sum()).collect()
        })
        .collect();
    let mut found: Vec<f64> =
        eigenvalues(&mut product).into_iter().map(|x| x.recip().sqrt()).collect();
    found.sort_by(f64::total_cmp);
    found
}

/// The lower factor of a symmetric positive matrix, after Cholesky.
fn lower(m: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let n = m.len();
    let mut l = vec![vec![0.0; n]; n];
    for i in 0..n {
        for k in 0..=i {
            let sum: f64 = (0..k).map(|j| l[i][j] * l[k][j]).sum();
            l[i][k] = if i == k { (m[i][i] - sum).sqrt() } else { (m[i][k] - sum) / l[k][k] };
        }
    }
    l
}

/// The eigenvalues of a symmetric matrix by the turns of Jacobi.
fn eigenvalues(m: &mut [Vec<f64>]) -> Vec<f64> {
    let n = m.len();
    for _ in 0..12 {
        for p in 0..n {
            for q in p + 1..n {
                if m[p][q].abs() < 1e-300 {
                    continue;
                }
                let angle = 0.5 * (2.0 * m[p][q]).atan2(m[q][q] - m[p][p]);
                let (s, c) = angle.sin_cos();
                for row in m.iter_mut() {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
                for k in 0..n {
                    (m[p][k], m[q][k]) = (c * m[p][k] - s * m[q][k], s * m[p][k] + c * m[q][k]);
                }
            }
        }
    }
    (0..n).map(|k| m[k][k]).collect()
}

/// The numbers of velocities whose names end in one of these.
fn motions(own: &Assembled, ends: &[&str]) -> Vec<usize> {
    let names = own.velocity_names();
    let fits = |k: &usize| ends.iter().any(|end| names[*k].ends_with(end));
    (0..names.len()).filter(fits).collect()
}

/// The roots of `cos(k) cosh(k) = -1`, from books about vibration.
const HELD: [f64; 4] = [1.875_104_07, 4.694_091_13, 7.854_757_44, 10.995_540_73];

/// A beam that is held at one end: bending about both axes, twisting and
/// stretching. The first three bending vibrations agree within 1% with ten
/// sections, and the first one with two.
#[test]
fn frequencies_agree_with_theory() {
    let (y, z, long) = (0.006, 0.004, 1.0);
    let Material { young, shear, density, .. } = Material::steel();
    let profile = Profile::rectangle(y, z);
    let bending = |thick: f64, root: f64| {
        root * root * (young * thick * thick / 12.0 / density).sqrt() / (long * long)
    };
    for (sections, count, within) in [(2, 1, 0.01), (4, 2, 0.01), (10, 3, 0.003), (10, 4, 0.01)] {
        let (mut m, _) = held(Beam::new(long, profile, Material::steel()).divided(sections));
        m.set_gravity([0.0; 3]);
        let own = assembled(&m);
        for (thick, names) in [(z, [".v3", ".wy"]), (y, [".v2", ".wz"])] {
            let found = frequencies(&own, &own.start(), &motions(&own, &names));
            for (own, root) in found.iter().zip(HELD).take(count) {
                near(own / bending(thick, root), 1.0, within);
            }
        }
        let polar = y * z * (y * y + z * z) / 12.0;
        // The factor for sides of 3 to 2 is 0.1958.
        let twist = (shear * 0.1958 * y * z.powi(3) / (density * polar)).sqrt();
        let waves = [(".wx", twist), (".v1", (young / density).sqrt())];
        for (name, speed) in waves {
            let found = frequencies(&own, &own.start(), &motions(&own, &[name]));
            // One quarter of a wave.
            let within = if sections < 4 { 0.03 } else { 0.01 };
            near(found[0] / (0.5 * PI * speed / long), 1.0, within);
        }
    }
}

/// All motions together, without choosing: the lowest four frequencies.
#[test]
fn all_motions_together_have_the_same_frequencies() {
    let (mut m, _) = held(thin(10));
    m.set_gravity([0.0; 3]);
    let own = assembled(&m);
    let all: Vec<usize> = (0..60).collect();
    let found = frequencies(&own, &own.start(), &all);
    // E I = 1 and 0.01 kg/m.
    for (own, root) in found.iter().zip([HELD[0], HELD[0], HELD[1], HELD[1]]) {
        near(own / (10.0 * root * root), 1.0, 0.01);
    }
}

/// How a blade that turns fast stiffens: the first vibration out of the plane
/// for the speed `eta`, both times `sqrt(m L^4 / (E I))`. A. D. Wright et al.,
/// *Vibration modes of centrifugally stiffened beams*, J. Appl. Mech. 49, 197
/// (1982), for a blade that begins at the axis.
#[test]
fn a_turning_beam_stiffens() {
    let table = [(0.0, 3.5160), (1.0, 3.6816), (3.0, 4.7973), (6.0, 7.3604), (12.0, 13.1702)];
    for (eta, expected) in table {
        // A slender one, since theory leaves out how thick it is.
        let profile = Profile::general(1.0, [1e-6, 1e-4], 1e-6);
        let material = Material { young: 1e6, shear: 4e5, density: 1.0, damping: Some(0.0) };
        let mut m = Mechanism::new("m");
        m.set_gravity([0.0; 3]);
        let hub = m.body("hub", MassProperties::sphere(1.0, 0.1));
        let axle = Joint::revolute([0.0, 0.0, 1.0]).moving_at(&[eta]);
        m.joint("axle", BodyId::GROUND, hub, axle);
        let blade = m.beam("blade", Beam::new(1.0, profile, material).divided(12));
        let (start, _) = m.on_beam(blade, [0.0; 3]);
        m.joint("root", hub, start, Joint::fixed());
        let own = assembled(&m);
        let steady = balanced(&own, &own.start(), &[0]);
        // It becomes longer by about w^2 L^3 density / (3 E).
        let (end, _) = m.on_beam(blade, [1.0, 0.0, 0.0]);
        let longer = own.pose(&steady, end).unwrap().position[0] - 1.0;
        near(longer, eta * eta / 3e6, 2e-3 * eta * eta / 3e6 + 1e-12);
        let flapping: Vec<usize> = motions(&own, &[".v3", ".wy"]);
        near(frequencies(&own, &steady, &flapping)[0] / expected, 1.0, 2e-3);
    }
}
