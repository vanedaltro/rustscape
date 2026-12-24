//! Solves linear equations in an order that was chosen beforehand.

use crate::order::{BackwardStep, Elimination, FactorStep};
use crate::plan::SINGULAR;

/// The matrix and its right side.
#[derive(Debug, Clone)]
pub(crate) struct Solver {
    pub cells: Vec<f64>,
    /// The right side by equation.
    pub right: Vec<f64>,
    /// The solution by unknown.
    pub solution: Vec<f64>,
    /// The part of the right side that belongs to the kernel.
    dense: Vec<f64>,
    /// The first element of each reflection vector, and its factor.
    pub reflections: Vec<(f64, f64)>,
    /// Whether a pivot was zero in the last factorisation.
    pub singular: bool,
    pub operations: u64,
}

/// `a / b`, or zero if `b` is zero or not a number. Then an unknown that is not
/// determined does not change.
fn divide(a: f64, b: f64) -> f64 {
    if b != 0.0 && b.is_finite() { a / b } else { 0.0 }
}

impl Solver {
    pub fn new(plan: &Elimination) -> Self {
        let kernel = plan.kernel.rows.len();
        Self {
            cells: vec![0.0; plan.cells],
            right: vec![0.0; plan.size],
            solution: vec![0.0; plan.size],
            dense: vec![0.0; kernel],
            reflections: vec![(0.0, 0.0); kernel],
            singular: false,
            operations: 0,
        }
    }

    /// Factors the matrix in the cells.
    pub fn factor(&mut self, plan: &Elimination) {
        let cells = &mut self.cells;
        for step in &plan.factor {
            match *step {
                FactorStep::Divide { cell, pivot } => {
                    cells[cell as usize] = divide(cells[cell as usize], cells[pivot as usize]);
                }
                FactorStep::Subtract { cell, left, right } => {
                    cells[cell as usize] -= cells[left as usize] * cells[right as usize];
                }
            }
            self.operations += 1;
        }
        self.singular = false;
        for pivot in &plan.pivots {
            let value = cells[pivot.cell as usize];
            self.singular |= value == 0.0 || !value.is_finite();
        }
        self.operations += plan.pivots.len() as u64;
        self.reflect(plan.kernel.start as usize);
    }

    /// Factors the kernel, which starts at a cell.
    fn reflect(&mut self, start: usize) {
        let size = self.dense.len();
        let cells = &mut self.cells[start..];
        for column in 0..size {
            let (own, later) = cells[column * size..].split_at_mut(size);
            let above: f64 = own[..column].iter().map(|x| x * x).sum();
            let below: f64 = own[column..].iter().map(|x| x * x).sum();
            self.operations += 2 * size as u64;
            let diagonal = own[column];
            let length = below.sqrt();
            let end = if diagonal > 0.0 { -length } else { length };
            let small = below <= SINGULAR * SINGULAR * (above + below) || !below.is_finite();
            self.singular |= small;
            let first = diagonal - end;
            // Half the square of the length of the vector.
            let factor = divide(1.0, below - diagonal * end);
            own[column] = if small { 0.0 } else { end };
            self.reflections[column] = (first, factor);
            for other in later.chunks_exact_mut(size) {
                let vector = &own[column + 1..];
                let rest = &mut other[column..];
                apply(self.reflections[column], vector, rest);
                self.operations += 4 * rest.len() as u64;
            }
        }
    }

    /// Solves for the right side.
    pub fn solve(&mut self, plan: &Elimination) {
        let cells = std::mem::take(&mut self.cells);
        let reflections = std::mem::take(&mut self.reflections);
        self.solve_with(plan, &cells, &reflections);
        (self.cells, self.reflections) = (cells, reflections);
    }

    /// Solves for the right side with factors that are kept elsewhere.
    pub fn solve_with(&mut self, plan: &Elimination, cells: &[f64], reflections: &[(f64, f64)]) {
        let right = &mut self.right;
        for step in &plan.forward {
            right[step.target as usize] -= cells[step.cell as usize] * right[step.source as usize];
        }
        self.operations += plan.forward.len() as u64;

        let kernel = &plan.kernel;
        let size = kernel.rows.len();
        let factors = &cells[kernel.start as usize..];
        for (value, row) in self.dense.iter_mut().zip(&kernel.rows) {
            *value = right[*row as usize];
        }
        for column in 0..size {
            let vector = &factors[column * size + column + 1..(column + 1) * size];
            apply(reflections[column], vector, &mut self.dense[column..]);
            self.operations += 4 * (size - column) as u64;
        }
        for column in (0..size).rev() {
            let upper = &factors[column * size..(column + 1) * size];
            let value = divide(self.dense[column], upper[column]);
            for (above, factor) in self.dense[..column].iter_mut().zip(upper) {
                *above -= factor * value;
            }
            self.dense[column] = value;
            self.operations += 2 * column as u64 + 1;
        }
        for (value, column) in self.dense.iter().zip(&kernel.columns) {
            self.solution[*column as usize] = *value;
        }

        let solution = &mut self.solution;
        for step in &plan.backward {
            match *step {
                BackwardStep::Subtract(update) => {
                    right[update.target as usize] -=
                        cells[update.cell as usize] * solution[update.source as usize];
                }
                BackwardStep::Divide(pivot) => {
                    solution[pivot.column as usize] =
                        divide(right[pivot.row as usize], cells[pivot.cell as usize]);
                }
            }
            self.operations += 1;
        }
    }
}

/// Applies a reflection to a vector of the same length plus one.
fn apply((first, factor): (f64, f64), vector: &[f64], to: &mut [f64]) {
    let Some((head, tail)) = to.split_first_mut() else { return };
    let sum = first * *head + vector.iter().zip(&*tail).map(|(v, x)| v * x).sum::<f64>();
    let scaled = factor * sum;
    *head -= scaled * first;
    tail.iter_mut().zip(vector).for_each(|(x, v)| *x -= scaled * v);
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::Solver;
    use crate::order::{Samples, choose};

    /// Solves with an order that was chosen for several matrices, and returns
    /// the largest error of the equations for each of them.
    fn errors(matrices: &[Vec<Vec<f64>>]) -> (usize, Vec<f64>) {
        let size = matrices[0].len();
        let mut samples = Samples::new();
        for row in 0..size {
            for column in 0..size {
                let values: Vec<f64> = matrices.iter().map(|matrix| matrix[row][column]).collect();
                if values.iter().any(|value| *value != 0.0) {
                    samples.insert((row, column), values);
                }
            }
        }
        let chosen = choose(size, &samples);
        let mut solver = Solver::new(&chosen.elimination);
        let mut operations = Vec::new();
        let errors = matrices.iter().map(|matrix| {
            let before = solver.operations;
            solver.cells.fill(0.0);
            for (place, cell) in &chosen.cells {
                solver.cells[*cell as usize] =
                    if samples.contains_key(place) { matrix[place.0][place.1] } else { 0.0 };
            }
            let right: Vec<f64> = (1..).map(f64::from).map(f64::sqrt).take(size).collect();
            solver.right.copy_from_slice(&right);
            solver.factor(&chosen.elimination);
            solver.solve(&chosen.elimination);
            assert!(!solver.singular);
            operations.push(solver.operations - before);
            let product = |row: &Vec<f64>| -> f64 {
                row.iter().zip(&solver.solution).map(|(a, x)| a * x).sum()
            };
            let size = solver.solution.iter().fold(1.0_f64, |largest, x| largest.max(x.abs()));
            let errors = matrix.iter().zip(&right).map(|(row, b)| (product(row) - b).abs() / size);
            errors.fold(0.0, f64::max)
        });
        let errors = errors.collect();
        assert!(operations.iter().all(|count| *count == operations[0]));
        (chosen.elimination.kernel.rows.len(), errors)
    }

    #[test]
    fn exchanged_equations_form_a_kernel() {
        let first = vec![vec![1.0, 0.0, 0.0], vec![0.0, 1.0, 0.0], vec![3.0, 1.0, 1.0]];
        let mut second = first.clone();
        second.swap(0, 1);
        let (kernel, errors) = errors(&[first, second]);
        assert_eq!(kernel, 2);
        assert!(errors.iter().all(|error| *error < 1e-14), "{errors:?}");
    }

    /// Small pivots after each other once made entries a million times larger
    /// here, and five digits were lost.
    #[test]
    fn entries_do_not_grow_much() {
        let matrix = |entries: &[(usize, usize, f64)], turn: usize| {
            let mut rows = vec![vec![0.0; 6]; 6];
            for (k, row) in rows.iter_mut().enumerate() {
                row[k] = 8.0;
            }
            for (row, column, value) in entries {
                rows[*row][*column] += value;
            }
            rows.swap(0, turn);
            rows
        };
        let (_, errors) = errors(&[
            matrix(
                &[
                    (0, 0, -0.4929),
                    (0, 2, 0.0202),
                    (0, 3, -0.1217),
                    (1, 3, -0.905),
                    (2, 1, 0.8589),
                    (2, 5, 0.0127),
                    (3, 0, -0.2985),
                ],
                1,
            ),
            matrix(&[(1, 3, 0.2289), (1, 5, 0.9226), (3, 2, -0.8768)], 5),
            matrix(&[(0, 5, -0.7398), (1, 3, -0.3834)], 0),
        ]);
        assert!(errors.iter().all(|error| *error < 1e-11), "{errors:?}");
    }

    #[test]
    fn what_is_not_determined_is_flagged() {
        let mut samples = Samples::new();
        for (row, column) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            samples.insert((row, column), vec![1.0, f64::from(u8::from(row == column))]);
        }
        let chosen = choose(2, &samples);
        let mut solver = Solver::new(&chosen.elimination);
        solver.cells.fill(1.0);
        solver.right.fill(3.0);
        solver.factor(&chosen.elimination);
        solver.solve(&chosen.elimination);
        assert!(solver.singular);
        assert!(solver.solution.iter().all(|value| value.is_finite()));
    }

    proptest! {
        /// Rows with a large entry on the diagonal, exchanged differently in
        /// each matrix, so that parts of them need the kernel.
        #[test]
        fn one_order_solves_all_matrices(
            entries in prop::collection::vec(
                prop::collection::vec(prop::option::weighted(0.4, -1.0..1.0_f64), 36), 3),
            turns in prop::collection::vec(0..6_usize, 3),
        ) {
            let matrix = |entries: &Vec<Option<f64>>, turn: usize| {
                let entry = |row: usize, column: usize| {
                    entries[6 * row + column].unwrap_or(0.0)
                        + if row == column { 8.0 } else { 0.0 }
                };
                let mut rows: Vec<Vec<f64>> =
                    (0..6).map(|row| (0..6).map(|column| entry(row, column)).collect()).collect();
                rows.swap(0, turn);
                rows
            };
            let matrices: Vec<_> =
                entries.iter().zip(turns).map(|(list, turn)| matrix(list, turn)).collect();
            let (_, errors) = errors(&matrices);
            prop_assert!(errors.iter().all(|error| *error < 1e-11), "{:?}", errors);
        }
    }
}
