//! Eigenvalues of real matrices.
//!
//! The matrix is split into independent blocks, balanced (Parlett and Reinsch
//! 1969), reduced to Hessenberg form by reflections and diagonalised by the
//! double-shift QR iteration (Francis 1961), as described by Golub and Van
//! Loan, "Matrix Computations".

use rustscape_compile::structure::{Incidence, Matching};
use rustscape_solve::Complex;

use crate::precise::{Double, Real};

/// Blocks up to this size are solved with twice the usual precision at once.
/// Larger ones only if the usual precision is not enough for them.
pub(crate) const PRECISE: usize = 100;

/// Rows of a square matrix.
pub(crate) type Rows<R> = Vec<Vec<R>>;

/// Rounds every entry to the usual precision.
fn rounded(a: &Rows<Double>) -> Rows<f64> {
    a.iter().map(|row| row.iter().map(|value| value.to_f64()).collect()).collect()
}

/// The eigenvalues, from small to large, or `None` if the iteration does not
/// converge.
pub(crate) fn eigenvalues(a: &Rows<Double>) -> Option<Vec<Complex>> {
    let mut found = Vec::new();
    for block in blocks(a) {
        let part: Rows<Double> =
            block.iter().map(|row| block.iter().map(|column| a[*row][*column]).collect()).collect();
        let quick = if block.len() > PRECISE { quickly(&part) } else { None };
        found.extend(match quick {
            Some(own) => own,
            None => solve(part)?,
        });
    }
    found.sort_by(|a, b| {
        let size = a.abs().total_cmp(&b.abs());
        size.then(a.re.total_cmp(&b.re)).then(a.im.total_cmp(&b.im))
    });
    Some(found)
}

/// The eigenvalues with the usual precision, or `None` if some are so small
/// next to the entries of the matrix that they would not be right.
fn quickly(a: &Rows<Double>) -> Option<Vec<Complex>> {
    let mut a = rounded(a);
    balance(&mut a);
    let largest = a.iter().flatten().fold(0.0_f64, |most, value| most.max(value.abs()));
    let found = solve(a)?;
    found.iter().all(|value| value.abs() >= 1e-8 * largest).then_some(found)
}

/// Groups of rows that depend on each other. The eigenvalues of the matrix are
/// those of the groups.
fn blocks<R: Real>(a: &Rows<R>) -> Vec<Vec<usize>> {
    let columns = |(row, values): (usize, &Vec<R>)| {
        (0..values.len()).filter(|k| *k == row || !values[*k].is_zero()).collect()
    };
    let rows = a.iter().enumerate().map(columns).collect();
    let own: Vec<Option<usize>> = (0..a.len()).map(Some).collect();
    let pairs = Matching { rows: own.clone(), columns: own };
    Incidence { rows, columns: a.len() }.blocks(&pairs)
}

/// Scales rows and columns by powers of two until both are about equally large.
/// Returns the factor of each column.
pub(crate) fn balance<R: Real>(a: &mut Rows<R>) -> Vec<f64> {
    let count = a.len();
    let mut factors = vec![1.0; count];
    // Entries are never larger than the usual numbers, so this is always enough.
    for _ in 0..200 {
        let mut settled = true;
        for k in 0..count {
            let size = |value: R| value.to_f64().abs();
            let others = || (0..count).filter(|j| *j != k);
            let column: f64 = others().map(|j| size(a[j][k])).sum();
            let row: f64 = others().map(|j| size(a[k][j])).sum();
            if column == 0.0 || row == 0.0 || !(column + row).is_finite() {
                continue;
            }
            let factor = ((row / column).log2() / 2.0).round().clamp(-500.0, 500.0).exp2();
            if column * factor + row / factor < 0.95 * (column + row) {
                settled = false;
                factors[k] *= factor;
                let (down, across) = (R::from(factor), R::from(1.0 / factor));
                for row in a.iter_mut() {
                    row[k] = row[k] * down;
                }
                a[k].iter_mut().for_each(|value| *value = *value * across);
            }
        }
        if settled {
            break;
        }
    }
    factors
}

/// A reflection `1 - factor * v * v'` that turns a vector into a multiple of
/// the first unit vector, or `None` if it is one already.
pub(crate) fn reflection<R: Real>(x: &[R]) -> Option<(Vec<R>, R)> {
    let zero = R::from(0.0);
    // A power of two keeps the squares within range.
    let largest = x.iter().fold(0.0_f64, |most, value| most.max(value.to_f64().abs()));
    if largest == 0.0 || x[1..].iter().all(|value| value.is_zero()) {
        return None;
    }
    let scale = R::from((-largest.log2().floor()).clamp(-1000.0, 1000.0).exp2());
    let mut v: Vec<R> = x.iter().map(|value| *value * scale).collect();
    let length = v.iter().fold(zero, |sum, value| sum + *value * *value).sqrt();
    let end = if v[0] < zero { length } else { -length };
    // `v'v / 2` is `length * (length + |v0|)`.
    let half = length * (length + v[0].abs());
    v[0] = v[0] - end;
    Some((v, R::from(1.0) / half))
}

/// Reflects rows from the left, in the given columns.
pub(crate) fn reflect_rows<R: Real>(
    a: &mut Rows<R>,
    first: usize,
    (v, factor): &(Vec<R>, R),
    columns: std::ops::Range<usize>,
) {
    for k in columns {
        let sum = v.iter().enumerate().fold(R::from(0.0), |sum, (j, v)| sum + *v * a[first + j][k]);
        let sum = sum * *factor;
        for (j, v) in v.iter().enumerate() {
            a[first + j][k] = a[first + j][k] - sum * *v;
        }
    }
}

/// Reflects columns from the right, in the given rows.
pub(crate) fn reflect_columns<R: Real>(
    a: &mut Rows<R>,
    first: usize,
    (v, factor): &(Vec<R>, R),
    rows: std::ops::Range<usize>,
) {
    for row in &mut a[rows] {
        let sum = v.iter().zip(&row[first..]).fold(R::from(0.0), |sum, (v, x)| sum + *v * *x);
        let sum = sum * *factor;
        for (x, v) in row[first..].iter_mut().zip(v) {
            *x = *x - sum * *v;
        }
    }
}

/// The eigenvalues of one block.
pub(crate) fn solve<R: Real>(mut a: Rows<R>) -> Option<Vec<Complex>> {
    let count = a.len();
    if a.iter().flatten().any(|value| !value.to_f64().is_finite()) {
        return None;
    }
    balance(&mut a);
    for k in 0..count.saturating_sub(2) {
        let x: Vec<R> = a[k + 1..].iter().map(|row| row[k]).collect();
        if let Some(mirror) = reflection(&x) {
            reflect_rows(&mut a, k + 1, &mirror, k..count);
            reflect_columns(&mut a, k + 1, &mirror, 0..count);
        }
        a[k + 2..].iter_mut().for_each(|row| row[k] = R::from(0.0));
    }
    let mut found = Vec::new();
    let mut end = count;
    let mut rounds = 0;
    let norm = a.iter().flatten().fold(0.0_f64, |most, value| most.max(value.to_f64().abs()));
    while end > 0 {
        // Entries that are as small as the rounding of the largest ones may
        // never become small next to their neighbours.
        let least = if rounds >= PATIENCE { R::EPSILON * norm } else { 0.0 };
        let start = split(&mut a, end, norm, least);
        match end - start {
            1 => found.push(Complex::from(a[start][start].to_f64())),
            2 => found.extend(pair(&a, start)),
            _ if rounds == 200 => return None,
            _ => {
                rounds += 1;
                sweep(&mut a, start, end, rounds % 10 == 0);
                continue;
            }
        }
        end = start;
        rounds = 0;
    }
    Some(found)
}

/// After this many steps for one eigenvalue, what is not larger than the
/// rounding of the whole matrix counts as zero.
const PATIENCE: usize = 20;

/// Finds where the last block that cannot be split further begins. Entries up
/// to `least` count as zero.
fn split<R: Real>(a: &mut Rows<R>, end: usize, norm: f64, least: f64) -> usize {
    for k in (1..end).rev() {
        let near = a[k][k].to_f64().abs() + a[k - 1][k - 1].to_f64().abs();
        let near = if near == 0.0 { norm } else { near };
        if a[k][k - 1].to_f64().abs() <= (R::EPSILON * near).max(least) {
            a[k][k - 1] = R::from(0.0);
            return k;
        }
    }
    0
}

/// Both eigenvalues of a block of two rows.
fn pair<R: Real>(a: &Rows<R>, k: usize) -> [Complex; 2] {
    let (first, last) = (a[k][k], a[k + 1][k + 1]);
    let half = (first - last) / R::from(2.0);
    let product = a[k][k + 1] * a[k + 1][k];
    let square = half * half + product;
    if square < R::from(0.0) {
        let middle = (last + half).to_f64();
        let imaginary = (-square).sqrt().to_f64();
        return [Complex::new(middle, -imaginary), Complex::new(middle, imaginary)];
    }
    let root = square.sqrt();
    let far = if half < R::from(0.0) { half - root } else { half + root };
    let one = last + far;
    // The other one from the product, which loses no digits.
    let other = if far.is_zero() { one } else { last - product / far };
    [Complex::from(one.to_f64()), Complex::from(other.to_f64())]
}

/// One step of the iteration for a block, with the eigenvalues of its last two
/// rows as shifts, or with others if those lead nowhere.
fn sweep<R: Real>(a: &mut Rows<R>, start: usize, end: usize, unusual: bool) {
    let count = a.len();
    let n = end - 1;
    let (sum, product) = if unusual {
        let size = a[n][n - 1].abs() + a[n - 1][n - 2].abs();
        (R::from(1.5) * size, size * size)
    } else {
        let sum = a[n][n] + a[n - 1][n - 1];
        (sum, a[n][n] * a[n - 1][n - 1] - a[n][n - 1] * a[n - 1][n])
    };
    let s = start;
    let corner = a[s][s];
    let mut x = vec![
        // The first column of the product of both shifted matrices, divided by
        // the entry below the corner.
        (corner * (corner - sum) + product) / a[s + 1][s] + a[s][s + 1],
        corner + a[s + 1][s + 1] - sum,
        a[s + 2][s + 1],
    ];
    for k in start..n {
        let size = (end - k).min(3);
        x.truncate(size);
        if let Some(mirror) = reflection(&x) {
            reflect_rows(a, k, &mirror, k.saturating_sub(1).max(start)..count);
            reflect_columns(a, k, &mirror, 0..(k + 4).min(end));
        }
        if k > start {
            for row in &mut a[k + 1..(k + 3).min(end)] {
                row[k - 1] = R::from(0.0);
            }
        }
        if k + 1 < n || size == 3 {
            x = (k + 1..(k + 4).min(end)).map(|row| a[row][k]).collect();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn precise(rows: &[&[f64]]) -> Rows<Double> {
        rows.iter().map(|row| row.iter().map(|value| Double::from(*value)).collect()).collect()
    }

    /// The matrix whose characteristic polynomial has these coefficients, from
    /// the constant one on. The leading one is one.
    fn companion(coefficients: &[f64]) -> Rows<Double> {
        let count = coefficients.len();
        let mut a = vec![vec![Double::from(0.0); count]; count];
        for (k, coefficient) in coefficients.iter().enumerate() {
            a[count - 1][k] = Double::from(-coefficient);
            if k + 1 < count {
                a[k][k + 1] = Double::from(1.0);
            }
        }
        a
    }

    #[track_caller]
    fn near(actual: Complex, re: f64, im: f64, tolerance: f64) {
        let error = (actual - Complex::new(re, im)).abs();
        assert!(error <= tolerance * re.hypot(im), "{actual} instead of {re} and {im}");
    }

    #[test]
    fn roots_of_polynomials_are_found() {
        // (x - 1)(x - 2)...(x - 5)
        let found = eigenvalues(&companion(&[-120.0, 274.0, -225.0, 85.0, -15.0])).unwrap();
        for (value, wanted) in found.iter().zip([1.0, 2.0, 3.0, 4.0, 5.0]) {
            near(*value, wanted, 0.0, 1e-14);
        }
        // (x^2 + 1)(x^2 + 2 x + 5)
        let found = eigenvalues(&companion(&[5.0, 2.0, 6.0, 2.0])).unwrap();
        near(found[0], 0.0, -1.0, 1e-14);
        near(found[1], 0.0, 1.0, 1e-14);
        near(found[2], -1.0, -2.0, 1e-14);
        near(found[3], -1.0, 2.0, 1e-14);
        // x^4 - 1, for which the usual shifts lead nowhere.
        let found = eigenvalues(&companion(&[-1.0, 0.0, 0.0, 0.0])).unwrap();
        assert!(found.iter().all(|value| (value.abs() - 1.0).abs() < 1e-14), "{found:?}");
    }

    #[test]
    fn eigenvalues_of_very_different_size_are_right() {
        // Roots at 1e-6, 1, 1e6 and 1e12.
        let roots = [1e-6, 1.0, 1e6, 1e12];
        let mut a = vec![vec![Double::from(0.0); 4]; 4];
        // Similar to a diagonal matrix by a unit triangular one and its inverse.
        for (k, root) in roots.iter().enumerate() {
            a[k][k] = Double::from(*root);
        }
        for k in 0..3 {
            let above = a[k].clone();
            for (value, above) in a[k + 1].iter_mut().zip(above) {
                *value = *value + above;
            }
            for row in &mut a {
                row[k] = row[k] - row[k + 1];
            }
        }
        for (value, wanted) in eigenvalues(&a).unwrap().iter().zip(roots) {
            near(*value, wanted, 0.0, 1e-12);
        }
    }

    #[test]
    fn large_and_split_matrices_are_solved() {
        // A chain: -2 on the diagonal and 1 next to it. Its eigenvalues are
        // -4 sin^2(k pi / (2 n + 2)).
        for count in [7, PRECISE + 20] {
            let mut a = vec![vec![Double::from(0.0); count + 1]; count + 1];
            for k in 0..count {
                a[k][k] = Double::from(-2.0);
                if k + 1 < count {
                    a[k][k + 1] = Double::from(1.0);
                    a[k + 1][k] = Double::from(1.0);
                }
            }
            let found = eigenvalues(&a).unwrap();
            assert_eq!(found[0], Complex::from(0.0));
            let (mut k, steps) = (0.0, 2.0 * f64::from(u32::try_from(count + 1).unwrap()));
            for value in &found[1..] {
                k += 1.0;
                let angle: f64 = k * std::f64::consts::PI / steps;
                near(*value, -4.0 * angle.sin().powi(2), 0.0, 1e-11);
            }
        }
        assert_eq!(eigenvalues(&precise(&[])).unwrap(), []);
        assert!(eigenvalues(&precise(&[&[f64::NAN]])).is_none());
        let jordan = precise(&[&[3.0, 1.0], &[0.0, 3.0]]);
        assert_eq!(eigenvalues(&jordan).unwrap(), [Complex::from(3.0); 2]);
    }
}
