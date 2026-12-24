//! Interpolation of data on a grid.

use crate::evaluate::Number;
use crate::graph::BinaryOp::{Add, Multiply, Subtract};

use super::{Interpolation, MAX_AXES, Partial, Problem, RANGE_SLACK, Samples, dot, problem};

/// Checks the axes and the number of values, and makes falling axes rise.
pub(super) fn normalise(
    axes: &mut [Samples],
    values: &mut [f64],
    interpolation: Interpolation,
) -> Result<(), Problem> {
    let least = if interpolation == Interpolation::Smooth { 3 } else { 2 };
    for (index, axis) in axes.iter().enumerate() {
        if axis.data.len() < least {
            return Err(Problem {
                message: format!(
                    "coordinate {} has {} breakpoints but needs at least {least}",
                    index + 1,
                    axis.data.len()
                ),
                help: (least == 3).then_some("linear interpolation needs only two"),
            });
        }
        let falls = axis.data[1] < axis.data[0];
        let ordered = |pair: &[f64]| if falls { pair[1] < pair[0] } else { pair[0] < pair[1] };
        if let Some(at) = axis.data.windows(2).position(|pair| !ordered(pair)) {
            let from_si = |value| axis.unit.from_si(value, rustscape_units::Temperature::Absolute);
            return Err(Problem {
                message: format!(
                    "the breakpoints of coordinate {} must always rise or always fall, but \
                     number {} is {} and number {} is {}",
                    index + 1,
                    at + 1,
                    from_si(axis.data[at]),
                    at + 2,
                    from_si(axis.data[at + 1])
                ),
                help: Some("sort the data and remove repeated breakpoints"),
            });
        }
    }
    let sizes: Vec<usize> = axes.iter().map(|axis| axis.data.len()).collect();
    let count = sizes.iter().try_fold(1_usize, |product, size| product.checked_mul(*size));
    if count != Some(values.len()) {
        let sizes: Vec<String> = sizes.iter().map(ToString::to_string).collect();
        return Err(problem(format!(
            "a table with {} breakpoints needs as many values, but there are {}",
            sizes.join(" x "),
            values.len()
        )));
    }
    let mut stride = values.len();
    for axis in axes {
        let size = axis.data.len();
        let block = stride;
        stride /= size;
        if axis.data[1] < axis.data[0] {
            axis.data.reverse();
            for part in values.chunks_mut(block) {
                let reversed: Vec<f64> = part.chunks(stride).rev().flatten().copied().collect();
                part.copy_from_slice(&reversed);
            }
        }
    }
    Ok(())
}

/// Data on a grid with the slopes needed for smooth interpolation.
#[derive(Debug)]
pub(super) struct Grid {
    axes: Vec<Vec<f64>>,
    /// Distance between neighbours along each axis in the list of nodes.
    strides: [usize; MAX_AXES],
    smooth: bool,
    /// Whether the value at the edge is kept outside.
    hold: bool,
    /// For each node its value or, if smooth, all products of slopes: entry
    /// `m` is differentiated once by each axis whose bit is set in `m`.
    nodes: Vec<f64>,
}

/// Coefficients in ascending powers of the position `t` in a cell, for the
/// left value, right value, left slope and right slope.
type Basis = [[f64; 4]; 4];

const LINEAR: Basis = [[1.0, -1.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0; 4]];

/// Cubic Hermite polynomials.
const CUBIC: Basis =
    [[1.0, 0.0, -3.0, 2.0], [0.0, 0.0, 3.0, -2.0], [0.0, 1.0, -2.0, 1.0], [0.0, 0.0, -1.0, 1.0]];

fn polynomial<T: Number>(coefficients: [f64; 4], t: T) -> T {
    let [first @ .., last] = coefficients;
    first.iter().rev().fold(T::from_f64(last), |sum, coefficient| {
        sum.binary(Multiply, t).binary(Add, T::from_f64(*coefficient))
    })
}

impl Grid {
    pub fn new(
        axes: Vec<Vec<f64>>,
        values: &[f64],
        smooth: bool,
        hold: bool,
    ) -> Result<Self, Problem> {
        let mut strides = [1; MAX_AXES];
        for axis in (1..axes.len()).rev() {
            strides[axis - 1] = strides[axis] * axes[axis].len();
        }
        let nodes = if smooth { slopes(&axes, &strides, values) } else { values.to_vec() };
        let steps = axes.iter().flat_map(|axis| axis.windows(2)).map(|p| (p[1] - p[0]).recip());
        if !steps.chain(nodes.iter().copied()).all(f64::is_finite) {
            return Err(problem("this table is too steep: neighbouring points are too close"));
        }
        Ok(Self { axes, strides, smooth, hold, nodes })
    }

    pub fn nodes(&self) -> &[f64] {
        &self.nodes
    }

    pub fn contains(&self, point: &[f64]) -> bool {
        self.axes.iter().zip(point).all(|(axis, x)| {
            let (low, high) = (axis[0], axis[axis.len() - 1]);
            let slack = RANGE_SLACK * (high - low);
            (low - slack..=high + slack).contains(x)
        })
    }

    /// The cell a coordinate lies in, or the closest one, and the weights of
    /// its left value, right value, left slope and right slope. With linear
    /// interpolation the third is the weight of the rise from left to right.
    fn weights<T: Number>(&self, axis: usize, order: u8, x: T) -> (usize, [T; 4]) {
        let points = &self.axes[axis];
        let last = points.len() - 1;
        let real = x.real();
        let cell = points.partition_point(|p| *p <= real).saturating_sub(1).min(last - 1);
        let number = T::from_f64;
        let (low, high) = (points[cell], points[cell + 1]);
        if (self.smooth || self.hold) && (real < low || real > high) {
            let mut weights = [number(0.0); 4];
            let (side, edge) = if real < low { (0, low) } else { (1, high) };
            match order {
                0 => {
                    weights[side] = number(1.0);
                    if !self.hold {
                        weights[2 + side] = x.binary(Subtract, number(edge));
                    }
                }
                1 if !self.hold => weights[2 + side] = number(1.0),
                _ => {}
            }
            return (cell, weights);
        }
        let width = high - low;
        let per = width.recip();
        if !self.smooth && order == 0 && (real < low || real > high) {
            // Weights of the two values would be large and nearly cancel.
            let (side, edge) = if real < low { (0, low) } else { (1, high) };
            let mut weights = [number(0.0); 4];
            weights[side] = number(1.0);
            weights[2] = x.binary(Subtract, number(edge)).binary(Multiply, number(per));
            return (cell, weights);
        }
        let mut basis = if self.smooth { CUBIC } else { LINEAR };
        for polynomial in &mut basis {
            for _ in 0..order {
                let [_, one, two, three] = *polynomial;
                *polynomial = [one * per, 2.0 * two * per, 3.0 * three * per, 0.0];
            }
        }
        let t = x.binary(Subtract, number(low)).binary(Multiply, number(per));
        // The far end must be hit exactly.
        let t = if real == high { t.binary(Add, number(1.0 - t.real())) } else { t };
        let [left, right, rise, fall] = basis.map(|coefficients| polynomial(coefficients, t));
        let slope = |weight: T| weight.binary(Multiply, number(width));
        (cell, [left, right, slope(rise), slope(fall)])
    }

    /// Combines the values, and with smooth interpolation the slopes, at the two
    /// ends of a cell along one axis.
    fn along<T: Number>(&self, weights: &[T; 4], node: impl Fn(usize) -> T) -> T {
        if self.smooth {
            return dot(weights.iter().enumerate().map(|(digit, weight)| (*weight, node(digit))));
        }
        let (left, right) = (node(0), node(1));
        let rise = right.binary(Subtract, left);
        dot([(weights[0], left), (weights[1], right), (weights[2], rise)])
    }

    /// The value or a derivative. Works axis by axis, from the last to the
    /// first, on the corners of one cell.
    pub fn evaluate<T: Number>(&self, partial: Partial, point: &[T]) -> T {
        let count = point.len();
        let zero = T::from_f64(0.0);
        let mut weights = [[zero; 4]; MAX_AXES];
        let mut base = 0;
        for (axis, x) in point.iter().enumerate() {
            let (cell, own) = self.weights(axis, partial.0[axis], *x);
            base += cell * self.strides[axis];
            weights[axis] = own;
        }
        // Each axis contributes one digit to the position in the buffer: which
        // end of the cell, and whether the value or the slope there.
        let bits = if self.smooth { 2 } else { 1 };
        if count == 1 {
            let nodes = &self.nodes[base * bits..];
            let node = |d: usize| T::from_f64(nodes[(d & 1) * bits + (d >> 1)]);
            return self.along(&weights[0], node);
        }
        let kinds = if self.smooth { 1 << count } else { 1 };
        let mut buffer = [zero; 256];
        let mut size = 1 << (bits * count);
        for (index, entry) in buffer.iter_mut().take(size).enumerate() {
            let (mut node, mut kind) = (base, 0);
            for axis in 0..count {
                let digit = index >> (bits * (count - 1 - axis));
                node += (digit & 1) * self.strides[axis];
                if self.smooth {
                    kind |= (digit >> 1 & 1) << axis;
                }
            }
            *entry = T::from_f64(self.nodes[node * kinds + kind]);
        }
        for own in weights.iter().take(count).rev() {
            let width = 1 << bits;
            size >>= bits;
            for target in 0..size {
                buffer[target] = self.along(own, |digit| buffer[target * width + digit]);
            }
        }
        buffer[0]
    }
}

/// The values and all products of slopes at each node.
fn slopes(axes: &[Vec<f64>], strides: &[usize; MAX_AXES], values: &[f64]) -> Vec<f64> {
    let kinds = 1 << axes.len();
    let mut nodes = vec![0.0; values.len() * kinds];
    for (node, value) in values.iter().enumerate() {
        nodes[node * kinds] = *value;
    }
    for (axis, points) in axes.iter().enumerate() {
        let (stride, size) = (strides[axis], points.len());
        for start in (0..values.len()).filter(|node| node / stride % size == 0) {
            for kind in 0..1 << axis {
                let at = |k: usize| (start + k * stride) * kinds + kind;
                let line: Vec<f64> = (0..size).map(|k| nodes[at(k)]).collect();
                for (k, slope) in line_slopes(points, &line, kind == 0).into_iter().enumerate() {
                    nodes[at(k) + (1 << axis)] = slope;
                }
            }
        }
    }
    nodes
}

/// Slopes at the points of one line; see [`Interpolation::Smooth`]. Limits
/// matter only for values, not for slopes of slopes.
fn line_slopes(x: &[f64], y: &[f64], limited: bool) -> Vec<f64> {
    // Slopes of the cells, with two more at each end by linear extension.
    let mut cells = vec![0.0; 2];
    cells.extend(x.windows(2).zip(y.windows(2)).map(|(x, y)| (y[1] - y[0]) / (x[1] - x[0])));
    let last = cells.len() - 1;
    cells[1] = 2.0 * cells[2] - cells[3];
    cells[0] = 2.0 * cells[1] - cells[2];
    cells.push(2.0 * cells[last] - cells[last - 1]);
    cells.push(2.0 * cells[last + 1] - cells[last]);
    let weight = |a: f64, b: f64| (a - b).abs() + (a + b).abs() / 2.0;
    (0..x.len())
        .map(|k| {
            let [before, left, right, after] = [cells[k], cells[k + 1], cells[k + 2], cells[k + 3]];
            let (a, b) = (weight(after, right), weight(left, before));
            let slope =
                if a + b > 0.0 { left * (a / (a + b)) + right * (b / (a + b)) } else { 0.0 };
            if !limited {
                slope
            } else if k == 0 {
                between(slope, right)
            } else if k + 1 == x.len() {
                between(slope, left)
            } else if left * right < 0.0 {
                // A peak or valley of the data may be rounded.
                slope
            } else if left == 0.0 || right == 0.0 {
                0.0
            } else {
                between(slope, if left.abs() < right.abs() { left } else { right })
            }
        })
        .collect()
}

/// Limits a slope to the range from zero to three times that of a cell, in
/// which a cubic polynomial cannot turn back within the cell.
fn between(slope: f64, cell: f64) -> f64 {
    let limit = 3.0 * cell;
    slope.clamp(limit.min(0.0), limit.max(0.0))
}
