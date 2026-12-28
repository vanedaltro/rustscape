//! Complex numbers and small matrices.

use std::ops::{Add, Index, IndexMut, Mul, Sub};

/// A complex number.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Complex {
    /// The real part.
    pub re: f64,
    /// The imaginary part.
    pub im: f64,
}

impl Complex {
    /// Zero.
    pub const ZERO: Self = Self::new(0.0, 0.0);

    /// A number from its parts.
    #[must_use]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// A number from its size and its angle in radians.
    #[must_use]
    pub fn polar(size: f64, angle: f64) -> Self {
        let (im, re) = libm::sincos(angle);
        Self::new(size * re, size * im)
    }

    /// The distance from zero.
    #[must_use]
    pub fn size(self) -> f64 {
        libm::hypot(self.re, self.im)
    }

    /// The angle in radians, from -pi to pi.
    #[must_use]
    pub fn angle(self) -> f64 {
        libm::atan2(self.im, self.re)
    }

    /// The same number with the other sign of the imaginary part.
    #[must_use]
    pub fn conjugate(self) -> Self {
        Self::new(self.re, -self.im)
    }

    /// The number times a real one.
    #[must_use]
    pub fn times(self, factor: f64) -> Self {
        Self::new(self.re * factor, self.im * factor)
    }

    /// The square of the distance from zero.
    pub(crate) fn square(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub(crate) fn inverse(self) -> Self {
        self.conjugate().times(1.0 / self.square())
    }
}

impl Add for Complex {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.re + other.re, self.im + other.im)
    }
}

impl Sub for Complex {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.re - other.re, self.im - other.im)
    }
}

impl Mul for Complex {
    type Output = Self;

    fn mul(self, other: Self) -> Self {
        Self::new(self.re * other.re - self.im * other.im, self.re * other.im + self.im * other.re)
    }
}

/// A matrix of real numbers, which `matrix[(row, column)]` gives.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Matrix {
    rows: usize,
    columns: usize,
    values: Vec<f64>,
}

impl Matrix {
    /// A matrix of zeros.
    #[must_use]
    pub fn zeros(rows: usize, columns: usize) -> Self {
        Self { rows, columns, values: vec![0.0; rows * columns] }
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

    /// The numbers, row by row.
    #[must_use]
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    pub(crate) fn values_mut(&mut self) -> &mut [f64] {
        &mut self.values
    }

    /// One row.
    #[must_use]
    pub fn row(&self, row: usize) -> &[f64] {
        &self.values[row * self.columns..(row + 1) * self.columns]
    }

    /// A part of the matrix.
    #[must_use]
    pub fn block(&self, row: usize, column: usize, rows: usize, columns: usize) -> Self {
        let mut own = Self::zeros(rows, columns);
        for i in 0..rows {
            for j in 0..columns {
                own[(i, j)] = self[(row + i, column + j)];
            }
        }
        own
    }

    pub(crate) fn transposed(&self) -> Self {
        let mut own = Self::zeros(self.columns, self.rows);
        for i in 0..self.rows {
            for j in 0..self.columns {
                own[(j, i)] = self[(i, j)];
            }
        }
        own
    }

    /// The mean of the matrix and its transposed one.
    pub(crate) fn symmetric(&self) -> Self {
        let mut own = self.scaled(0.5);
        own.add(&self.transposed(), 0.5);
        own
    }

    /// The rows and columns with some places.
    pub(crate) fn pick(&self, places: &[usize]) -> Self {
        let mut own = Self::zeros(places.len(), places.len());
        for (i, a) in places.iter().enumerate() {
            for (j, b) in places.iter().enumerate() {
                own[(i, j)] = self[(*a, *b)];
            }
        }
        own
    }

    pub(crate) fn scaled(&self, factor: f64) -> Self {
        let values = self.values.iter().map(|own| own * factor).collect();
        Self { values, ..*self }
    }

    /// Adds a matrix times a factor.
    pub(crate) fn add(&mut self, other: &Self, factor: f64) {
        for (own, other) in self.values.iter_mut().zip(&other.values) {
            *own += other * factor;
        }
    }

    /// The product with a matrix.
    pub(crate) fn product(&self, other: &Self) -> Self {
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

    /// The largest size of an element.
    pub(crate) fn largest(&self) -> f64 {
        self.values.iter().fold(0.0, |most: f64, own| most.max(own.abs()))
    }
}

impl Index<(usize, usize)> for Matrix {
    type Output = f64;

    fn index(&self, (row, column): (usize, usize)) -> &f64 {
        &self.values[row * self.columns + column]
    }
}

impl IndexMut<(usize, usize)> for Matrix {
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut f64 {
        &mut self.values[row * self.columns + column]
    }
}

/// A count as a number.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn real(count: usize) -> f64 {
    count as f64
}

/// Solves `(i*frequency - matrix)*X = right` and gives `X` row by row.
pub(crate) fn solve(matrix: &Matrix, right: &Matrix, frequency: f64) -> Vec<Complex> {
    let (count, width) = (matrix.rows, right.columns);
    let mut own: Vec<Complex> = matrix.values.iter().map(|own| Complex::new(-own, 0.0)).collect();
    for k in 0..count {
        own[k * count + k].im = frequency;
    }
    let mut found: Vec<Complex> = right.values.iter().map(|own| Complex::new(*own, 0.0)).collect();
    for k in 0..count {
        let size = |row: &usize| own[row * count + k].square();
        let best = (k..count).max_by(|a, b| size(a).total_cmp(&size(b))).unwrap_or(k);
        if best != k {
            for j in 0..count {
                own.swap(k * count + j, best * count + j);
            }
            for j in 0..width {
                found.swap(k * width + j, best * width + j);
            }
        }
        let pivot = own[k * count + k].inverse();
        for i in k + 1..count {
            let factor = own[i * count + k] * pivot;
            if factor == Complex::ZERO {
                continue;
            }
            for j in k + 1..count {
                own[i * count + j] = own[i * count + j] - factor * own[k * count + j];
            }
            for j in 0..width {
                found[i * width + j] = found[i * width + j] - factor * found[k * width + j];
            }
        }
    }
    for k in (0..count).rev() {
        let pivot = own[k * count + k].inverse();
        for j in 0..width {
            let mut value = found[k * width + j];
            for i in k + 1..count {
                value = value - own[k * count + i] * found[i * width + j];
            }
            found[k * width + j] = value * pivot;
        }
    }
    found
}

/// The eigenvalues of a symmetric matrix with their vectors, which are the
/// columns, by the rotations of Jacobi.
pub(crate) fn eigen(matrix: &Matrix) -> (Vec<f64>, Matrix) {
    let count = matrix.rows;
    let mut own = matrix.clone();
    let mut vectors = Matrix::zeros(count, count);
    for i in 0..count {
        vectors[(i, i)] = 1.0;
    }
    for _ in 0..60 {
        let mut rest = 0.0;
        for i in 0..count {
            for j in 0..i {
                rest += own[(i, j)] * own[(i, j)];
            }
        }
        let whole: f64 = own.values.iter().map(|own| own * own).sum();
        if rest <= 1e-32 * whole || !whole.is_finite() {
            break;
        }
        for i in 1..count {
            for j in 0..i {
                rotate(&mut own, &mut vectors, i, j);
            }
        }
    }
    ((0..count).map(|i| own[(i, i)]).collect(), vectors)
}

fn rotate(own: &mut Matrix, vectors: &mut Matrix, i: usize, j: usize) {
    if own[(i, j)] == 0.0 {
        return;
    }
    let half = (own[(j, j)] - own[(i, i)]) / (2.0 * own[(i, j)]);
    let tangent = half.signum() / (half.abs() + (1.0 + half * half).sqrt());
    let cosine = 1.0 / (1.0 + tangent * tangent).sqrt();
    let sine = tangent * cosine;
    let turn = |matrix: &mut Matrix, a: (usize, usize), b: (usize, usize)| {
        let (x, y) = (matrix[a], matrix[b]);
        matrix[a] = cosine * x - sine * y;
        matrix[b] = sine * x + cosine * y;
    };
    for k in 0..own.rows {
        turn(own, (k, i), (k, j));
    }
    for k in 0..own.rows {
        turn(own, (i, k), (j, k));
        turn(vectors, (k, i), (k, j));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eigenvalues_of_a_known_matrix() {
        let mut own = Matrix::zeros(3, 3);
        own.values.copy_from_slice(&[2.0, -1.0, 0.0, -1.0, 2.0, -1.0, 0.0, -1.0, 2.0]);
        let (mut values, vectors) = eigen(&own);
        for (k, value) in values.iter().enumerate() {
            let vector: Vec<f64> = (0..3).map(|i| vectors[(i, k)]).collect();
            let product =
                |row: usize| -> f64 { own.row(row).iter().zip(&vector).map(|(a, b)| a * b).sum() };
            for (row, b) in vector.iter().enumerate() {
                let a = product(row);
                assert!((a - value * b).abs() < 1e-14);
            }
        }
        values.sort_by(f64::total_cmp);
        let root = 2.0_f64.sqrt();
        for (a, b) in values.iter().zip([2.0 - root, 2.0, 2.0 + root]) {
            assert!((a - b).abs() < 1e-14);
        }
    }
}
