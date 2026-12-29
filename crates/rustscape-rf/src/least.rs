//! Least squares with real numbers.

/// A matrix by its columns.
pub(crate) type Columns = Vec<Vec<f64>>;

/// Reflections that make the first columns triangular, after A. S. Householder.
pub(crate) struct Triangle {
    /// The columns, triangular above the diagonal.
    own: Columns,
    /// Each reflection `1 - 2 v v' / v'v`, with `v` and `2 / v'v`.
    mirrors: Vec<(Vec<f64>, f64)>,
}

impl Triangle {
    pub fn new(mut own: Columns) -> Self {
        let mut mirrors: Vec<(Vec<f64>, f64)> = Vec::new();
        for k in 0..own.len() {
            let mut column = std::mem::take(&mut own[k]);
            for (first, mirror) in mirrors.iter().enumerate() {
                reflect(&mut column, first, mirror);
            }
            let mut v: Vec<f64> = column.get(k..).unwrap_or(&[]).to_vec();
            let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            let mut factor = 0.0;
            if length > 0.0 {
                let end = if v[0] > 0.0 { -length } else { length };
                // Half the square of what `v` becomes.
                factor = 1.0 / (length * (length + v[0].abs()));
                v[0] -= end;
                column[k] = end;
                column[k + 1..].fill(0.0);
            }
            mirrors.push((v, factor));
            own[k] = column;
        }
        Self { own, mirrors }
    }

    /// Applies all reflections to a column.
    pub fn turn(&self, column: &mut [f64]) {
        for (first, mirror) in self.mirrors.iter().enumerate() {
            reflect(column, first, mirror);
        }
    }

    /// The triangle, column by column, with as many rows as columns.
    pub fn columns(&self) -> impl Iterator<Item = &[f64]> {
        let count = self.own.len();
        self.own.iter().map(move |own| &own[..count.min(own.len())])
    }

    /// The coefficients of the columns that come nearest to a column. Columns
    /// that add nothing to those before them get zero.
    pub fn solve(&self, mut right: Vec<f64>) -> Vec<f64> {
        self.turn(&mut right);
        let count = self.own.len();
        let mut found = vec![0.0; count];
        for k in (0..count).rev() {
            let column = &self.own[k];
            let size = column[..=k.min(column.len() - 1)].iter().map(|x| x * x).sum::<f64>().sqrt();
            let Some(end) = column.get(k).filter(|own| own.abs() > 1e-13 * size) else { continue };
            let rest = (k + 1..count).fold(right[k], |sum, j| sum - self.own[j][k] * found[j]);
            found[k] = rest / end;
        }
        found
    }
}

fn reflect(column: &mut [f64], first: usize, (v, factor): &(Vec<f64>, f64)) {
    let Some(own) = column.get_mut(first..) else { return };
    let sum: f64 = v.iter().zip(&*own).map(|(v, x)| v * x).sum::<f64>() * factor;
    own.iter_mut().zip(v).for_each(|(x, v)| *x -= sum * v);
}

/// Divides each column by its length and returns the lengths.
pub(crate) fn level(columns: &mut Columns) -> Vec<f64> {
    let one = |column: &mut Vec<f64>| {
        let length = column.iter().map(|x| x * x).sum::<f64>().sqrt();
        let length = if length > 0.0 { length } else { 1.0 };
        for x in column.iter_mut() {
            *x /= length;
        }
        length
    };
    columns.iter_mut().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_through_points_is_found() {
        // y = 2 + 3 x, with errors that no line can follow.
        let x = [0.0, 1.0, 2.0, 3.0];
        let y = [2.1, 4.9, 7.9, 11.1];
        let own = Triangle::new(vec![vec![1.0; 4], x.to_vec()]);
        let found = own.solve(y.to_vec());
        assert!((found[0] - 2.0).abs() < 1e-12 && (found[1] - 3.0).abs() < 1e-12, "{found:?}");
        // A column that repeats another adds nothing.
        let own = Triangle::new(vec![vec![1.0; 4], vec![1.0; 4]]);
        assert_eq!(own.solve(vec![5.0; 4])[1], 0.0);
    }
}
