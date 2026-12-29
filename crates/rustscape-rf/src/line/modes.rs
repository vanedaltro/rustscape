//! Small symmetric matrices of real numbers, and the modes of a line.

use rustscape_solve::Complex;

use crate::matrix::{Matrix, size};

/// A square matrix of real numbers, stored row by row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Real {
    count: usize,
    values: Vec<f64>,
}

impl Real {
    pub fn zeros(count: usize) -> Self {
        Self { count, values: vec![0.0; count * count] }
    }

    pub fn from_rows(count: usize, values: &[f64]) -> Self {
        Self { count, values: values.to_vec() }
    }

    fn made(count: usize, value: impl Fn(usize, usize) -> f64) -> Self {
        let values = (0..count * count).map(|k| value(k / count, k % count)).collect();
        Self { count, values }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn values(&self) -> &[f64] {
        &self.values
    }

    pub fn at(&self, row: usize, column: usize) -> f64 {
        self.values[row * self.count + column]
    }

    pub fn is_zero(&self) -> bool {
        self.values.iter().all(|own| *own == 0.0)
    }

    fn largest(&self) -> f64 {
        self.values.iter().fold(0.0, |most, own| own.abs().max(most))
    }

    pub fn is_symmetric(&self) -> bool {
        let most = 1e-12 * self.largest();
        (0..self.count).all(|i| (0..i).all(|j| (self.at(i, j) - self.at(j, i)).abs() <= most))
    }

    /// Whether no direction has a negative value but for rounding.
    pub fn is_passive(&self) -> bool {
        let least = -1e-12 * self.largest();
        self.eigen().0.iter().all(|own| *own >= least)
    }

    /// The sum with a multiple of another matrix.
    pub fn plus(&self, other: &Self, factor: f64) -> Self {
        Self::made(self.count, |i, j| self.at(i, j) + factor * other.at(i, j))
    }

    /// The sum with multiples of others, as complex numbers.
    pub fn joined(&self, others: &[(&Self, Complex)]) -> Matrix {
        let mut own = Matrix::zeros(self.count, self.count);
        for i in 0..self.count {
            for j in 0..self.count {
                let first = Complex::from(self.at(i, j));
                let add = |sum, (other, factor): &(&Self, Complex)| sum + *factor * other.at(i, j);
                own[(i, j)] = others.iter().fold(first, add);
            }
        }
        own
    }

    pub fn times(&self, other: &Self) -> Self {
        let one = |i, j| (0..self.count).map(|k| self.at(i, k) * other.at(k, j)).sum();
        Self::made(self.count, one)
    }

    pub fn transposed(&self) -> Self {
        Self::made(self.count, |i, j| self.at(j, i))
    }

    pub fn complex(&self) -> Matrix {
        self.joined(&[])
    }

    /// The triangular matrix `K` with `K K' = self`, after A.-L. Cholesky, or nothing
    /// if the matrix is not positive.
    pub fn root(&self) -> Option<Self> {
        let mut own = Self::zeros(self.count);
        for i in 0..self.count {
            for j in 0..=i {
                let rest: f64 = (0..j).map(|k| own.at(i, k) * own.at(j, k)).sum();
                let left = self.at(i, j) - rest;
                own.values[i * self.count + j] = if i != j {
                    left / own.at(j, j)
                } else if left > 1e-13 * self.at(i, i) {
                    left.sqrt()
                } else {
                    return None;
                };
            }
        }
        Some(own)
    }

    /// The eigenvalues of a symmetric matrix from small to large, and a matrix with an
    /// eigenvector in each column, after C. G. J. Jacobi.
    pub fn eigen(&self) -> (Vec<f64>, Self) {
        let count = self.count;
        let mut own = self.clone();
        let mut turned = Self::made(count, |i, j| if i == j { 1.0 } else { 0.0 });
        let most = self.largest();
        for _ in 0..60 {
            let mut settled = true;
            for a in 0..count {
                for b in a + 1..count {
                    let beside = own.at(a, b);
                    if beside.abs() <= 1e-16 * most {
                        continue;
                    }
                    settled = false;
                    let ratio = (own.at(b, b) - own.at(a, a)) / (2.0 * beside);
                    let tangent = ratio.signum() / (ratio.abs() + libm::hypot(ratio, 1.0));
                    let cosine = 1.0 / libm::hypot(tangent, 1.0);
                    let sine = cosine * tangent;
                    own.turn_columns(a, b, cosine, sine);
                    own = own.transposed();
                    own.turn_columns(a, b, cosine, sine);
                    own = own.transposed();
                    turned.turn_columns(a, b, cosine, sine);
                }
            }
            if settled {
                break;
            }
        }
        let mut order: Vec<usize> = (0..count).collect();
        order.sort_by(|a, b| own.at(*a, *a).total_cmp(&own.at(*b, *b)).then(a.cmp(b)));
        let values = order.iter().map(|k| own.at(*k, *k)).collect();
        (values, Self::made(count, |i, j| turned.at(i, order[j])))
    }

    fn turn_columns(&mut self, a: usize, b: usize, cosine: f64, sine: f64) {
        for i in 0..self.count {
            let (x, y) = (self.at(i, a), self.at(i, b));
            self.values[i * self.count + a] = x * cosine - y * sine;
            self.values[i * self.count + b] = x * sine + y * cosine;
        }
    }
}

/// Voltages and currents that travel without changing each other.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Modes {
    /// The voltages of the conductors for each mode, by columns. Its transpose gives
    /// the currents of the modes from those of the conductors, so that both have the
    /// same power.
    pub voltages: Real,
    /// The voltages of the modes from those of the conductors.
    pub inverse: Real,
}

impl Modes {
    /// Finds the modes of a line without losses, which make `inductance` and
    /// `capacitance` diagonal. Modes of one speed are chosen so that `loss` does not
    /// couple them either.
    pub fn new(inductance: &Real, capacitance: &Real, loss: &Real) -> Option<Self> {
        let count = inductance.count;
        let root = inductance.root()?;
        let (speeds, mut turned) = root.transposed().times(capacitance).times(&root).eigen();
        let mut from = 0;
        while from < count {
            let same = |own: &&f64| (**own - speeds[from]).abs() <= 1e-9 * speeds[from];
            let many = speeds[from..].iter().take_while(same).count();
            if many > 1 {
                // The losses seen by the currents of these modes. A current of the
                // modes is `V' i`, so `i` has the inverse, which is `K^-T turned` here.
                let inverse = inverse(&root)?.transposed().times(&turned);
                let seen = inverse.transposed().times(loss).times(&inverse);
                let part = Real::made(many, |i, j| seen.at(from + i, from + j));
                let (_, own) = part.eigen();
                let old = turned.clone();
                turned = Real::made(count, |i, j| match j.checked_sub(from) {
                    Some(k) if k < many => {
                        (0..many).map(|m| old.at(i, from + m) * own.at(m, k)).sum()
                    }
                    _ => old.at(i, j),
                });
            }
            from += many.max(1);
        }
        let mut voltages = root.times(&turned);
        // The conductor with the largest voltage of a mode has one volt.
        let largest = |j: usize| {
            let one = |a: f64, i: usize| {
                let own = voltages.at(i, j);
                if own.abs() > a.abs() * (1.0 + 1e-9) { own } else { a }
            };
            (0..count).fold(0.0, one)
        };
        let scale: Vec<f64> = (0..count).map(largest).collect();
        voltages = Real::made(count, |i, j| voltages.at(i, j) / scale[j]);
        let inverse = inverse(&voltages)?;
        Some(Self { voltages, inverse })
    }

    /// How much the impedances and admittances of a line let the modes change each other.
    pub fn mix(&self, z: &Matrix, y: &Matrix) -> f64 {
        let voltages = self.voltages.transposed().complex();
        beside(&self.inverse.complex(), z).max(beside(&voltages, y))
    }

    /// The impedances of each mode from those of the line, for each metre.
    pub fn impedances(&self, z: &Matrix) -> Vec<Complex> {
        diagonal(&self.inverse.complex(), z)
    }

    /// The admittances of each mode.
    pub fn admittances(&self, y: &Matrix) -> Vec<Complex> {
        diagonal(&self.voltages.transposed().complex(), y)
    }
}

/// The largest number beside the diagonal of `left own left'`, relative to those on it
/// in the same row and column.
fn beside(left: &Matrix, own: &Matrix) -> f64 {
    let all = left.times(own).times(&left.transpose());
    let mut most = 0.0_f64;
    for i in 0..all.rows() {
        for j in 0..i {
            let own = (size(all[(i, i)]) * size(all[(j, j)])).sqrt();
            let other = size(all[(i, j)]).max(size(all[(j, i)]));
            if other > 0.0 {
                most = most.max(other / own);
            }
        }
    }
    most
}

/// The diagonal of `left own left'`.
fn diagonal(left: &Matrix, own: &Matrix) -> Vec<Complex> {
    let all = left.times(own).times(&left.transpose());
    (0..all.rows()).map(|k| all[(k, k)]).collect()
}

fn inverse(own: &Real) -> Option<Real> {
    let one = Matrix::diagonal(&vec![Complex::from(1.0); own.count]);
    let found = own.complex().solve(&one)?;
    Some(Real::made(own.count, |i, j| found[(i, j)].re))
}
