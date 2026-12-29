//! Small matrices of complex numbers.

use std::ops::{Index, IndexMut};

use rustscape_solve::Complex;

/// The size of a number, with the same bits on every computer.
pub(crate) fn size(value: Complex) -> f64 {
    libm::hypot(value.re, value.im)
}

/// The square of the size.
pub(crate) fn power(value: Complex) -> f64 {
    value.re * value.re + value.im * value.im
}

/// A small count as a number.
pub(crate) fn number(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::INFINITY, f64::from)
}

pub(crate) const ZERO: Complex = Complex::new(0.0, 0.0);
pub(crate) const ONE: Complex = Complex::new(1.0, 0.0);

/// A matrix of complex numbers, stored row by row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Matrix {
    rows: usize,
    columns: usize,
    values: Vec<Complex>,
}

/// How a matrix amplifies most.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Gain {
    /// The largest singular value.
    pub size: f64,
    /// The input that it amplifies most, of size one.
    pub input: Vec<Complex>,
    /// What comes out for it, of size one.
    pub output: Vec<Complex>,
}

impl Matrix {
    /// A matrix of zeros.
    #[must_use]
    pub fn zeros(rows: usize, columns: usize) -> Self {
        Self { rows, columns, values: vec![ZERO; rows * columns] }
    }

    /// A square matrix with these numbers on its diagonal.
    #[must_use]
    pub fn diagonal(values: &[Complex]) -> Self {
        let mut own = Self::zeros(values.len(), values.len());
        for (k, value) in values.iter().enumerate() {
            own[(k, k)] = *value;
        }
        own
    }

    /// A matrix from its numbers, row by row, or nothing if their count does not
    /// fit.
    #[must_use]
    pub fn from_rows(rows: usize, columns: usize, values: Vec<Complex>) -> Option<Self> {
        (rows.checked_mul(columns) == Some(values.len())).then_some(Self { rows, columns, values })
    }

    /// The number of rows.
    #[must_use]
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// The number of columns.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// All numbers, row by row.
    #[must_use]
    pub fn values(&self) -> &[Complex] {
        &self.values
    }

    /// The number in a row and a column, counted from zero, if they exist.
    #[must_use]
    pub fn get(&self, row: usize, column: usize) -> Option<Complex> {
        (row < self.rows && column < self.columns).then(|| self[(row, column)])
    }

    /// Whether every number is finite.
    #[must_use]
    pub fn is_finite(&self) -> bool {
        self.values.iter().all(|own| own.is_finite())
    }

    /// Rows and columns exchanged.
    #[must_use]
    pub fn transpose(&self) -> Self {
        let mut own = Self::zeros(self.columns, self.rows);
        for i in 0..self.rows {
            for j in 0..self.columns {
                own[(j, i)] = self[(i, j)];
            }
        }
        own
    }

    /// Rows and columns exchanged, with the opposite imaginary parts.
    #[must_use]
    pub fn adjoint(&self) -> Self {
        let mut own = self.transpose();
        own.values.iter_mut().for_each(|value| *value = value.conj());
        own
    }

    /// The sum of two matrices of one size.
    ///
    /// # Panics
    ///
    /// Panics if the sizes differ.
    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        self.with(other, |a, b| a + b)
    }

    /// The difference of two matrices of one size.
    ///
    /// # Panics
    ///
    /// Panics if the sizes differ.
    #[must_use]
    pub fn minus(&self, other: &Self) -> Self {
        self.with(other, |a, b| a - b)
    }

    fn with(&self, other: &Self, join: impl Fn(Complex, Complex) -> Complex) -> Self {
        assert_eq!((self.rows, self.columns), (other.rows, other.columns), "sizes differ");
        let values = self.values.iter().zip(&other.values).map(|(a, b)| join(*a, *b)).collect();
        Self { values, ..*self }
    }

    /// The product of two matrices.
    ///
    /// # Panics
    ///
    /// Panics if the columns of the first are not as many as the rows of the
    /// second.
    #[must_use]
    pub fn times(&self, other: &Self) -> Self {
        assert_eq!(self.columns, other.rows, "sizes do not fit");
        let mut own = Self::zeros(self.rows, other.columns);
        for i in 0..self.rows {
            for k in 0..self.columns {
                let factor = self[(i, k)];
                for j in 0..other.columns {
                    own[(i, j)] += factor * other[(k, j)];
                }
            }
        }
        own
    }

    /// Each row multiplied by a number of its own.
    pub(crate) fn scaled_rows(mut self, factors: &[Complex]) -> Self {
        for (row, factor) in factors.iter().enumerate() {
            for column in 0..self.columns {
                self[(row, column)] = self[(row, column)] * *factor;
            }
        }
        self
    }

    /// Every number multiplied by one.
    #[must_use]
    pub fn scaled(mut self, factor: f64) -> Self {
        self.values.iter_mut().for_each(|value| *value = *value * factor);
        self
    }

    /// The mean of a square matrix and its transpose.
    pub(crate) fn symmetric(&self) -> Self {
        self.plus(&self.transpose()).scaled(0.5)
    }

    /// The matrix `X` with `self X = right`, or nothing if there is none or it
    /// has no correct digits.
    #[must_use]
    pub fn solve(&self, right: &Self) -> Option<Self> {
        self.solve_above(right, 0.0)
    }

    /// Like [`solve`](Self::solve), for a matrix whose numbers have errors up to
    /// `lost`, so that anything smaller could as well be zero.
    fn solve_above(&self, right: &Self, lost: f64) -> Option<Self> {
        if self.rows != self.columns || self.rows != right.rows || !self.is_finite() {
            return None;
        }
        let count = self.rows;
        let (mut left, mut own) = (self.clone(), right.clone());
        let sizes: Vec<f64> =
            (0..count).map(|k| (0..count).fold(0.0, |a, i| size(self[(i, k)]).max(a))).collect();
        for k in 0..count {
            let best = (k..count).max_by(|a, b| {
                size(left[(*a, k)]).total_cmp(&size(left[(*b, k)])).then(b.cmp(a))
            })?;
            if size(left[(best, k)]) <= (1e-14 * sizes[k]).max(lost) {
                return None;
            }
            left.swap(k, best);
            own.swap(k, best);
            for i in k + 1..count {
                let factor = left[(i, k)] / left[(k, k)];
                for j in k..count {
                    let part = factor * left[(k, j)];
                    left[(i, j)] -= part;
                }
                for j in 0..own.columns {
                    let part = factor * own[(k, j)];
                    own[(i, j)] -= part;
                }
            }
        }
        for j in 0..own.columns {
            for i in (0..count).rev() {
                let mut rest = own[(i, j)];
                for k in i + 1..count {
                    rest -= left[(i, k)] * own[(k, j)];
                }
                own[(i, j)] = rest / left[(i, i)];
            }
        }
        own.is_finite().then_some(own)
    }

    /// The matrix `X` with `X self = left`, under the conditions of
    /// [`solve`](Self::solve).
    pub(crate) fn divide(&self, left: &Self) -> Option<Self> {
        self.divide_above(left, 0.0)
    }

    /// Like [`divide`](Self::divide), for a matrix whose numbers have errors up to
    /// `lost`.
    pub(crate) fn divide_above(&self, left: &Self, lost: f64) -> Option<Self> {
        Some(self.transpose().solve_above(&left.transpose(), lost)?.transpose())
    }

    fn swap(&mut self, a: usize, b: usize) {
        if a != b {
            for j in 0..self.columns {
                self.values.swap(a * self.columns + j, b * self.columns + j);
            }
        }
    }

    /// The largest factor by which the matrix makes a vector longer. For
    /// S-parameters, its square is the largest part of the power that comes back.
    #[must_use]
    pub fn largest_gain(&self) -> f64 {
        self.gain().size
    }

    /// Turns pairs of columns until all are at right angles, which is the method
    /// of Jacobi from one side.
    pub(crate) fn gain(&self) -> Gain {
        let count = self.columns;
        let column = |own: &Self, k: usize| (0..own.rows).map(|i| own[(i, k)]).collect::<Vec<_>>();
        let unit = Self::diagonal(&vec![ONE; count]);
        let mut own: Vec<Vec<Complex>> = (0..count).map(|k| column(self, k)).collect();
        let mut turned: Vec<Vec<Complex>> = (0..count).map(|k| column(&unit, k)).collect();
        for _ in 0..60 {
            let mut settled = true;
            for a in 0..count {
                for b in a + 1..count {
                    let (aa, bb) = (norm(&own[a]), norm(&own[b]));
                    let ab = inner(&own[a], &own[b]);
                    let both = size(ab);
                    if both <= 1e-15 * (aa * bb).sqrt() {
                        continue;
                    }
                    settled = false;
                    let phase = ab.conj() * (1.0 / both);
                    let ratio = (bb - aa) / (2.0 * both);
                    let tangent = ratio.signum() / (ratio.abs() + libm::hypot(ratio, 1.0));
                    let cosine = 1.0 / libm::hypot(tangent, 1.0);
                    let sine = cosine * tangent;
                    for list in [&mut own, &mut turned] {
                        for i in 0..list[a].len() {
                            let (x, y) = (list[a][i], list[b][i] * phase);
                            list[a][i] = x * cosine - y * sine;
                            list[b][i] = x * sine + y * cosine;
                        }
                    }
                }
            }
            if settled {
                break;
            }
        }
        let best = (0..count).max_by(|a, b| norm(&own[*a]).total_cmp(&norm(&own[*b])));
        let Some(best) = best else {
            return Gain { size: 0.0, input: Vec::new(), output: Vec::new() };
        };
        let length = norm(&own[best]).sqrt();
        let part = if length > 0.0 { 1.0 / length } else { 0.0 };
        Gain {
            size: length,
            input: turned.swap_remove(best),
            output: own[best].iter().map(|value| *value * part).collect(),
        }
    }
}

fn norm(own: &[Complex]) -> f64 {
    own.iter().map(|value| power(*value)).sum()
}

/// The product of two vectors, the first with opposite imaginary parts.
fn inner(a: &[Complex], b: &[Complex]) -> Complex {
    a.iter().zip(b).fold(ZERO, |sum, (a, b)| sum + a.conj() * *b)
}

impl Index<(usize, usize)> for Matrix {
    type Output = Complex;

    fn index(&self, (row, column): (usize, usize)) -> &Complex {
        assert!(column < self.columns, "column {column} of {}", self.columns);
        &self.values[row * self.columns + column]
    }
}

impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut Complex {
        assert!(column < self.columns, "column {column} of {}", self.columns);
        &mut self.values[row * self.columns + column]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Matrix {
        let list = [(1.0, 2.0), (0.5, -1.0), (0.0, 3.0), (-2.0, 0.25), (1.5, 0.0), (0.1, 0.2)];
        let more = [(0.7, -0.7), (2.0, 2.0), (-1.0, 0.0)];
        let all = list.iter().chain(&more).map(|(re, im)| Complex::new(*re, *im)).collect();
        Matrix::from_rows(3, 3, all).unwrap()
    }

    #[test]
    fn a_solution_solves() {
        let (own, right) = (sample(), sample().adjoint());
        let left = own.times(&own.solve(&right).unwrap()).minus(&right);
        assert!(left.largest_gain() < 1e-14, "{left:?}");
        let left = own.divide(&right).unwrap().times(&own).minus(&right);
        assert!(left.largest_gain() < 1e-14, "{left:?}");
        assert_eq!(Matrix::zeros(2, 2).solve(&Matrix::zeros(2, 1)), None);
    }

    #[test]
    fn the_largest_gain_comes_with_its_directions() {
        let own = sample();
        let gain = own.gain();
        let input = Matrix::from_rows(3, 1, gain.input.clone()).unwrap();
        let output = Matrix::from_rows(3, 1, gain.output.clone()).unwrap();
        assert!((norm(&gain.input) - 1.0).abs() < 1e-14);
        assert!((norm(&gain.output) - 1.0).abs() < 1e-14);
        let left = own.times(&input).minus(&output.scaled(gain.size));
        assert!(norm(left.values()).sqrt() < 1e-14, "{left:?}");
        // The square is the largest eigenvalue of the product with the adjoint.
        let back = own.adjoint().times(&own).times(&input).minus(&input.scaled(gain.size.powi(2)));
        assert!(norm(back.values()).sqrt() < 1e-13, "{back:?}");
        assert_eq!(Matrix::zeros(2, 2).largest_gain(), 0.0);
    }
}
