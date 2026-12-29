//! How a net of elastic lines hangs at rest.
//!
//! The energy of tension, weight, lift and seabed is a convex function of all
//! places, so every way down leads to the same rest. Newton's method finds it,
//! with a small spring at each place that disappears on the way, because a loose
//! line has no stiffness.

use crate::math::{Vector, add, dot, length, scale, sub};

/// A place where pieces of lines meet, with what acts there.
#[derive(Debug, Clone)]
pub(crate) struct Hook {
    pub place: Vector,
    pub fixed: bool,
    /// A force that does not change: the weight and that of a current.
    pub force: Vector,
    /// Each lift in N under water, and half the height over which it is lost at the
    /// surface. Where a knot is, there are several, and so with the seabed.
    pub lifts: Vec<(f64, f64)>,
    pub floors: Vec<Ground>,
}

/// The seabed under a place. Its force grows with the square of the depth until
/// `soft`, and evenly from there on.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Ground {
    /// In N/m.
    pub stiffness: f64,
    pub height: f64,
    pub soft: f64,
}

/// An elastic piece between two places, with its length and its stiffness in N.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Strut {
    pub ends: [usize; 2],
    pub length: f64,
    pub stiffness: f64,
}

/// A symmetric matrix by the parts of its rows from the first entry that is not
/// zero to the diagonal.
struct Rows {
    first: Vec<usize>,
    rows: Vec<Vec<f64>>,
}

impl Rows {
    fn new(first: Vec<usize>) -> Self {
        let rows = first.iter().enumerate().map(|(i, first)| vec![0.0; i + 1 - first]).collect();
        Self { first, rows }
    }

    fn add(&mut self, i: usize, k: usize, x: f64) {
        self.rows[i][k - self.first[i]] += x;
    }

    /// Solves equations with the matrix after adding `more` to its diagonal, by the
    /// method of Cholesky.
    fn solve(&self, more: f64, right: &[f64]) -> Option<Vec<f64>> {
        let mut own = self.rows.clone();
        for i in 0..own.len() {
            let first = self.first[i];
            let (before, rest) = own.split_at_mut(i);
            let row = &mut rest[0];
            for k in first..i {
                let from = first.max(self.first[k]);
                let other = &before[k];
                let sum: f64 = row[from - first..k - first]
                    .iter()
                    .zip(&other[from - self.first[k]..])
                    .map(|(a, b)| a * b)
                    .sum();
                row[k - first] = (row[k - first] - sum) / other[k - self.first[k]];
            }
            let square: f64 = row[..i - first].iter().map(|x| x * x).sum();
            let pivot = row[i - first] + more - square;
            if pivot.is_nan() || pivot <= 0.0 {
                return None;
            }
            row[i - first] = pivot.sqrt();
        }
        let mut x = right.to_vec();
        for i in 0..x.len() {
            let (row, first) = (&own[i], self.first[i]);
            let sum: f64 = row.iter().zip(&x[first..i]).map(|(a, b)| a * b).sum();
            x[i] = (x[i] - sum) / row[i - first];
        }
        for i in (0..x.len()).rev() {
            let (row, first) = (&own[i], self.first[i]);
            x[i] /= row[i - first];
            let own = x[i];
            x[first..i].iter_mut().zip(row).for_each(|(x, a)| *x -= a * own);
        }
        Some(x)
    }
}

/// The energy of a net, and the forces on its places.
fn state(hooks: &[Hook], struts: &[Strut], places: &[Vector]) -> (f64, Vec<Vector>) {
    let mut energy = 0.0;
    let mut forces: Vec<Vector> = hooks.iter().map(|own| own.force).collect();
    for (own, (place, force)) in hooks.iter().zip(places.iter().zip(&mut forces)) {
        energy -= dot(&own.force, place);
        for (lift, half) in own.lifts.iter().filter(|own| own.0 != 0.0) {
            let part = ((half - place[2]) / (2.0 * half)).clamp(0.0, 1.0);
            energy += lift * (half * part * part + (-half - place[2]).max(0.0));
            force[2] += lift * part;
        }
        for Ground { stiffness, height, soft } in &own.floors {
            let deep = (height - place[2]).max(0.0);
            let over = (deep - soft).max(0.0);
            energy += stiffness / (6.0 * soft) * (deep * deep * deep - over * over * over);
            force[2] += stiffness / (2.0 * soft) * (deep * deep - over * over);
        }
    }
    for own in struts {
        let [a, b] = own.ends;
        let way = sub(&places[b], &places[a]);
        let far = length(&way);
        let more = far - own.length;
        if more > 0.0 {
            let tension = own.stiffness * more / own.length;
            energy += 0.5 * tension * more;
            let pull = scale(&way, &(tension / far));
            forces[a] = add(&forces[a], &pull);
            forces[b] = sub(&forces[b], &pull);
        }
    }
    (energy, forces)
}

/// Lets a net come to rest. Returns the largest force that is left at a place that
/// can move, as a part of the sum of all forces.
pub(crate) fn settle(hooks: &mut [Hook], struts: &[Strut]) -> f64 {
    let mut numbers = vec![None; hooks.len()];
    let mut free = Vec::new();
    for (k, _) in hooks.iter().enumerate().filter(|(_, own)| !own.fixed) {
        numbers[k] = Some(free.len());
        free.push(k);
    }
    // The first number that each one is tied to.
    let mut first: Vec<usize> = (0..free.len()).collect();
    for own in struts {
        if let [Some(a), Some(b)] = own.ends.map(|k| numbers[k]) {
            let (low, high) = (a.min(b), a.max(b));
            first[high] = first[high].min(low);
        }
    }
    let first: Vec<usize> = (0..3 * free.len()).map(|k| 3 * first[k / 3]).collect();
    let mut places: Vec<Vector> = hooks.iter().map(|own| own.place).collect();
    let size: f64 = hooks
        .iter()
        .map(|own| length(&own.force) + own.lifts.iter().map(|own| own.0.abs()).sum::<f64>())
        .sum();
    let longest = struts.iter().fold(0.0_f64, |most, own| most.max(own.length));
    let largest = |forces: &[Vector]| {
        let own = free.iter().map(|k| length(&forces[*k]));
        own.fold(0.0_f64, f64::max) / size.max(f64::MIN_POSITIVE)
    };
    let (mut energy, mut forces) = state(hooks, struts, &places);
    let mut left = largest(&forces);
    // In N/m: what moves a place by a piece of the line for the whole force.
    let mut spring = size / longest.max(f64::MIN_POSITIVE);
    for _ in 0..3000 {
        if left <= 1e-12 || free.is_empty() {
            break;
        }
        let mut matrix = Rows::new(first.clone());
        for own in struts {
            let way = sub(&places[own.ends[1]], &places[own.ends[0]]);
            let far = length(&way);
            if far <= own.length {
                continue;
            }
            let n = scale(&way, &(1.0 / far));
            let along = own.stiffness / own.length;
            let across = along * (1.0 - own.length / far);
            let entry = |i: usize, k: usize| {
                (along - across) * n[i] * n[k] + if i == k { across } else { 0.0 }
            };
            let ends = own.ends.map(|k| numbers[k]);
            for i in 0..3 {
                for k in 0..3 {
                    for end in ends.into_iter().flatten().filter(|_| k <= i) {
                        matrix.add(3 * end + i, 3 * end + k, entry(i, k));
                    }
                    if let [Some(a), Some(b)] = ends {
                        matrix.add(3 * a.max(b) + i, 3 * a.min(b) + k, -entry(i, k));
                    }
                }
            }
        }
        for (number, k) in free.iter().enumerate() {
            let (own, height) = (&hooks[*k], places[*k][2]);
            let place = 3 * number + 2;
            for (rise, half) in own.lifts.iter().filter(|own| own.0 != 0.0 && height.abs() < own.1)
            {
                matrix.add(place, place, rise / (2.0 * half));
            }
            for own in own.floors.iter().filter(|own| height < own.height) {
                let part = ((own.height - height) / own.soft).min(1.0);
                matrix.add(place, place, own.stiffness * part);
            }
        }
        let right: Vec<f64> = free.iter().flat_map(|k| forces[*k]).collect();
        let mut better = false;
        for _ in 0..60 {
            let Some(step) = matrix.solve(spring, &right) else {
                spring *= 10.0;
                continue;
            };
            let mut next = places.clone();
            for (k, step) in free.iter().zip(step.as_chunks::<3>().0) {
                next[*k] = add(&next[*k], step);
            }
            let (own, pulls) = state(hooks, struts, &next);
            let rest = largest(&pulls);
            // Close to the rest, the energy has no digits left to tell.
            if own < energy || (rest < left && own <= energy + 1e-12 * energy.abs()) {
                (places, energy, forces, left) = (next, own, pulls, rest);
                spring *= 0.2;
                better = true;
                break;
            }
            spring *= 4.0;
        }
        if !better {
            break;
        }
    }
    hooks.iter_mut().zip(places).for_each(|(own, place)| own.place = place);
    left
}

#[cfg(test)]
mod tests {
    use std::array::from_fn;

    use super::*;

    #[test]
    fn a_weight_on_two_springs_finds_its_place() {
        let hook = |place: Vector, fixed: bool| Hook {
            place,
            fixed,
            force: [0.0, 0.0, if fixed { 0.0 } else { -200.0 }],
            lifts: Vec::new(),
            floors: Vec::new(),
        };
        let mut own = [
            hook([-3.0, 0.0, 0.0], true),
            hook([3.0, 0.0, 0.0], true),
            hook([0.1, 0.3, 1.0], false),
        ];
        let strut = |end: usize| Strut { ends: [end, 2], length: 5.0, stiffness: 1e4 };
        assert!(settle(&mut own, &[strut(0), strut(1)]) < 1e-11);
        let [x, y, z] = own[2].place;
        let long = (9.0 + z * z).sqrt();
        assert!(x.abs() < 1e-9 && y.abs() < 1e-9, "{x} {y}");
        assert!((2.0 * 2e3 * (long - 5.0) * -z / long - 200.0).abs() < 1e-6, "{z}");
    }

    #[test]
    fn rows_solve_equations() {
        let mut own = Rows::new(vec![0, 0, 1, 0]);
        let full = [
            [4.0, 1.0, 0.0, 2.0],
            [1.0, 5.0, 1.0, 0.0],
            [0.0, 1.0, 6.0, 1.0],
            [2.0, 0.0, 1.0, 7.0],
        ];
        for (i, k) in [(0, 0), (1, 0), (1, 1), (2, 1), (2, 2), (3, 0), (3, 1), (3, 2), (3, 3)] {
            own.add(i, k, full[i][k]);
        }
        let x = [1.0, -2.0, 3.0, 0.5];
        let right: [f64; 4] = from_fn(|i| (0..4).map(|k| full[i][k] * x[k]).sum::<f64>() + x[i]);
        let found = own.solve(1.0, &right).unwrap();
        assert!(found.iter().zip(x).all(|(a, b)| (a - b).abs() < 1e-13), "{found:?}");
    }
}
