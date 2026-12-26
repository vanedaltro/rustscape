//! Solving systems of linear equations.

use std::fmt::Debug;
use std::ops::{Add, AddAssign, Div, DivAssign, Mul, Sub, SubAssign};

use rustscape_compile::structure::Incidence;

use crate::complex::Complex;

const NONE: usize = usize::MAX;

/// A pivot on the preferred row is kept if it is at least this large relative
/// to the best one, because it preserves sparsity.
const PREFER: f64 = 1e-3;

/// Solutions with a larger error than this are corrected. The error is that of
/// an equation relative to its largest coefficient and the largest unknown.
const ACCURATE: f64 = 1e-12;

/// Old pivots are not reused once they are this small relative to their column.
const REUSE: f64 = 1e-6;

/// Factors with this many times the expected entries call for another order.
const CROWDED: usize = 2;

/// The positions of the nonzero entries of a square matrix, by column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    size: usize,
    /// Where the entries of each column start, and the end of the last.
    starts: Vec<usize>,
    rows: Vec<usize>,
}

impl Pattern {
    /// Builds a pattern from the rows of each column.
    ///
    /// # Panics
    ///
    /// Panics if a row is not smaller than the number of columns.
    #[must_use]
    pub fn new(columns: &[Vec<usize>]) -> Self {
        let size = columns.len();
        let mut starts = vec![0];
        let mut rows = Vec::new();
        for column in columns {
            assert!(column.iter().all(|row| *row < size), "row outside the matrix");
            rows.extend(column);
            starts.push(rows.len());
        }
        Self { size, starts, rows }
    }

    /// Number of rows and columns.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Number of entries.
    #[must_use]
    pub fn entries(&self) -> usize {
        self.rows.len()
    }

    fn column(&self, column: usize) -> std::ops::Range<usize> {
        self.starts[column]..self.starts[column + 1]
    }

    /// The row and column of an entry.
    pub(crate) fn place(&self, entry: usize) -> (usize, usize) {
        (self.rows[entry], self.starts.partition_point(|start| *start <= entry) - 1)
    }
}

/// The matrix has no usable pivot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Singular {
    /// The column that depends on others.
    pub column: usize,
}

/// The numbers that a matrix can consist of.
pub trait Scalar:
    Copy
    + Debug
    + Default
    + PartialEq
    + Send
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Mul<f64, Output = Self>
    + Div<Output = Self>
    + AddAssign
    + SubAssign
    + DivAssign
{
    /// A measure of the size that is cheap to compute. It differs from the
    /// absolute value by a factor of at most the square root of two.
    fn size(self) -> f64;

    /// Whether the number is neither infinite nor undefined.
    fn is_finite(self) -> bool;
}

impl Scalar for f64 {
    fn size(self) -> f64 {
        self.abs()
    }

    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

impl Scalar for Complex {
    fn size(self) -> f64 {
        self.re.abs() + self.im.abs()
    }

    fn is_finite(self) -> bool {
        self.is_finite()
    }
}

/// Solves systems whose matrices share one pattern.
pub trait LinearSolver<T: Scalar = f64>: Send {
    /// Prepares to solve with the given entries, which are in the order of the
    /// pattern.
    ///
    /// # Errors
    ///
    /// Fails if the matrix is singular or an entry is not finite.
    fn factor(&mut self, values: &[T]) -> Result<(), Singular>;

    /// Replaces a right-hand side by the solution. The matrix must have been
    /// factored successfully.
    fn solve(&mut self, right: &mut [T]);
}

/// Chooses a solver for a pattern.
///
/// # Errors
///
/// Fails if every matrix with this pattern is singular.
pub fn solver(pattern: Pattern) -> Result<Box<dyn LinearSolver>, Singular> {
    if pattern.size <= 8 {
        return Ok(Box::new(Dense::new(pattern)));
    }
    Ok(Box::new(Sparse::new(pattern)?))
}

/// The matrix with each row divided by its largest entry.
#[derive(Debug)]
struct Scaled<T> {
    pattern: Pattern,
    values: Vec<T>,
    /// Factor applied to each row.
    factors: Vec<f64>,
    right: Vec<T>,
}

impl<T: Scalar> Scaled<T> {
    fn new(pattern: Pattern) -> Self {
        let size = pattern.size;
        let values = vec![T::default(); pattern.entries()];
        Self { pattern, values, factors: vec![1.0; size], right: vec![T::default(); size] }
    }

    fn load(&mut self, values: &[T]) -> Result<(), Singular> {
        self.factors.fill(0.0);
        for column in 0..self.pattern.size {
            for entry in self.pattern.column(column) {
                if !values[entry].is_finite() {
                    return Err(Singular { column });
                }
                let largest = &mut self.factors[self.pattern.rows[entry]];
                *largest = largest.max(values[entry].size());
            }
        }
        for factor in &mut self.factors {
            *factor = if *factor > 0.0 { factor.recip() } else { 1.0 };
        }
        for ((scaled, value), row) in self.values.iter_mut().zip(values).zip(&self.pattern.rows) {
            *scaled = *value * self.factors[*row];
        }
        Ok(())
    }

    /// Solves, then corrects the solution with its own error while that is not
    /// small.
    fn refine(&mut self, right: &mut [T], mut solve: impl FnMut(&Self, &mut [T])) {
        for (value, factor) in right.iter_mut().zip(&self.factors) {
            *value = *value * *factor;
        }
        let wanted = right.to_vec();
        let mut error = std::mem::take(&mut self.right);
        solve(self, right);
        for _ in 0..4 {
            error.copy_from_slice(&wanted);
            for (column, value) in right.iter().enumerate() {
                for entry in self.pattern.column(column) {
                    error[self.pattern.rows[entry]] -= self.values[entry] * *value;
                }
            }
            let largest = right.iter().fold(0.0_f64, |m, x| m.max(x.size()));
            let small = |(e, b): (&T, &T)| e.size() <= ACCURATE * (largest + b.size());
            if error.iter().zip(&wanted).all(small) {
                break;
            }
            solve(self, &mut error);
            if !error.iter().all(|value| value.is_finite()) {
                break;
            }
            for (value, correction) in right.iter_mut().zip(&error) {
                *value += *correction;
            }
        }
        self.right = error;
    }
}

/// Gaussian elimination on the full matrix, for small systems.
#[derive(Debug)]
pub struct Dense<T = f64> {
    matrix: Scaled<T>,
    /// The factors, column by column.
    factors: Vec<T>,
    /// The row swapped with each position.
    swaps: Vec<usize>,
}

impl Dense {
    /// A solver for real matrices with a pattern.
    #[must_use]
    pub fn new(pattern: Pattern) -> Self {
        Self::with_pattern(pattern)
    }
}

impl<T: Scalar> Dense<T> {
    /// A solver for matrices with a pattern.
    #[must_use]
    pub fn with_pattern(pattern: Pattern) -> Self {
        let size = pattern.size;
        let factors = vec![T::default(); size * size];
        Self { matrix: Scaled::new(pattern), factors, swaps: vec![0; size] }
    }
}

impl<T: Scalar> LinearSolver<T> for Dense<T> {
    fn factor(&mut self, values: &[T]) -> Result<(), Singular> {
        self.matrix.load(values)?;
        let size = self.matrix.pattern.size;
        self.factors.fill(T::default());
        for column in 0..size {
            for entry in self.matrix.pattern.column(column) {
                self.factors[column * size + self.matrix.pattern.rows[entry]] +=
                    self.matrix.values[entry];
            }
        }
        for column in 0..size {
            let (done, rest) = self.factors.split_at_mut(column * size);
            let own = &mut rest[..size];
            for (position, swap) in self.swaps[..column].iter().enumerate() {
                own.swap(position, *swap);
            }
            for earlier in 0..column {
                let factor = own[earlier];
                if factor != T::default() {
                    let lower = &done[earlier * size + earlier + 1..(earlier + 1) * size];
                    for (value, l) in own[earlier + 1..].iter_mut().zip(lower) {
                        *value -= factor * *l;
                    }
                }
            }
            let pivot = (column..size)
                .max_by(|a, b| own[*a].size().total_cmp(&own[*b].size()))
                .unwrap_or(column);
            if own[pivot] == T::default() || !own[pivot].is_finite() {
                return Err(Singular { column });
            }
            self.swaps[column] = pivot;
            own.swap(column, pivot);
            let value = own[column];
            own[column + 1..].iter_mut().for_each(|below| *below /= value);
            // Earlier columns hold multipliers of the swapped rows.
            for earlier in 0..column {
                done[earlier * size..(earlier + 1) * size].swap(column, pivot);
            }
        }
        Ok(())
    }

    fn solve(&mut self, right: &mut [T]) {
        let (factors, swaps) = (&self.factors, &self.swaps);
        self.matrix.refine(right, |matrix, x| {
            let size = matrix.pattern.size;
            for (position, swap) in swaps.iter().enumerate() {
                x.swap(position, *swap);
            }
            for column in 0..size {
                let value = x[column];
                let lower = &factors[column * size + column + 1..(column + 1) * size];
                for (below, l) in x[column + 1..].iter_mut().zip(lower) {
                    *below -= value * *l;
                }
            }
            for column in (0..size).rev() {
                let upper = &factors[column * size..(column + 1) * size];
                x[column] /= upper[column];
                let value = x[column];
                for (above, u) in x[..column].iter_mut().zip(upper) {
                    *above -= value * *u;
                }
            }
        });
    }
}

/// The order in which columns are eliminated.
///
/// The matrix is block triangular in this order: a column has entries only in
/// its own block and in later ones.
#[derive(Debug)]
struct Order {
    columns: Vec<usize>,
    /// The row preferred as pivot at each position.
    rows: Vec<usize>,
    /// Start and end of the block at each position.
    blocks: Vec<(usize, usize)>,
    /// How many entries the factors have if this order promises the truth.
    fill: usize,
}

/// Which pivots an order counts on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pivots {
    /// The preferred ones.
    Preferred,
    /// Any. The factors then have at most as many entries as those of the
    /// product of the transposed matrix with the matrix.
    Any,
}

impl Order {
    fn new(pattern: &Pattern, pivots: Pivots) -> Result<Self, Singular> {
        let size = pattern.size;
        let mut rows = vec![Vec::new(); size];
        for column in 0..size {
            for entry in pattern.column(column) {
                rows[pattern.rows[entry]].push(column);
            }
        }
        let incidence = Incidence { rows, columns: size };
        let pairs = incidence.matching();
        if let Some(column) = pairs.columns.iter().position(Option::is_none) {
            return Err(Singular { column });
        }
        let mut order = Self { columns: Vec::new(), rows: Vec::new(), blocks: Vec::new(), fill: 0 };
        let mut local = vec![NONE; size];
        for block in incidence.blocks(&pairs) {
            let columns: Vec<usize> = block.iter().filter_map(|row| pairs.rows[*row]).collect();
            for (position, row) in block.iter().enumerate() {
                local[*row] = position;
            }
            let (start, end) = (order.columns.len(), order.columns.len() + block.len());
            let (positions, fill) = least_fill(pattern, &columns, &local, pivots);
            order.fill = order.fill.saturating_add(fill);
            for position in positions {
                order.columns.push(columns[position]);
                order.rows.push(block[position]);
                order.blocks.push((start, end));
            }
            for row in &block {
                local[*row] = NONE;
            }
        }
        Ok(order)
    }
}

/// Orders a block by approximate minimum degree. `local` gives the position in
/// the block of each of its rows. Also returns how many entries the factors
/// will have.
fn least_fill(
    pattern: &Pattern,
    columns: &[usize],
    local: &[usize],
    pivots: Pivots,
) -> (Vec<usize>, usize) {
    let size = columns.len();
    if size > 2 {
        let mut lists: Vec<Vec<usize>> = columns
            .iter()
            .map(|&column| {
                let own = pattern.column(column).map(|entry| local[pattern.rows[entry]]);
                own.filter(|row| *row != NONE).collect()
            })
            .collect();
        if pivots == Pivots::Any {
            lists = neighbours(&lists);
        }
        let (mut starts, mut rows) = (vec![0], Vec::new());
        for mut own in lists {
            own.sort_unstable();
            own.dedup();
            rows.extend(own);
            starts.push(rows.len());
        }
        if let Ok((order, _, info)) = amd::order(size, &starts, &rows, &amd::Control::default()) {
            return (order, 2 * info.lnz + size);
        }
    }
    ((0..size).collect(), size * size)
}

/// For each column all columns that share a row with it.
fn neighbours(columns: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut rows = vec![Vec::new(); columns.len()];
    for (column, own) in columns.iter().enumerate() {
        for row in own {
            rows[*row].push(column);
        }
    }
    let near = |own: &Vec<usize>| {
        let mut near: Vec<usize> = own.iter().flat_map(|row| &rows[*row]).copied().collect();
        near.sort_unstable();
        near.dedup();
        near
    };
    columns.iter().map(near).collect()
}

/// A triangular factor without its diagonal, by column.
#[derive(Debug, Default)]
struct Triangle<T> {
    starts: Vec<usize>,
    rows: Vec<usize>,
    values: Vec<T>,
}

impl<T: Scalar> Triangle<T> {
    fn clear(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        self.rows.clear();
        self.values.clear();
    }

    fn push(&mut self, row: usize, value: T) {
        self.rows.push(row);
        self.values.push(value);
    }

    fn column(&self, column: usize) -> std::ops::Range<usize> {
        self.starts[column]..self.starts[column + 1]
    }

    /// Subtracts a multiple of a column.
    fn subtract(&self, column: usize, factor: T, from: &mut [T]) {
        let range = self.column(column);
        for (row, value) in self.rows[range.clone()].iter().zip(&self.values[range]) {
            from[*row] -= *value * factor;
        }
    }
}

/// Sparse elimination for matrices such as those of electrical networks.
///
/// Combines block triangular form, minimum-degree ordering and left-looking
/// elimination after Gilbert and Peierls. Factoring again reuses the earlier
/// pivots while they stay large enough, which is much faster.
#[derive(Debug)]
pub struct Sparse<T = f64> {
    matrix: Scaled<T>,
    order: Order,
    /// Whether the order stays, whatever the factors become.
    settled: bool,
    /// Position of the pivot in each row, or `NONE` during elimination.
    place: Vec<usize>,
    lower: Triangle<T>,
    upper: Triangle<T>,
    pivots: Vec<T>,
    work: Vec<T>,
}

impl Sparse {
    /// A solver for real matrices with a pattern.
    ///
    /// # Errors
    ///
    /// Fails if every matrix with this pattern is singular.
    pub fn new(pattern: Pattern) -> Result<Self, Singular> {
        Self::with_pattern(pattern)
    }
}

impl<T: Scalar> Sparse<T> {
    /// A solver for matrices with a pattern.
    ///
    /// # Errors
    ///
    /// Fails if every matrix with this pattern is singular.
    pub fn with_pattern(pattern: Pattern) -> Result<Self, Singular> {
        let order = Order::new(&pattern, Pivots::Preferred)?;
        let size = pattern.size;
        Ok(Self {
            matrix: Scaled::new(pattern),
            order,
            settled: false,
            place: vec![NONE; size],
            lower: Triangle::default(),
            upper: Triangle::default(),
            pivots: Vec::new(),
            work: vec![T::default(); size],
        })
    }

    /// Number of entries in the factors.
    #[must_use]
    pub fn fill(&self) -> usize {
        self.lower.rows.len() + self.upper.rows.len() + self.pivots.len()
    }

    /// Eliminates with a search for pivots. Returns false if it gave up since
    /// the factors have more entries than `most`.
    fn eliminate(&mut self, most: usize) -> Result<bool, Singular> {
        let size = self.matrix.pattern.size;
        self.lower.clear();
        self.upper.clear();
        self.pivots.clear();
        self.place.fill(NONE);
        self.work.fill(T::default());
        let mut home = vec![0; size];
        for (row, block) in self.order.rows.iter().zip(&self.order.blocks) {
            home[*row] = block.0;
        }
        let mut search = Search { seen: vec![NONE; size], ..Search::default() };
        for position in 0..size {
            let column = self.order.columns[position];
            let (pattern, x) = (&self.matrix.pattern, &mut self.work);
            search.finished.clear();
            search.open.clear();
            for entry in pattern.column(column) {
                let row = pattern.rows[entry];
                if home[row] == self.order.blocks[position].0 {
                    x[row] += self.matrix.values[entry];
                    search.visit(position, row, &self.place, &self.lower);
                }
            }
            for &row in search.finished.iter().rev() {
                let value = std::mem::take(&mut x[row]);
                self.upper.push(self.place[row], value);
                self.lower.subtract(self.place[row], value, x);
            }
            self.upper.starts.push(self.upper.rows.len());

            let largest = search
                .open
                .iter()
                .copied()
                .max_by(|a, b| x[*a].size().total_cmp(&x[*b].size()).then(b.cmp(a)));
            let Some(mut row) =
                largest.filter(|row| x[*row] != T::default() && x[*row].is_finite())
            else {
                return Err(Singular { column });
            };
            let wanted = self.order.rows[position];
            if search.open.contains(&wanted) && x[wanted].size() >= PREFER * x[row].size() {
                row = wanted;
            }
            let pivot = x[row];
            self.place[row] = position;
            self.pivots.push(pivot);
            for &other in &search.open {
                let value = std::mem::take(&mut x[other]);
                if other != row {
                    self.lower.push(other, value / pivot);
                }
            }
            self.lower.starts.push(self.lower.rows.len());
            if self.fill() > most {
                return Ok(false);
            }
        }
        for row in &mut self.lower.rows {
            *row = self.place[*row];
        }
        Ok(true)
    }

    /// Eliminates, and settles for an order the first time. If the preferred
    /// pivots are so small that others have to be taken, the factors of a long
    /// chain can fill with the square of its length. Then the order for any
    /// pivots is taken if it surely needs fewer entries.
    fn settle(&mut self) -> Result<(), Singular> {
        let expected = CROWDED.saturating_mul(self.order.fill);
        let most = if self.settled { usize::MAX } else { expected };
        if self.eliminate(most)? {
            return Ok(());
        }
        self.settled = true;
        // Long rows make the other order useless and expensive to find.
        let mut lengths = vec![0_usize; self.matrix.pattern.size];
        self.matrix.pattern.rows.iter().for_each(|row| lengths[*row] += 1);
        let work = lengths.iter().fold(0_usize, |sum, own| sum.saturating_add(own * own));
        if work <= expected.saturating_mul(16)
            && let Ok(other) = Order::new(&self.matrix.pattern, Pivots::Any)
        {
            if self.eliminate(other.fill)? {
                return Ok(());
            }
            self.order = other;
        }
        self.eliminate(usize::MAX).map(|_| ())
    }

    /// Eliminates with the pivots found before. Returns false if they do not
    /// suit the new values.
    fn repeat(&mut self) -> bool {
        let pattern = &self.matrix.pattern;
        let x = &mut self.work;
        for position in 0..pattern.size {
            let end = self.order.blocks[position].1;
            for entry in pattern.column(self.order.columns[position]) {
                let place = self.place[pattern.rows[entry]];
                if place < end {
                    x[place] += self.matrix.values[entry];
                }
            }
            for entry in self.upper.column(position) {
                let earlier = self.upper.rows[entry];
                let value = std::mem::take(&mut x[earlier]);
                self.upper.values[entry] = value;
                self.lower.subtract(earlier, value, x);
            }
            let pivot = std::mem::take(&mut x[position]);
            self.pivots[position] = pivot;
            let mut largest = 0.0_f64;
            for entry in self.lower.column(position) {
                let value = std::mem::take(&mut x[self.lower.rows[entry]]);
                largest = largest.max(value.size());
                self.lower.values[entry] = value / pivot;
            }
            if !(pivot.is_finite() && pivot != T::default() && pivot.size() >= REUSE * largest) {
                x.fill(T::default());
                return false;
            }
        }
        true
    }
}

impl<T: Scalar> LinearSolver<T> for Sparse<T> {
    fn factor(&mut self, values: &[T]) -> Result<(), Singular> {
        self.matrix.load(values)?;
        if self.pivots.len() == self.matrix.pattern.size && self.repeat() {
            return Ok(());
        }
        let result = self.settle();
        if result.is_err() {
            self.pivots.clear();
        }
        result
    }

    fn solve(&mut self, right: &mut [T]) {
        let Self { matrix, order, place, lower, upper, pivots, work, .. } = self;
        matrix.refine(right, |matrix, right| {
            let (pattern, x) = (&matrix.pattern, &mut *work);
            for (row, value) in right.iter().enumerate() {
                x[place[row]] = *value;
            }
            let mut start = 0;
            while start < pattern.size {
                let end = order.blocks[start].1;
                for position in start..end {
                    lower.subtract(position, x[position], x);
                }
                for position in (start..end).rev() {
                    x[position] /= pivots[position];
                    upper.subtract(position, x[position], x);
                }
                for position in start..end {
                    let value = x[position];
                    for entry in pattern.column(order.columns[position]) {
                        let place = place[pattern.rows[entry]];
                        if place >= end {
                            x[place] -= matrix.values[entry] * value;
                        }
                    }
                }
                start = end;
            }
            for (column, value) in order.columns.iter().zip(x.iter_mut()) {
                right[*column] = std::mem::take(value);
            }
        });
    }
}

/// Finds the rows that a column reaches through earlier columns.
#[derive(Debug, Default)]
struct Search {
    /// The last position at which each row was seen.
    seen: Vec<usize>,
    /// Rows with a pivot; each comes after all rows that depend on it.
    finished: Vec<usize>,
    /// Rows without a pivot.
    open: Vec<usize>,
    path: Vec<(usize, usize)>,
}

impl Search {
    fn visit<T>(&mut self, position: usize, row: usize, place: &[usize], lower: &Triangle<T>) {
        if std::mem::replace(&mut self.seen[row], position) == position {
            return;
        }
        if place[row] == NONE {
            self.open.push(row);
            return;
        }
        self.path.push((row, lower.starts[place[row]]));
        while let Some((row, entry)) = self.path.last_mut() {
            if *entry == lower.starts[place[*row] + 1] {
                self.finished.push(*row);
                self.path.pop();
                continue;
            }
            let next = lower.rows[*entry];
            *entry += 1;
            if std::mem::replace(&mut self.seen[next], position) == position {
                continue;
            }
            if place[next] == NONE {
                self.open.push(next);
            } else {
                self.path.push((next, lower.starts[place[next]]));
            }
        }
    }
}
