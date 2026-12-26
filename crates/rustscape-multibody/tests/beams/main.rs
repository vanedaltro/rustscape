//! Beams against the theory of beams, published solutions and laws of
//! conservation.
// Formulas are easier to compare with a book with names of one letter.
#![allow(clippy::many_single_char_names)]

#[path = "../common/mod.rs"]
mod common;
mod moving;
mod small;
mod statics;

use rustscape_multibody::{
    Assembled, Beam, BeamId, BodyId, Frame, Joint, Material, Mechanism, Profile, State,
};

/// A beam that is held at its start.
fn held(beam: Beam) -> (Mechanism, BeamId) {
    let mut m = Mechanism::new("m");
    let own = m.beam("arm", beam);
    let (start, _) = m.on_beam(own, [0.0; 3]);
    m.joint("wall", BodyId::GROUND, start, Joint::fixed());
    (m, own)
}

/// A thin beam of 1 m whose stiffness against bending is 1 N*m^2 about both
/// axes, and whose stretch and shear are negligible.
fn thin(sections: usize) -> Beam {
    let mut profile = Profile::general(1e-2, [1e-6; 2], 2e-6);
    profile.shear = [f64::INFINITY; 2];
    let material = Material { young: 1e6, shear: 4e5, density: 1.0, damping: Some(0.0) };
    Beam::new(1.0, profile, material).divided(sections)
}

/// The state after small motions.
fn moved(own: &Assembled, state: &State, step: &[f64]) -> State {
    let names = own.position_names();
    let mut found = state.clone();
    let (mut k, mut v) = (0, 0);
    while k < names.len() {
        let q = &mut found.positions;
        if names[k].rsplit('.').next() == Some("Q0") {
            let old = Frame {
                rotation: turn(&[q[k], q[k + 1], q[k + 2], q[k + 3]]),
                ..Frame::identity()
            };
            let small = [step[v], step[v + 1], step[v + 2]];
            let angle = small.iter().map(|x| x * x).sum::<f64>().sqrt();
            let new = old.turned(small, angle).quaternion();
            q[k..k + 4].copy_from_slice(&new);
            (k, v) = (k + 4, v + 3);
        } else {
            q[k] += step[v];
            (k, v) = (k + 1, v + 1);
        }
    }
    found
}

fn turn(q: &[f64; 4]) -> [[f64; 3]; 3] {
    let [w, x, y, z] = *q;
    let angle = 2.0 * (x * x + y * y + z * z).sqrt().atan2(w);
    Frame::identity().turned([x, y, z], angle).rotation
}

/// The efforts that keep a mechanism as it is, and how they change with the
/// positions.
fn stiffness(own: &Assembled, state: &State) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = state.velocities.len();
    let still = vec![0.0; n];
    let needed = |at: &State| own.inverse_dynamics(at, &still).unwrap();
    let columns: Vec<Vec<f64>> = (0..n)
        .map(|k| {
            let side = |x: f64| {
                let mut step = still.clone();
                step[k] = x;
                needed(&moved(own, state, &step))
            };
            let (up, down) = (side(1e-6), side(-1e-6));
            up.iter().zip(&down).map(|(a, b)| (a - b) / 2e-6).collect()
        })
        .collect();
    let rows = (0..n).map(|i| columns.iter().map(|column| column[i]).collect()).collect();
    (needed(state), rows)
}

/// Solves linear equations.
fn solved(mut m: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for k in 0..n {
        let best = (k..n).max_by(|i, j| m[*i][k].abs().total_cmp(&m[*j][k].abs())).unwrap();
        m.swap(k, best);
        b.swap(k, best);
        let row = m[k].clone();
        for i in k + 1..n {
            let factor = m[i][k] / row[k];
            m[i].iter_mut().zip(&row).skip(k).for_each(|(x, own)| *x -= factor * own);
            b[i] -= factor * b[k];
        }
    }
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|i| m[k][i] * b[i]).sum();
        b[k] = (b[k] - sum) / m[k][k];
    }
    b
}

/// Where a mechanism rests, or moves on steadily with the velocities of the
/// state. Motions in `kept` stay where they are.
fn balanced(own: &Assembled, start: &State, kept: &[usize]) -> State {
    let mut state = start.clone();
    for _ in 0..60 {
        let (mut rest, mut matrix) = stiffness(own, &state);
        for k in kept {
            rest[*k] = 0.0;
            matrix[*k].fill(0.0);
            matrix[*k][*k] = 1.0;
        }
        let step = solved(matrix, rest.iter().map(|x| -x).collect());
        let size = step.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
        let part = (0.2 / size).min(1.0);
        let step: Vec<f64> = step.iter().map(|x| x * part).collect();
        state = moved(own, &state, &step);
        if size < 1e-10 {
            return state;
        }
    }
    panic!("no balance was found");
}
