//! Small quadratic problems with limits.
//!
//! The method is the dual one of Goldfarb and Idnani (1983): it begins at the
//! best place without limits and takes violated limits into account one by one.
//! It needs no place that keeps the limits, and says so if there is none.

use crate::decompose::dot;

/// `row * x >= bound`.
#[derive(Debug, Clone)]
pub(crate) struct AtLeast {
    pub row: Vec<f64>,
    pub bound: f64,
}

/// The lowest place of a quadratic problem.
#[derive(Debug, Clone)]
pub(crate) struct Lowest {
    pub place: Vec<f64>,
    /// How much the lowest value would grow for each unit of each bound. None is
    /// below zero, and those of limits that do not matter are zero.
    pub forces: Vec<f64>,
}

/// The factor `L` of a matrix `L L'`, or nothing if it is not positive definite.
pub(crate) fn factor(matrix: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let count = matrix.len();
    let mut lower = vec![vec![0.0; count]; count];
    for row in 0..count {
        for column in 0..=row {
            let known = dot(&lower[row][..column], &lower[column][..column]);
            let rest = matrix[row][column] - known;
            if row == column {
                if !(rest > 0.0 && rest.is_finite()) {
                    return None;
                }
                lower[row][row] = rest.sqrt();
            } else {
                lower[row][column] = rest / lower[column][column];
            }
        }
    }
    Some(lower)
}

/// Solves `L y = right`.
fn forward(lower: &[Vec<f64>], right: &[f64]) -> Vec<f64> {
    let mut found: Vec<f64> = Vec::with_capacity(right.len());
    for (row, value) in lower.iter().zip(right) {
        let known = dot(&row[..found.len()], &found);
        found.push((value - known) / row[found.len()]);
    }
    found
}

/// Solves `L' x = right`.
fn backward(lower: &[Vec<f64>], right: &[f64]) -> Vec<f64> {
    let mut found = right.to_vec();
    for k in (0..found.len()).rev() {
        found[k] /= lower[k][k];
        let value = found[k];
        for (own, factor) in found[..k].iter_mut().zip(&lower[k]) {
            *own -= factor * value;
        }
    }
    found
}

/// A direction as a sum of others, as far as possible, and what is left of it.
fn split(direction: &[f64], others: &[&[f64]]) -> (Vec<f64>, Vec<f64>) {
    // An orthogonal basis by Gram and Schmidt, with every step done twice.
    let mut basis: Vec<Vec<f64>> = Vec::new();
    let mut parts: Vec<Vec<f64>> = Vec::new();
    for other in others {
        let (mut rest, mut own) = (other.to_vec(), vec![0.0; basis.len()]);
        for _ in 0..2 {
            for (unit, sum) in basis.iter().zip(&mut own) {
                let part = dot(unit, &rest);
                rest.iter_mut().zip(unit).for_each(|(rest, unit)| *rest -= part * unit);
                *sum += part;
            }
        }
        let length = dot(&rest, &rest).sqrt();
        own.push(length);
        for value in &mut rest {
            *value /= length;
        }
        basis.push(rest);
        parts.push(own);
    }
    let mut rest = direction.to_vec();
    let mut sums = vec![0.0; basis.len()];
    for _ in 0..2 {
        for (unit, sum) in basis.iter().zip(&mut sums) {
            let part = dot(unit, &rest);
            rest.iter_mut().zip(unit).for_each(|(rest, unit)| *rest -= part * unit);
            *sum += part;
        }
    }
    for k in (0..sums.len()).rev() {
        sums[k] /= parts[k][k];
        let value = sums[k];
        for (sum, part) in sums[..k].iter_mut().zip(&parts[k]) {
            *sum -= part * value;
        }
    }
    (sums, rest)
}

/// What is left of a unit direction that is a sum of others, through rounding.
const NOTHING: f64 = 1e-9;

/// Finds the `x` with the lowest `x' L L' x / 2 + slope * x` that keeps all limits,
/// or nothing if there is none.
pub(crate) fn lowest(lower: &[Vec<f64>], slope: &[f64], limits: &[AtLeast]) -> Option<Lowest> {
    // With `y = L' x`, it is the closest place to `-L^-1 slope`.
    let mut place: Vec<f64> = forward(lower, slope).iter().map(|value| -value).collect();
    let mut rows = Vec::with_capacity(limits.len());
    for limit in limits {
        let row = forward(lower, &limit.row);
        let length = dot(&row, &row).sqrt();
        // A row of zeros says nothing about the place.
        let scale = if length > 0.0 { length.recip() } else { 0.0 };
        if length == 0.0 && limit.bound > 0.0 {
            return None;
        }
        let row: Vec<f64> = row.iter().map(|value| value * scale).collect();
        rows.push((row, limit.bound * scale, scale));
    }
    let mut active: Vec<usize> = Vec::new();
    let mut forces: Vec<f64> = Vec::new();
    for _ in 0..50 * (rows.len() + place.len() + 1) {
        let size = place.iter().fold(1.0_f64, |most, value| most.max(value.abs()));
        let mut worst: Option<(usize, f64)> = None;
        for (k, (row, bound, _)) in rows.iter().enumerate() {
            let slack = dot(row, &place) - bound;
            if slack < -1e-11 * size.max(bound.abs())
                && !active.contains(&k)
                && worst.is_none_or(|(_, least)| slack < least)
            {
                worst = Some((k, slack));
            }
        }
        let Some((new, mut slack)) = worst else {
            let mut all = vec![0.0; rows.len()];
            for (k, force) in active.iter().zip(&forces) {
                all[*k] = force * rows[*k].2;
            }
            return Some(Lowest { place: backward(lower, &place), forces: all });
        };
        let mut force = 0.0;
        loop {
            let own: Vec<&[f64]> = active.iter().map(|k| &rows[*k].0[..]).collect();
            let (parts, rest) = split(&rows[new].0, &own);
            let speed = dot(&rest, &rest);
            // How far until a limit that is met no longer holds the place.
            let mut first: Option<(usize, f64)> = None;
            for (k, (force, part)) in forces.iter().zip(&parts).enumerate() {
                if *part > 0.0 && first.is_none_or(|(_, least)| force / part < least) {
                    first = Some((k, force / part));
                }
            }
            let whole = (speed > NOTHING * NOTHING).then_some(-slack / speed);
            let length = match (whole, first) {
                (None, None) => return None,
                (Some(whole), Some((_, part))) => whole.min(part),
                (Some(whole), None) => whole,
                (None, Some((_, part))) => part,
            };
            if whole.is_some() {
                place.iter_mut().zip(&rest).for_each(|(own, rest)| *own += length * rest);
                slack += length * speed;
            }
            forces.iter_mut().zip(&parts).for_each(|(own, part)| *own -= length * part);
            force += length;
            if whole == Some(length) {
                active.push(new);
                forces.push(force);
                break;
            }
            let (gone, _) = first?;
            active.remove(gone);
            forces.remove(gone);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Draws;

    fn limit(row: &[f64], bound: f64) -> AtLeast {
        AtLeast { row: row.to_vec(), bound }
    }

    #[test]
    fn a_published_problem_has_its_solution() {
        // The example of Goldfarb and Idnani (1983).
        let lower = factor(&[vec![4.0, -2.0], vec![-2.0, 4.0]]).unwrap();
        let limits = [limit(&[1.0, 0.0], 0.0), limit(&[0.0, 1.0], 0.0), limit(&[1.0, 1.0], 2.0)];
        let found = lowest(&lower, &[6.0, 0.0], &limits).unwrap();
        assert!((found.place[0] - 0.5).abs() < 1e-12, "{found:?}");
        assert!((found.place[1] - 1.5).abs() < 1e-12, "{found:?}");
        assert!(found.forces[0] == 0.0 && (found.forces[2] - 5.0).abs() < 1e-12, "{found:?}");
    }

    #[test]
    fn limits_that_conflict_have_no_solution() {
        let lower = factor(&[vec![1.0, 0.0], vec![0.0, 1.0]]).unwrap();
        let limits = [limit(&[1.0, 1.0], 2.0), limit(&[-1.0, -1.0], -1.0)];
        assert!(lowest(&lower, &[0.0, 0.0], &limits).is_none());
        assert!(lowest(&lower, &[0.0, 0.0], &[limit(&[0.0, 0.0], 1.0)]).is_none());
        // Twice the same one is no conflict, and neither is an equation.
        let twice = [limits[0].clone(), limits[0].clone(), limit(&[-1.0, -1.0], -2.0)];
        let found = lowest(&lower, &[0.0, 0.0], &twice).unwrap();
        assert!((found.place[0] - 1.0).abs() < 1e-12, "{found:?}");
        assert!(factor(&[vec![-1.0]]).is_none());
    }

    #[test]
    fn random_problems_satisfy_the_conditions_of_their_solution() {
        for run in 0..200 {
            let mut draws = Draws::new(7, run);
            let mut number = || 2.0 * draws.number() - 1.0;
            let count = 5;
            let half: Vec<Vec<f64>> =
                (0..count).map(|_| (0..count).map(|_| number()).collect()).collect();
            let entry = |a: usize, b: usize| dot(&half[a], &half[b]) + f64::from(a == b) * 0.1;
            let matrix: Vec<Vec<f64>> =
                (0..count).map(|a| (0..count).map(|b| entry(a, b)).collect()).collect();
            let slope: Vec<f64> = (0..count).map(|_| number()).collect();
            let inside: Vec<f64> = (0..count).map(|_| number()).collect();
            let limits: Vec<AtLeast> = (0..12)
                .map(|_| {
                    let row: Vec<f64> = (0..count).map(|_| number()).collect();
                    let bound = dot(&row, &inside) - 0.05 * number().abs();
                    AtLeast { row, bound }
                })
                .collect();
            let found = lowest(&factor(&matrix).unwrap(), &slope, &limits).unwrap();
            for k in 0..count {
                let push: f64 =
                    limits.iter().zip(&found.forces).map(|(own, force)| own.row[k] * force).sum();
                let error = dot(&matrix[k], &found.place) + slope[k] - push;
                assert!(error.abs() < 1e-9, "run {run}: {error}");
            }
            for (own, force) in limits.iter().zip(&found.forces) {
                let slack = dot(&own.row, &found.place) - own.bound;
                assert!(slack > -1e-9 && *force >= -1e-9, "run {run}: {slack}, {force}");
                assert!(slack * force < 1e-8, "run {run}: {slack}, {force}");
            }
        }
    }
}
