//! Chooses the order of elimination before a run.
//!
//! The entries of a matrix change while a model runs, but a fixed cost needs an
//! order that does not. So the matrix is examined for many situations at once:
//! each condition true and false, each mode of a chart, and different values.
//! An entry becomes a pivot only if it is large enough in all of them. What
//! remains, usually the few equations that a switch exchanges, forms a small
//! full matrix. It is factored with Householder reflections, which need no
//! pivots and are stable for any values.

use std::collections::{BTreeMap, BTreeSet};

use crate::program::index;

/// A pivot must have at least this size relative to its column.
const PIVOT: f64 = 0.01;

/// An entry this small, relative to its column before the elimination, may be
/// nothing but round-off.
const NOTHING: f64 = 1e-10;

/// No pivot may make an entry larger than this, relative to its column before
/// the elimination. `PIVOT` alone would let entries grow a hundred times with each
/// pivot, and after a few of them many digits would be lost.
const GROWTH: f64 = 1000.0;

/// Instructions for solving `M x = b` that do not depend on the values.
///
/// The matrix lives in a list of cells. Cells that take part in the
/// elimination have fixed positions, also those that are zero at first. In this
/// order:
///
/// 1. For each of [`factor`](Self::factor): divide one cell by another, or
///    subtract a product of two.
/// 2. Factor the [`kernel`](Self::kernel).
/// 3. For each of [`forward`](Self::forward): `b[target] -= cell * b[source]`.
/// 4. Solve the kernel for its unknowns.
/// 5. For each of [`backward`](Self::backward): `b[target] -= cell * x[source]`
///    or `x[column] = b[row] / cell`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Elimination {
    /// Number of equations and unknowns.
    pub size: usize,
    /// Number of cells.
    pub cells: usize,
    /// Pivots in the order of elimination, without those of the kernel.
    pub pivots: Vec<Pivot>,
    /// How to factor the matrix.
    pub factor: Vec<FactorStep>,
    /// How to treat the right side before the kernel.
    pub forward: Vec<Update>,
    /// How to find the unknowns after the kernel.
    pub backward: Vec<BackwardStep>,
    /// The part for which no pivots could be chosen beforehand.
    pub kernel: Kernel,
}

/// An entry that is divided by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pivot {
    /// The equation it uses up.
    pub row: u32,
    /// The unknown it determines.
    pub column: u32,
    /// Its place.
    pub cell: u32,
}

/// One step of a factorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactorStep {
    /// `cells[cell] /= cells[pivot]`
    Divide {
        /// What is divided.
        cell: u32,
        /// By what.
        pivot: u32,
    },
    /// `cells[cell] -= cells[left] * cells[right]`
    Subtract {
        /// What is changed.
        cell: u32,
        /// One factor.
        left: u32,
        /// The other factor.
        right: u32,
    },
}

/// `target -= cell * source` for entries of the right side or the solution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Update {
    /// The equation whose right side changes.
    pub target: u32,
    /// The factor.
    pub cell: u32,
    /// An equation in the forward part, an unknown in the backward part.
    pub source: u32,
}

/// One step of finding the unknowns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackwardStep {
    /// `b[target] -= cells[cell] * x[source]`
    Subtract(Update),
    /// `x[pivot.column] = b[pivot.row] / cells[pivot.cell]`
    Divide(Pivot),
}

/// A full square matrix, stored column by column from cell `start` on.
///
/// It is factored as in LAPACK's `geqr2`: for each column `j` a reflection
/// `I - beta v v'` turns the entries below the diagonal into zeros.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Kernel {
    /// Its equations.
    pub rows: Vec<u32>,
    /// Its unknowns.
    pub columns: Vec<u32>,
    /// The first cell.
    pub start: u32,
}

/// Entries of a matrix by row and column, each with one value for every
/// situation.
pub(crate) type Samples = BTreeMap<(usize, usize), Vec<f64>>;

/// The matrix during the choice.
struct Active {
    rows: Vec<BTreeMap<usize, Vec<f64>>>,
    columns: Vec<BTreeSet<usize>>,
    open_rows: BTreeSet<usize>,
    open_columns: BTreeSet<usize>,
    /// The largest entry of each column in each situation before the
    /// elimination.
    sizes: Vec<Vec<f64>>,
}

impl Active {
    /// Whether an entry is a good pivot in every situation.
    fn suits(&self, row: usize, column: usize) -> bool {
        let own = &self.rows[row][&column];
        own.iter().enumerate().all(|(k, value)| {
            let entries = self.columns[column].iter().map(|other| self.rows[*other][&column][k]);
            let largest = entries.fold(0.0_f64, |largest, entry| largest.max(entry.abs()));
            value.is_finite()
                && value.abs() > NOTHING * self.sizes[column][k]
                && value.abs() >= PIVOT * largest
                && self.growth(row, column, k) <= GROWTH
        })
    }

    /// The largest entry that a pivot leaves behind in one situation, relative
    /// to its column before the elimination.
    fn growth(&self, row: usize, column: usize, k: usize) -> f64 {
        let own = &self.rows[row];
        let mut largest = 0.0_f64;
        for other in self.columns[column].iter().filter(|other| **other != row) {
            let target = &self.rows[*other];
            let factor = target[&column][k] / own[&column][k];
            for (place, value) in own.iter().filter(|(place, _)| **place != column) {
                let old = target.get(place).map_or(0.0, |values| values[k]);
                let new = (old - factor * value[k]).abs();
                if new > 0.0 {
                    largest = largest.max(new / self.sizes[*place][k]);
                }
            }
        }
        largest
    }

    /// The best pivot by the count of Markowitz, which limits new entries.
    fn pivot(&self) -> Option<(usize, usize)> {
        let mut candidates = Vec::new();
        for &row in &self.open_rows {
            let across = self.rows[row].len();
            for &column in self.rows[row].keys() {
                candidates.push(((across - 1) * (self.columns[column].len() - 1), row, column));
            }
        }
        candidates.sort_unstable();
        candidates.into_iter().map(|(_, r, c)| (r, c)).find(|(r, c)| self.suits(*r, *c))
    }
}

/// Which cell belongs to which entry, and the instructions.
pub(crate) struct Chosen {
    pub elimination: Elimination,
    pub cells: BTreeMap<(usize, usize), u32>,
}

/// Chooses pivots for a square matrix.
pub(crate) fn choose(size: usize, samples: &Samples) -> Chosen {
    let count = samples.values().map(Vec::len).max().unwrap_or(0);
    let mut active = Active {
        rows: vec![BTreeMap::new(); size],
        columns: vec![BTreeSet::new(); size],
        open_rows: (0..size).collect(),
        open_columns: (0..size).collect(),
        sizes: vec![vec![0.0; count]; size],
    };
    for ((row, column), values) in samples {
        for (size, value) in active.sizes[*column].iter_mut().zip(values) {
            *size = size.max(value.abs());
        }
        active.rows[*row].insert(*column, values.clone());
        active.columns[*column].insert(*row);
    }
    let mut cells: BTreeMap<(usize, usize), u32> = BTreeMap::new();
    for place in samples.keys() {
        let next = index(cells.len());
        cells.insert(*place, next);
    }
    let mut elimination = Elimination { size, ..Elimination::default() };
    // For each pivot, the other unknowns in its equation.
    let mut upper: Vec<Vec<(usize, u32)>> = Vec::new();
    while let Some((row, column)) = active.pivot() {
        let own = std::mem::take(&mut active.rows[row]);
        active.open_rows.remove(&row);
        active.open_columns.remove(&column);
        for other in own.keys() {
            active.columns[*other].remove(&row);
        }
        let pivot = Pivot { row: index(row), column: index(column), cell: cells[&(row, column)] };
        let below = std::mem::take(&mut active.columns[column]);
        for &target in &below {
            let mut factor = active.rows[target].remove(&column).unwrap_or_default();
            factor.iter_mut().zip(&own[&column]).for_each(|(value, pivot)| *value /= pivot);
            let left = cells[&(target, column)];
            elimination.factor.push(FactorStep::Divide { cell: left, pivot: pivot.cell });
            elimination.forward.push(Update {
                target: index(target),
                cell: left,
                source: index(row),
            });
            for (other, values) in own.iter().filter(|(other, _)| **other != column) {
                let next = index(cells.len());
                let cell = *cells.entry((target, *other)).or_insert(next);
                let right = cells[&(row, *other)];
                elimination.factor.push(FactorStep::Subtract { cell, left, right });
                active.columns[*other].insert(target);
                let entry = active.rows[target].entry(*other).or_insert_with(|| vec![0.0; count]);
                for ((entry, factor), value) in entry.iter_mut().zip(&factor).zip(values) {
                    *entry -= factor * value;
                }
            }
        }
        let others = own.keys().filter(|other| **other != column);
        upper.push(others.map(|other| (*other, cells[&(row, *other)])).collect());
        elimination.pivots.push(pivot);
    }
    for (pivot, others) in elimination.pivots.iter().zip(&upper).rev() {
        for &(source, cell) in others {
            let update = Update { target: pivot.row, cell, source: index(source) };
            elimination.backward.push(BackwardStep::Subtract(update));
        }
        elimination.backward.push(BackwardStep::Divide(*pivot));
    }
    place_kernel(&active, &mut cells, &mut elimination);
    Chosen { elimination, cells }
}

/// Moves the cells of the kernel to the end, in the order of a full matrix.
fn place_kernel(
    active: &Active,
    cells: &mut BTreeMap<(usize, usize), u32>,
    elimination: &mut Elimination,
) {
    // Cells keep their numbers except those of the kernel, which leave gaps
    // that are closed here.
    let inside = |(row, column): &(usize, usize)| {
        active.open_rows.contains(row) && active.open_columns.contains(column)
    };
    let mut moved = vec![0; cells.len()];
    let mut outside: Vec<u32> =
        cells.iter().filter(|(place, _)| !inside(place)).map(|(_, cell)| *cell).collect();
    outside.sort_unstable();
    for (new, old) in outside.iter().enumerate() {
        moved[*old as usize] = index(new);
    }
    let start = outside.len();
    let height = active.open_rows.len();
    for (across, column) in active.open_columns.iter().enumerate() {
        for (down, row) in active.open_rows.iter().enumerate() {
            let new = index(start + across * height + down);
            if let Some(old) = cells.insert((*row, *column), new) {
                moved[old as usize] = new;
            }
        }
    }
    for (place, cell) in cells.iter_mut() {
        if !inside(place) {
            *cell = moved[*cell as usize];
        }
    }
    let change = |cell: &mut u32| *cell = moved[*cell as usize];
    for step in &mut elimination.factor {
        match step {
            FactorStep::Divide { cell, pivot } => [cell, pivot].into_iter().for_each(change),
            FactorStep::Subtract { cell, left, right } => {
                [cell, left, right].into_iter().for_each(change);
            }
        }
    }
    elimination.pivots.iter_mut().for_each(|pivot| change(&mut pivot.cell));
    elimination.forward.iter_mut().for_each(|update| change(&mut update.cell));
    for step in &mut elimination.backward {
        match step {
            BackwardStep::Subtract(update) => change(&mut update.cell),
            BackwardStep::Divide(pivot) => change(&mut pivot.cell),
        }
    }
    elimination.cells = start + height * height;
    elimination.kernel = Kernel {
        rows: active.open_rows.iter().map(|row| index(*row)).collect(),
        columns: active.open_columns.iter().map(|column| index(*column)).collect(),
        start: index(start),
    };
}
