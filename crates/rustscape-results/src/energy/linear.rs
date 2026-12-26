//! Linear equations that may leave something open.

/// Pivots smaller than this, relative to the largest, count as zero.
const SINGULAR: f64 = 1e-10;

/// Linear equations, of which there may be too few or too many. Each row ends
/// with its right-hand side.
#[derive(Default)]
pub(super) struct Linear {
    /// Only the first `height` rows count. The others keep their memory.
    pub rows: Vec<Vec<f64>>,
    height: usize,
    pub width: usize,
    /// The column that each of the first rows determines.
    pub pivots: Vec<usize>,
    /// The largest coefficient of each row and its column.
    most: Vec<(f64, usize)>,
    filled: Vec<(usize, f64)>,
}

/// The largest coefficient of a row and its column; the last of equal ones.
fn largest(row: &[f64]) -> (f64, usize) {
    let sizes = row.iter().enumerate().map(|(column, x)| (x.abs(), column));
    sizes.fold((0.0, 0), |most, own| if own.0 >= most.0 { own } else { most })
}

impl Linear {
    /// Makes all coefficients zero.
    pub fn clear(&mut self, height: usize, width: usize) {
        (self.height, self.width) = (height, width);
        self.pivots.clear();
        if self.rows.len() < height {
            self.rows.resize_with(height, Vec::new);
        }
        for row in &mut self.rows[..height] {
            row.clear();
            row.resize(width + 1, 0.0);
        }
    }

    /// Removes each determined unknown from all rows but one, the one with the
    /// largest coefficient of all first.
    ///
    /// Most coefficients of a large component are zero. Rows and columns
    /// without the present unknown therefore cost nothing, and only rows that
    /// changed are searched for their largest coefficient again.
    pub fn eliminate(&mut self) {
        let Self { rows, height, width, pivots, most, filled } = self;
        let (rows, width) = (&mut rows[..*height], *width);
        most.clear();
        most.extend(rows.iter().map(|row| largest(&row[..width])));
        let mut greatest = 0.0_f64;
        for step in 0..rows.len().min(width) {
            let open = most.iter().enumerate().skip(step);
            let Some((row, &(size, column))) = open.max_by(|a, b| a.1.0.total_cmp(&b.1.0)) else {
                return;
            };
            greatest = greatest.max(size);
            if size <= SINGULAR * greatest {
                return;
            }
            rows.swap(step, row);
            most.swap(step, row);
            let pivot = rows[step][column];
            rows[step].iter_mut().for_each(|x| *x /= pivot);
            filled.clear();
            let own = rows[step].iter().copied().enumerate();
            filled.extend(own.filter(|(_, x)| *x != 0.0));
            for (other, row) in rows.iter_mut().enumerate() {
                let factor = row[column];
                if other != step && factor != 0.0 {
                    for (k, y) in &*filled {
                        row[*k] -= factor * y;
                    }
                    row[column] = 0.0;
                    if other > step {
                        most[other] = largest(&row[..width]);
                    }
                }
            }
            pivots.push(column);
        }
    }

    /// The solution in which everything left open is zero.
    pub fn solve(&self, solution: &mut Vec<f64>) {
        solution.clear();
        solution.resize(self.width, 0.0);
        for (row, column) in self.rows.iter().zip(&self.pivots) {
            solution[*column] = row[self.width];
        }
    }

    /// How the unknowns can move with one that is left open, without changing
    /// the equations.
    pub fn direction(&self, column: usize, direction: &mut Vec<f64>) {
        direction.clear();
        direction.resize(self.width, 0.0);
        direction[column] = 1.0;
        for (row, pivot) in self.rows.iter().zip(&self.pivots) {
            direction[*pivot] = -row[column];
        }
    }
}
