//! A piece of a line at one frequency.

use rustscape_solve::Complex;

use crate::matrix::{Matrix, ONE, size};

/// The S-parameters of something that is the same from both ends.
pub(crate) struct Section {
    /// What comes back.
    back: Matrix,
    /// What arrives at the other end.
    through: Matrix,
}

/// The series of `tanh(sqrt(x)) / sqrt(x)`.
const SERIES: [f64; 6] =
    [1.0, -1.0 / 3.0, 2.0 / 15.0, -17.0 / 315.0, 62.0 / 2835.0, -1382.0 / 155_925.0];

/// The largest `x` for the series, whose first neglected term is then below the
/// rounding of a number.
const SMALL: f64 = 2e-3;

fn unit(count: usize) -> Matrix {
    Matrix::diagonal(&vec![ONE; count])
}

/// The S-parameters of a piece of a line with these impedances and admittances for
/// each metre, for real references that both ends share.
///
/// The piece is halved until it is very short, and then put together again, which
/// loses nothing where a wave dies on its way.
pub(crate) fn section(z: &Matrix, y: &Matrix, length: f64, references: &[f64]) -> Option<Section> {
    let count = z.rows();
    let roots: Vec<Complex> = references.iter().map(|own| own.sqrt().into()).collect();
    let inverse: Vec<Complex> = references.iter().map(|own| (1.0 / own.sqrt()).into()).collect();
    let scale = |own: &Matrix, by: &[Complex]| {
        own.clone().scaled_rows(by).transpose().scaled_rows(by).transpose()
    };
    // In units of the references, both are numbers without a unit.
    let (z, y) = (scale(z, &inverse).scaled(0.5 * length), scale(y, &roots).scaled(0.5 * length));
    let most = |own: &Matrix| own.values().iter().map(|own| size(*own)).fold(0.0, f64::max);
    let both = most(&z) * most(&y) * crate::matrix::number(count);
    if !both.is_finite() {
        return None;
    }
    let mut halves = 0;
    let mut part = 1.0;
    while both * part * part > SMALL {
        halves += 1;
        part *= 0.5;
    }
    let (z, y) = (z.scaled(part), y.scaled(part));
    let series = |first: &Matrix, second: &Matrix| {
        // (1 + a1 x + a2 x^2 ...) first, with x = first second.
        let x = first.times(second);
        let last = SERIES.len() - 1;
        let start = unit(count).scaled(SERIES[last]);
        let sum = SERIES[..last]
            .iter()
            .rev()
            .fold(start, |sum, factor| x.times(&sum).plus(&unit(count).scaled(*factor)));
        sum.times(first)
    };
    // With equal voltages at both ends no current passes the middle, and with
    // opposite ones no voltage is there.
    let (open, short) = (series(&y, &z), series(&z, &y));
    let one = unit(count);
    let even = one.plus(&open).solve(&one.minus(&open))?;
    let odd = one.plus(&short).solve(&short.minus(&one))?;
    let mut own =
        Section { back: even.plus(&odd).scaled(0.5), through: even.minus(&odd).scaled(0.5) };
    for _ in 0..halves {
        let echo = one.minus(&own.back.times(&own.back)).solve(&own.through)?;
        let back = own.back.plus(&own.through.times(&own.back).times(&echo));
        own = Section { back, through: own.through.times(&echo) };
    }
    Some(own)
}

impl Section {
    /// The matrix for the near and the far end of each conductor in turn.
    pub fn whole(&self) -> Matrix {
        let count = self.back.rows();
        let mut own = Matrix::zeros(2 * count, 2 * count);
        for i in 0..count {
            for j in 0..count {
                for (part, near, far) in [(&self.back, 0, 1), (&self.through, 1, 0)] {
                    own[(2 * i, 2 * j + near)] = part[(i, j)];
                    own[(2 * i + 1, 2 * j + far)] = part[(i, j)];
                }
            }
        }
        own
    }
}
