//! Singular value decomposition of small matrices.

/// `A = U S V'` for a matrix that is given by its columns.
pub(crate) struct Decomposition {
    /// The singular values, from large to small.
    pub sizes: Vec<f64>,
    /// The columns of `U`. One that belongs to a zero is zero.
    pub left: Vec<Vec<f64>>,
    /// The columns of `V`.
    pub right: Vec<Vec<f64>>,
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Turns pairs of columns until all are at right angles (one-sided Jacobi
/// method), which finds small singular values as precisely as large ones.
pub(crate) fn decompose(mut columns: Vec<Vec<f64>>) -> Decomposition {
    let count = columns.len();
    let unit = |k: usize| (0..count).map(|j| if j == k { 1.0 } else { 0.0 }).collect();
    let mut right: Vec<Vec<f64>> = (0..count).map(unit).collect();
    for _ in 0..60 {
        let mut settled = true;
        for first in 0..count {
            for second in first + 1..count {
                let (a, b) = (&columns[first], &columns[second]);
                let (aa, bb, ab) = (dot(a, a), dot(b, b), dot(a, b));
                if ab == 0.0 || ab.abs() <= 1e-15 * (aa * bb).sqrt() {
                    continue;
                }
                settled = false;
                let ratio = (bb - aa) / (2.0 * ab);
                let tangent = ratio.signum() / (ratio.abs() + libm::hypot(ratio, 1.0));
                let cosine = libm::hypot(tangent, 1.0).recip();
                let sine = cosine * tangent;
                turn(&mut columns, first, second, (cosine, sine));
                turn(&mut right, first, second, (cosine, sine));
            }
        }
        if settled {
            break;
        }
    }
    let sizes: Vec<f64> = columns.iter().map(|column| dot(column, column).sqrt()).collect();
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|a, b| sizes[*b].total_cmp(&sizes[*a]).then(a.cmp(b)));
    let scaled = |k: &usize| -> Vec<f64> {
        let factor = if sizes[*k] > 0.0 { sizes[*k].recip() } else { 0.0 };
        columns[*k].iter().map(|value| value * factor).collect()
    };
    Decomposition {
        left: order.iter().map(scaled).collect(),
        right: order.iter().map(|k| right[*k].clone()).collect(),
        sizes: order.iter().map(|k| sizes[*k]).collect(),
    }
}

fn turn(columns: &mut [Vec<f64>], first: usize, second: usize, (cosine, sine): (f64, f64)) {
    let (head, tail) = columns.split_at_mut(second);
    for (a, b) in head[first].iter_mut().zip(&mut tail[0]) {
        (*a, *b) = (cosine * *a - sine * *b, sine * *a + cosine * *b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_matrix_is_the_product_of_its_parts() {
        let columns = vec![vec![1.0, 2.0, 3.0, 4.0], vec![2.0, 4.0, 6.0, 8.5], vec![0.0; 4]];
        let Decomposition { sizes, left, right } = decompose(columns.clone());
        assert!(sizes[0] > sizes[1] && sizes[1] > 0.0 && sizes[2] == 0.0, "{sizes:?}");
        for (k, column) in columns.iter().enumerate() {
            for (row, value) in column.iter().enumerate() {
                let sum: f64 = (0..3).map(|j| left[j][row] * sizes[j] * right[j][k]).sum();
                assert!((sum - value).abs() < 1e-14, "{sum} instead of {value}");
            }
        }
        assert!(dot(&left[0], &left[1]).abs() < 1e-14);
        assert!((dot(&right[0], &right[0]) - 1.0).abs() < 1e-14);
    }
}
