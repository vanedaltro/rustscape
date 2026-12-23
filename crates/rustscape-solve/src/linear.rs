//! Solving systems of linear equations.

use rustscape_compile::structure::Incidence;

const NONE: usize = usize::MAX;

/// A pivot on the preferred row is kept if it is at least this large relative
/// to the best one, because it preserves sparsity.
const PREFER: f64 = 1e-3;

/// Solutions with a larger error than this are corrected. The error is that of
/// an equation relative to its largest coefficient and the largest unknown.
const ACCURATE: f64 = 1e-12;

/// Old pivots are not reused once they are this small relative to their column.
const REUSE: f64 = 1e-6;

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
}

/// The matrix has no usable pivot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Singular {
    /// The column that depends on others.
    pub column: usize,
}

/// Solves systems whose matrices share one pattern.
pub trait LinearSolver: Send {
    /// Prepares to solve with the given entries, which are in the order of the
    /// pattern.
    ///
    /// # Errors
    ///
    /// Fails if the matrix is singular or an entry is not finite.
    fn factor(&mut self, values: &[f64]) -> Result<(), Singular>;

    /// Replaces a right-hand side by the solution. The matrix must have been
    /// factored successfully.
    fn solve(&mut self, right: &mut [f64]);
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
struct Scaled {
    pattern: Pattern,
    values: Vec<f64>,
    /// Factor applied to each row.
    factors: Vec<f64>,
    right: Vec<f64>,
}

impl Scaled {
    fn new(pattern: Pattern) -> Self {
        let size = pattern.size;
        let values = vec![0.0; pattern.entries()];
        Self { pattern, values, factors: vec![1.0; size], right: vec![0.0; size] }
    }

    fn load(&mut self, values: &[f64]) -> Result<(), Singular> {
        self.factors.fill(0.0);
        for column in 0..self.pattern.size {
            for entry in self.pattern.column(column) {
                if !values[entry].is_finite() {
                    return Err(Singular { column });
                }
                let largest = &mut self.factors[self.pattern.rows[entry]];
                *largest = largest.max(values[entry].abs());
            }
        }
        for factor in &mut self.factors {
            *factor = if *factor > 0.0 { factor.recip() } else { 1.0 };
        }
        for ((scaled, value), row) in self.values.iter_mut().zip(values).zip(&self.pattern.rows) {
            *scaled = value * self.factors[*row];
        }
        Ok(())
    }

    /// Solves, then corrects the solution with its own error while that is not
    /// small.
    fn refine(&mut self, right: &mut [f64], mut solve: impl FnMut(&Self, &mut [f64])) {
        for (value, factor) in right.iter_mut().zip(&self.factors) {
            *value *= factor;
        }
        let wanted = right.to_vec();
        let mut error = std::mem::take(&mut self.right);
        solve(self, right);
        for _ in 0..4 {
            error.copy_from_slice(&wanted);
            for (column, value) in right.iter().enumerate() {
                for entry in self.pattern.column(column) {
                    error[self.pattern.rows[entry]] -= self.values[entry] * value;
                }
            }
            let largest = right.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
            let small = |(e, b): (&f64, &f64)| e.abs() <= ACCURATE * (largest + b.abs());
            if error.iter().zip(&wanted).all(small) {
                break;
            }
            solve(self, &mut error);
            if !error.iter().all(|value| value.is_finite()) {
                break;
            }
            for (value, correction) in right.iter_mut().zip(&error) {
                *value += correction;
            }
        }
        self.right = error;
    }
}

/// Gaussian elimination on the full matrix, for small systems.
#[derive(Debug)]
pub struct Dense {
    matrix: Scaled,
    /// The factors, column by column.
    factors: Vec<f64>,
    /// The row swapped with each position.
    swaps: Vec<usize>,
}

impl Dense {
    /// A solver for matrices with a pattern.
    #[must_use]
    pub fn new(pattern: Pattern) -> Self {
        let size = pattern.size;
        Self { matrix: Scaled::new(pattern), factors: vec![0.0; size * size], swaps: vec![0; size] }
    }
}

impl LinearSolver for Dense {
    fn factor(&mut self, values: &[f64]) -> Result<(), Singular> {
        self.matrix.load(values)?;
        let size = self.matrix.pattern.size;
        self.factors.fill(0.0);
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
                if factor != 0.0 {
                    let lower = &done[earlier * size + earlier + 1..(earlier + 1) * size];
                    for (value, l) in own[earlier + 1..].iter_mut().zip(lower) {
                        *value -= factor * l;
                    }
                }
            }
            let pivot = (column..size)
                .max_by(|a, b| own[*a].abs().total_cmp(&own[*b].abs()))
                .unwrap_or(column);
            if own[pivot] == 0.0 || !own[pivot].is_finite() {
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

    fn solve(&mut self, right: &mut [f64]) {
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
                    *below -= value * l;
                }
            }
            for column in (0..size).rev() {
                let upper = &factors[column * size..(column + 1) * size];
                x[column] /= upper[column];
                let value = x[column];
                for (above, u) in x[..column].iter_mut().zip(upper) {
                    *above -= value * u;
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
}

impl Order {
    fn new(pattern: &Pattern) -> Result<Self, Singular> {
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
        let mut order = Self { columns: Vec::new(), rows: Vec::new(), blocks: Vec::new() };
        let mut local = vec![NONE; size];
        for block in incidence.blocks(&pairs) {
            let columns: Vec<usize> = block.iter().filter_map(|row| pairs.rows[*row]).collect();
            for (position, row) in block.iter().enumerate() {
                local[*row] = position;
            }
            let (start, end) = (order.columns.len(), order.columns.len() + block.len());
            for position in least_fill(pattern, &columns, &local) {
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
/// the block of each of its rows.
fn least_fill(pattern: &Pattern, columns: &[usize], local: &[usize]) -> Vec<usize> {
    let size = columns.len();
    if size > 2 {
        let (mut starts, mut rows) = (vec![0], Vec::new());
        for &column in columns {
            let own = pattern.column(column).map(|entry| local[pattern.rows[entry]]);
            let mut own: Vec<usize> = own.filter(|row| *row != NONE).collect();
            own.sort_unstable();
            own.dedup();
            rows.extend(own);
            starts.push(rows.len());
        }
        if let Ok((order, ..)) = amd::order(size, &starts, &rows, &amd::Control::default()) {
            return order;
        }
    }
    (0..size).collect()
}

/// A triangular factor without its diagonal, by column.
#[derive(Debug, Default)]
struct Triangle {
    starts: Vec<usize>,
    rows: Vec<usize>,
    values: Vec<f64>,
}

impl Triangle {
    fn clear(&mut self) {
        self.starts.clear();
        self.starts.push(0);
        self.rows.clear();
        self.values.clear();
    }

    fn push(&mut self, row: usize, value: f64) {
        self.rows.push(row);
        self.values.push(value);
    }

    fn column(&self, column: usize) -> std::ops::Range<usize> {
        self.starts[column]..self.starts[column + 1]
    }

    /// Subtracts a multiple of a column.
    fn subtract(&self, column: usize, factor: f64, from: &mut [f64]) {
        let range = self.column(column);
        for (row, value) in self.rows[range.clone()].iter().zip(&self.values[range]) {
            from[*row] -= value * factor;
        }
    }
}

/// Sparse elimination for matrices such as those of electrical networks.
///
/// Combines block triangular form, minimum-degree ordering and left-looking
/// elimination after Gilbert and Peierls. Factoring again reuses the earlier
/// pivots while they stay large enough, which is much faster.
#[derive(Debug)]
pub struct Sparse {
    matrix: Scaled,
    order: Order,
    /// Position of the pivot in each row, or `NONE` during elimination.
    place: Vec<usize>,
    lower: Triangle,
    upper: Triangle,
    pivots: Vec<f64>,
    work: Vec<f64>,
}

impl Sparse {
    /// A solver for matrices with a pattern.
    ///
    /// # Errors
    ///
    /// Fails if every matrix with this pattern is singular.
    pub fn new(pattern: Pattern) -> Result<Self, Singular> {
        let order = Order::new(&pattern)?;
        let size = pattern.size;
        Ok(Self {
            matrix: Scaled::new(pattern),
            order,
            place: vec![NONE; size],
            lower: Triangle::default(),
            upper: Triangle::default(),
            pivots: Vec::new(),
            work: vec![0.0; size],
        })
    }

    /// Number of entries in the factors.
    #[must_use]
    pub fn fill(&self) -> usize {
        self.lower.rows.len() + self.upper.rows.len() + self.pivots.len()
    }

    /// Eliminates with a search for pivots.
    fn eliminate(&mut self) -> Result<(), Singular> {
        let size = self.matrix.pattern.size;
        self.lower.clear();
        self.upper.clear();
        self.pivots.clear();
        self.place.fill(NONE);
        self.work.fill(0.0);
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
                .max_by(|a, b| x[*a].abs().total_cmp(&x[*b].abs()).then(b.cmp(a)));
            let Some(mut row) = largest.filter(|row| x[*row] != 0.0 && x[*row].is_finite()) else {
                return Err(Singular { column });
            };
            let wanted = self.order.rows[position];
            if search.open.contains(&wanted) && x[wanted].abs() >= PREFER * x[row].abs() {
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
        }
        for row in &mut self.lower.rows {
            *row = self.place[*row];
        }
        Ok(())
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
                largest = largest.max(value.abs());
                self.lower.values[entry] = value / pivot;
            }
            if !(pivot.is_finite() && pivot != 0.0 && pivot.abs() >= REUSE * largest) {
                x.fill(0.0);
                return false;
            }
        }
        true
    }
}

impl LinearSolver for Sparse {
    fn factor(&mut self, values: &[f64]) -> Result<(), Singular> {
        self.matrix.load(values)?;
        if self.pivots.len() == self.matrix.pattern.size && self.repeat() {
            return Ok(());
        }
        let result = self.eliminate();
        if result.is_err() {
            self.pivots.clear();
        }
        result
    }

    fn solve(&mut self, right: &mut [f64]) {
        let Self { matrix, order, place, lower, upper, pivots, work } = self;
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
                    for entry in pattern.column(order.columns[position]) {
                        let place = place[pattern.rows[entry]];
                        if place >= end {
                            x[place] -= matrix.values[entry] * x[position];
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
    fn visit(&mut self, position: usize, row: usize, place: &[usize], lower: &Triangle) {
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
