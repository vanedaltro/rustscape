//! Repeated solutions of sparse systems with one pattern.

use std::collections::BTreeMap;

use rustscape_solve::linear::{LinearSolver, Pattern, Scalar, Singular, Sparse};

/// A square matrix given by entries at fixed places.
pub(crate) struct Factored<T: Scalar> {
    /// Row and column of each stored entry, column by column.
    places: Vec<(usize, usize)>,
    /// The stored entry that each given one adds to.
    slots: Vec<usize>,
    values: Vec<T>,
    size: usize,
    solver: Option<Sparse<T>>,
}

impl<T: Scalar> Factored<T> {
    /// Prepares for a matrix with entries at places, which may repeat.
    pub fn new(size: usize, given: impl Iterator<Item = (usize, usize)>) -> Result<Self, Singular> {
        let given: Vec<(usize, usize)> = given.map(|(row, column)| (column, row)).collect();
        let mut slots: BTreeMap<(usize, usize), usize> =
            given.iter().map(|place| (*place, 0)).collect();
        let mut columns = vec![Vec::new(); size];
        for (slot, ((column, row), position)) in slots.iter_mut().enumerate() {
            *position = slot;
            columns[*column].push(*row);
        }
        let solver = match size {
            0 => None,
            _ => Some(Sparse::with_pattern(Pattern::new(&columns))?),
        };
        Ok(Self {
            places: slots.keys().map(|(column, row)| (*row, *column)).collect(),
            slots: given.iter().map(|place| slots[place]).collect(),
            values: vec![T::default(); slots.len()],
            size,
            solver,
        })
    }

    /// Takes the values of all entries in the order in which the places were
    /// given.
    pub fn load(&mut self, given: impl Iterator<Item = T>) -> Result<(), Singular> {
        self.values.fill(T::default());
        for (slot, value) in self.slots.iter().zip(given) {
            self.values[*slot] += value;
        }
        match &mut self.solver {
            Some(solver) => solver.factor(&self.values),
            None => Ok(()),
        }
    }

    /// Solves without a check of the result.
    pub fn solve_once(&mut self, right: &mut [T]) {
        if let Some(solver) = &mut self.solver {
            solver.solve(right);
        }
    }

    /// Entries with their places.
    pub fn entries(&self) -> impl Iterator<Item = (usize, usize, T)> + '_ {
        self.places.iter().zip(&self.values).map(|((row, column), value)| (*row, *column, *value))
    }

    /// Solves and corrects the solution once more, so that small unknowns next
    /// to large ones are right too.
    pub fn solve(&mut self, right: &[T]) -> Vec<T> {
        debug_assert_eq!(right.len(), self.size);
        let mut solution = right.to_vec();
        self.solve_once(&mut solution);
        let mut error = right.to_vec();
        for (row, column, value) in self.entries() {
            error[row] -= value * solution[column];
        }
        self.solve_once(&mut error);
        if error.iter().all(|value| value.is_finite()) {
            solution.iter_mut().zip(&error).for_each(|(value, change)| *value += *change);
        }
        solution
    }
}
