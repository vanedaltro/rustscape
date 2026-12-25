//! Which charges of a device are independent of each other.
//!
//! A model gives the charge at each of its nodes. Together they are zero, since
//! what flows into a device also leaves it. A solver that integrated all of
//! them would not know this: after a jump of a voltage, it would look for
//! voltages that belong to charges which cannot exist together. Therefore only
//! independent ones are integrated, and the others are sums of these.

/// How the charge at a node is found.
#[derive(Debug, Clone, PartialEq)]
pub enum Charge {
    /// It never changes.
    None,
    /// It is a quantity of its own.
    Own,
    /// It is a sum of others with constant factors, but for a constant.
    Sum(Vec<(usize, f64)>),
}

/// How small a rest must be, compared to the row itself, to be nothing.
const NOTHING: f64 = 1e-9;

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn size(a: &[f64]) -> f64 {
    a.iter().fold(0.0, |most: f64, a| most.max(a.abs()))
}

/// Independent rows that were found so far.
#[derive(Default)]
struct Basis {
    rows: Vec<usize>,
    /// Vectors of length one at right angles to each other.
    axes: Vec<Vec<f64>>,
    /// For each row, its parts along the axes up to its own.
    parts: Vec<Vec<f64>>,
}

impl Basis {
    /// The parts of a vector along the axes, and what is left of it.
    fn split(&self, vector: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mut rest = vector.to_vec();
        let mut parts = vec![0.0; self.axes.len()];
        // The second time removes the rounding errors of the first.
        for _ in 0..2 {
            for (axis, part) in self.axes.iter().zip(&mut parts) {
                let along = dot(axis, &rest);
                *part += along;
                rest.iter_mut().zip(axis).for_each(|(rest, axis)| *rest -= along * axis);
            }
        }
        (parts, rest)
    }

    /// The factors of the rows for a vector with some parts.
    fn factors(&self, mut parts: Vec<f64>) -> Vec<(usize, f64)> {
        let mut factors = Vec::new();
        for (k, own) in self.parts.iter().enumerate().rev() {
            let factor = parts[k] / own[k];
            parts.iter_mut().zip(own).for_each(|(part, own)| *part -= factor * own);
            // Charges add up exactly, so nearly all factors are whole.
            let whole = factor.round();
            let factor = if (factor - whole).abs() < 1e-6 { whole } else { factor };
            if factor != 0.0 {
                factors.push((self.rows[k], factor));
            }
        }
        factors.reverse();
        factors
    }
}

/// Finds out how each charge can be found. `rows` has for each the derivatives
/// at several points, or nothing if it certainly has none; only those with the
/// same `kind` are compared.
pub fn sort(rows: &[Option<Vec<f64>>], kind: &[&str]) -> Vec<Charge> {
    let mut result = vec![Charge::None; rows.len()];
    let mut names: Vec<&str> = kind.to_vec();
    names.sort_unstable();
    names.dedup();
    for name in names {
        let mut basis = Basis::default();
        for (k, row) in rows.iter().enumerate().filter(|(k, _)| kind[*k] == name) {
            let Some(row) = row else { continue };
            let length = size(row);
            if length == 0.0 {
                continue;
            }
            let unit: Vec<f64> = row.iter().map(|x| x / length).collect();
            let (parts, rest) = basis.split(&unit);
            let left = dot(&rest, &rest).sqrt();
            result[k] = if left <= NOTHING {
                let parts = parts.iter().map(|part| part * length).collect();
                Charge::Sum(basis.factors(parts))
            } else {
                let mut parts: Vec<f64> = parts.iter().map(|part| part * length).collect();
                parts.push(left * length);
                basis.parts.push(parts);
                basis.axes.push(rest.iter().map(|x| x / left).collect());
                basis.rows.push(k);
                Charge::Own
            };
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_that_add_up_to_zero_are_one_less() {
        // Three nodes with charges that depend on two differences, at two points.
        let a = vec![2e-15, -1e-15, -1e-15, 3e-15, -2e-15, -1e-15];
        let b = vec![-1e-15, 3e-15, -2e-15, -1e-15, 1e-15, 0.0];
        let c: Vec<f64> = a.iter().zip(&b).map(|(a, b)| -a - b).collect();
        let rows = [Some(a.clone()), None, Some(b), Some(c), Some(vec![0.0; 6])];
        let found = sort(&rows, &["A"; 5]);
        let sum = Charge::Sum(vec![(0, -1.0), (2, -1.0)]);
        assert_eq!(found, [Charge::Own, Charge::None, Charge::Own, sum, Charge::None]);
        // Another kind has nothing to do with them.
        let negative = a.iter().map(|x| -x).collect();
        let found = sort(&[Some(a.clone()), Some(negative)], &["A", "W"]);
        assert_eq!(found, [Charge::Own, Charge::Own]);
        // A small part of its own is enough to be independent.
        let mut other: Vec<f64> = a.iter().map(|x| -x).collect();
        other[0] += 1e-20;
        assert_eq!(sort(&[Some(a.clone()), Some(other)], &["A"; 2]), [Charge::Own, Charge::Own]);
        let third = a.iter().map(|x| x / 3.0).collect();
        let found = sort(&[Some(a), Some(third)], &["A"; 2]);
        let Charge::Sum(factors) = &found[1] else { panic!("{found:?}") };
        assert!((factors[0].1 - 1.0 / 3.0).abs() < 1e-12);
    }
}
