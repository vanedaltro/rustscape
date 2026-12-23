//! Linear algebra on small dense matrices.
//!
//! The methods are the textbook ones, see Golub and Van Loan, *Matrix
//! Computations*: elimination with partial pivoting, Householder reflections
//! with column pivoting, and one-sided Jacobi rotations.

use super::array::Array;
use super::number::{from_size, magnitude};

type Matrix = Array<f64>;

fn column(matrix: &Matrix, index: usize) -> &[f64] {
    let rows = matrix.size(0);
    &matrix.items()[index * rows..(index + 1) * rows]
}

pub(crate) fn identity(rows: usize, columns: usize) -> Matrix {
    let ones = (0..columns).flat_map(|c| (0..rows).map(move |r| f64::from(u8::from(r == c))));
    Array::build(vec![rows, columns], ones.collect())
}

pub(crate) fn transpose(matrix: &Matrix) -> Matrix {
    let (rows, columns) = (matrix.size(0), matrix.size(1));
    let items = (0..rows).flat_map(|r| (0..columns).map(move |c| matrix.items()[r + c * rows]));
    Array::build(vec![columns, rows], items.collect())
}

pub(crate) fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    let (rows, columns) = (a.size(0), b.size(1));
    let mut items = vec![0.0; rows * columns];
    if rows > 0 {
        for (c, result) in items.chunks_exact_mut(rows).enumerate() {
            for (k, factor) in column(b, c).iter().enumerate() {
                for (sum, value) in result.iter_mut().zip(column(a, k)) {
                    *sum += value * factor;
                }
            }
        }
    }
    Array::build(vec![rows, columns], items)
}

/// Lower and upper triangular factors of a square matrix.
pub(crate) struct Factors {
    size: usize,
    /// Both factors in one matrix, column by column.
    items: Vec<f64>,
    /// The original row at each position.
    rows: Vec<usize>,
    /// Whether the number of row exchanges is odd.
    odd: bool,
}

impl Factors {
    pub(crate) fn new(matrix: &Matrix) -> Self {
        let size = matrix.size(0);
        let mut items = matrix.items().to_vec();
        let mut rows: Vec<usize> = (0..size).collect();
        let mut odd = false;
        for k in 0..size {
            let mut pivot = k;
            for row in k + 1..size {
                if items[row + k * size].abs() > items[pivot + k * size].abs() {
                    pivot = row;
                }
            }
            if pivot != k {
                rows.swap(pivot, k);
                odd = !odd;
                for c in 0..size {
                    items.swap(pivot + c * size, k + c * size);
                }
            }
            let diagonal = items[k + k * size];
            if diagonal == 0.0 {
                continue;
            }
            for row in k + 1..size {
                items[row + k * size] /= diagonal;
            }
            for c in k + 1..size {
                let factor = items[k + c * size];
                if factor != 0.0 {
                    for row in k + 1..size {
                        items[row + c * size] -= items[row + k * size] * factor;
                    }
                }
            }
        }
        Self { size, items, rows, odd }
    }

    pub(crate) fn determinant(&self) -> f64 {
        let sign = if self.odd { -1.0 } else { 1.0 };
        (0..self.size).fold(sign, |product, k| product * self.items[k + k * self.size])
    }

    /// Solves for each column of the right side; `None` if singular.
    pub(crate) fn solve(&self, right: &Matrix) -> Option<Matrix> {
        let size = self.size;
        if (0..size).any(|k| self.items[k + k * size] == 0.0) {
            return None;
        }
        let mut items = Vec::with_capacity(right.len());
        for c in 0..right.size(1) {
            let source = column(right, c);
            let mut x: Vec<f64> = self.rows.iter().map(|row| source[*row]).collect();
            for k in 0..size {
                let value = x[k];
                for (row, x) in x.iter_mut().enumerate().skip(k + 1) {
                    *x -= self.items[row + k * size] * value;
                }
            }
            for k in (0..size).rev() {
                x[k] /= self.items[k + k * size];
                let value = x[k];
                for (row, x) in x.iter_mut().enumerate().take(k) {
                    *x -= self.items[row + k * size] * value;
                }
            }
            items.extend(x);
        }
        Some(Array::build(vec![size, right.size(1)], items))
    }

    /// The inverse of the condition number in the 1-norm; `None` if singular.
    pub(crate) fn reciprocal_condition(&self, matrix: &Matrix) -> Option<f64> {
        let inverse = self.solve(&identity(self.size, self.size))?;
        let norm = |matrix: &Matrix| {
            (0..self.size)
                .map(|c| column(matrix, c).iter().map(|value| value.abs()).sum::<f64>())
                .fold(0.0, f64::max)
        };
        if self.size == 0 {
            return Some(1.0);
        }
        Some(1.0 / (norm(matrix) * norm(&inverse)))
    }
}

/// Minimises the residual of `a * x = b` for a matrix that is not square.
///
/// If columns depend on each other, the solution has a zero for each column
/// that is not needed. Also returns the number of columns that are.
pub(crate) fn least_squares(a: &Matrix, b: &Matrix) -> (Matrix, usize) {
    let unit = magnitude(a.items());
    let (rows, columns, sides) = (a.size(0), a.size(1), b.size(1));
    let mut a: Vec<Vec<f64>> =
        (0..columns).map(|c| column(a, c).iter().map(|v| v / unit).collect()).collect();
    let mut b: Vec<Vec<f64>> = (0..sides).map(|c| column(b, c).to_vec()).collect();
    let mut order: Vec<usize> = (0..columns).collect();
    let mut rank = 0;
    let mut tolerance = 0.0;
    for k in 0..rows.min(columns) {
        let length = |column: &[f64]| column[k..].iter().map(|v| v * v).sum::<f64>().sqrt();
        let mut longest = k;
        for c in k + 1..columns {
            if length(&a[c]) > length(&a[longest]) {
                longest = c;
            }
        }
        a.swap(k, longest);
        order.swap(k, longest);
        let norm = length(&a[k]);
        if k == 0 {
            tolerance = norm * f64::EPSILON * from_size(rows.max(columns));
        }
        if norm <= tolerance {
            break;
        }
        rank = k + 1;
        // The reflection that turns this column into a multiple of an axis.
        let diagonal = if a[k][k] > 0.0 { -norm } else { norm };
        let mut mirror = a[k][k..].to_vec();
        mirror[0] -= diagonal;
        let scale: f64 = mirror.iter().map(|v| v * v).sum();
        for target in a[k + 1..].iter_mut().chain(b.iter_mut()) {
            let along: f64 = mirror.iter().zip(&target[k..]).map(|(m, t)| m * t).sum();
            for (value, m) in target[k..].iter_mut().zip(&mirror) {
                *value -= 2.0 * along / scale * m;
            }
        }
        a[k][k] = diagonal;
    }
    let mut items = vec![0.0; columns * sides];
    for (side, right) in b.iter_mut().enumerate() {
        for k in (0..rank).rev() {
            let value = right[k] / a[k][k];
            items[order[k] + side * columns] = value / unit;
            for row in 0..k {
                right[row] -= a[k][row] * value;
            }
        }
    }
    (Array::build(vec![columns, sides], items), rank)
}

/// Rounds of rotations after which the columns are orthogonal in practice.
const SWEEPS: usize = 40;

/// The largest factor by which a matrix stretches a vector.
pub(crate) fn largest_singular_value(matrix: &Matrix) -> f64 {
    let matrix = if matrix.size(0) < matrix.size(1) { transpose(matrix) } else { matrix.clone() };
    let largest = matrix.items().iter().fold(0.0_f64, |largest, v| largest.max(v.abs()));
    if matrix.items().iter().any(|value| value.is_nan()) {
        return f64::NAN;
    }
    if largest == 0.0 || largest.is_infinite() {
        return largest;
    }
    let mut columns: Vec<Vec<f64>> = (0..matrix.size(1))
        .map(|c| column(&matrix, c).iter().map(|value| value / largest).collect())
        .collect();
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    for _ in 0..SWEEPS {
        let mut rotated = false;
        for p in 0..columns.len() {
            for q in p + 1..columns.len() {
                let (pp, qq) = (dot(&columns[p], &columns[p]), dot(&columns[q], &columns[q]));
                let pq = dot(&columns[p], &columns[q]);
                if pq.abs() <= f64::EPSILON * (pp * qq).sqrt() {
                    continue;
                }
                rotated = true;
                let ratio = (qq - pp) / (2.0 * pq);
                let tangent = ratio.signum() / (ratio.abs() + ratio.hypot(1.0));
                let cosine = 1.0 / tangent.hypot(1.0);
                let sine = cosine * tangent;
                let (left, right) = columns.split_at_mut(q);
                for (a, b) in left[p].iter_mut().zip(&mut right[0]) {
                    (*a, *b) = (cosine * *a - sine * *b, sine * *a + cosine * *b);
                }
            }
        }
        if !rotated {
            break;
        }
    }
    columns.iter().map(|c| dot(c, c).sqrt()).fold(0.0, f64::max) * largest
}
