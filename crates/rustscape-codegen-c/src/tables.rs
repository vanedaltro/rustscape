//! Tables on a grid as constant data.

use std::fmt::Write;

use rustscape_ir::{Extrapolation, Interpolation, Layout, MAX_AXES, Table};

use crate::layout::{INDENT, list};
use crate::options::Number;

/// What the code needs to know about a table.
pub(crate) struct Grid {
    pub axes: Vec<Vec<f64>>,
    /// For each node its value or, for smooth tables, all products of slopes:
    /// entry `m` is differentiated once by each axis whose bit is set in `m`.
    pub nodes: Vec<f64>,
    pub smooth: bool,
    pub hold: bool,
}

impl Grid {
    /// The data of a table, or `None` if its points are not on a grid.
    pub fn new(table: &Table) -> Option<Self> {
        let Layout::Gridded(interpolation) = table.layout() else { return None };
        let axes: Vec<Vec<f64>> = table.axes().iter().map(|axis| axis.data.clone()).collect();
        let smooth = interpolation == Interpolation::Smooth;
        let hold = table.extrapolation() == Extrapolation::Nearest;
        let nodes = table.nodes()?.to_vec();
        Some(Self { axes, nodes, smooth, hold })
    }

    /// Whether the data keeps its order and size with this type of numbers.
    pub fn fits(&self, number: Number) -> bool {
        let steep = |pair: &[f64]| {
            let width = number.round(number.round(pair[1]) - number.round(pair[0]));
            width <= 0.0 || !number.round(width.recip()).is_finite()
        };
        !self.nodes.iter().chain(self.axes.iter().flatten()).any(|x| number.loses(*x))
            && !self.axes.iter().any(|axis| axis.windows(2).any(steep))
    }

    /// The room for the numbers that a lookup combines. GCC expects at least
    /// four, because it cannot tell that no table is smooth.
    pub fn corners(&self) -> usize {
        (1 << (self.axes.len() * if self.smooth { 2 } else { 1 })).max(4)
    }

    pub fn write(&self, to: &mut String, number: Number, position: usize) {
        let literal = |x: &f64| number.literal(*x);
        for (k, axis) in self.axes.iter().enumerate() {
            let _ = writeln!(
                to,
                "static const real table_{position}_axis_{k}[{}] = {{{}}};",
                axis.len(),
                list(axis.iter().map(literal))
            );
        }
        let _ = writeln!(
            to,
            "static const real table_{position}_nodes[{}] = {{{}}};",
            self.nodes.len(),
            list(self.nodes.iter().map(literal))
        );
        let sizes: Vec<usize> = self.axes.iter().map(Vec::len).collect();
        let strides = (0..sizes.len()).map(|k| sizes[k + 1..].iter().product::<usize>());
        let padded = |numbers: Vec<usize>| {
            let mut numbers: Vec<String> = numbers.iter().map(ToString::to_string).collect();
            numbers.resize(MAX_AXES, "0".to_owned());
            numbers.join(", ")
        };
        let names = (0..MAX_AXES).map(|k| {
            if k < sizes.len() { format!("table_{position}_axis_{k}") } else { "0".to_owned() }
        });
        let names: Vec<String> = names.collect();
        let _ = writeln!(
            to,
            "static const table table_{position} = {{\n{INDENT}{}, {}, {},\n{INDENT}{{{}}},\n\
             {INDENT}{{{}}},\n{INDENT}{{{}}},\n{INDENT}table_{position}_nodes\n}};\n",
            sizes.len(),
            u8::from(self.smooth),
            u8::from(self.hold),
            padded(sizes.clone()),
            padded(strides.collect()),
            names.join(", ")
        );
    }
}

/// The functions that read tables. The search takes the same number of steps
/// for every point.
pub(crate) const LOOKUP: &str = "\
/* Data on a grid of one to four coordinates. */
typedef struct {
    int count;         /* number of coordinates */
    int smooth;        /* cubic pieces instead of straight ones */
    int hold;          /* keeps the value of the edge outside */
    int sizes[4];      /* number of breakpoints */
    int strides[4];    /* distance between neighbours in the nodes */
    const real *axes[4];
    const real *nodes; /* values; for smooth tables with products of slopes */
} table;

/* Finds the cell that a coordinate lies in, or the closest one, and the weights
   of its left value, right value, left slope and right slope. In a table with
   straight pieces, the third is the weight of the rise from left to right. */
static int weigh(const table *of, int axis, unsigned int order, real at, real weights[4])
{
    const real *const points = of->axes[axis];
    int cell = 0;
    int cells = of->sizes[axis] - 1;
    real low, high, width, per, t;

    while (cells > 1) {
        const int half = cells / 2;
        cell += points[cell + half] <= at ? half : 0;
        cells -= half;
    }
    low = points[cell];
    high = points[cell + 1];
    weights[0] = @ZERO;
    weights[1] = @ZERO;
    weights[2] = @ZERO;
    weights[3] = @ZERO;
    if ((of->smooth || of->hold) && (at < low || at > high)) {
        const int side = at > high;
        if (order == 0u) {
            weights[side] = @ONE;
            weights[2 + side] = of->hold ? @ZERO : at - (side ? high : low);
        } else if (order == 1u && !of->hold) {
            weights[2 + side] = @ONE;
        }
        return cell;
    }
    width = high - low;
    per = @ONE / width;
    if (order == 0u && (at < low || at > high)) {
        /* Weights of the two values would be large and nearly cancel. */
        const int side = at > high;
        weights[side] = @ONE;
        weights[2] = (at - (side ? high : low)) * per;
        return cell;
    }
    /* The far end must be hit exactly. */
    t = at == high ? @ONE : (at - low) * per;
    if (!of->smooth) {
        if (order == 0u) {
            weights[0] = @ONE - t;
            weights[1] = t;
        } else if (order == 1u) {
            weights[0] = -per;
            weights[1] = per;
        }
    } else if (order == 0u) {
        weights[0] = (@TWO * t - @THREE) * t * t + @ONE;
        weights[1] = (@THREE - @TWO * t) * t * t;
        weights[2] = ((t - @TWO) * t + @ONE) * t * width;
        weights[3] = (t - @ONE) * t * t * width;
    } else if (order == 1u) {
        const real six = @SIX * per;
        const real three = @THREE * per;
        weights[0] = (six * t - six) * t;
        weights[1] = (six - six * t) * t;
        weights[2] = ((three * t - @FOUR * per) * t + per) * width;
        weights[3] = (three * t - @TWO * per) * t * width;
    } else if (order == 2u) {
        const real six = @SIX * per * per;
        const real three = @THREE * per * per;
        weights[0] = @TWO * six * t - six;
        weights[1] = six - @TWO * six * t;
        weights[2] = (@TWO * three * t - @FOUR * per * per) * width;
        weights[3] = (@TWO * three * t - @TWO * per * per) * width;
    } else if (order == 3u) {
        const real six = @SIX * per * per;
        const real three = @THREE * per * per;
        weights[0] = @TWO * six * per;
        weights[1] = -weights[0];
        weights[2] = @TWO * three * per * width;
        weights[3] = weights[2];
    }
    return cell;
}

/* The value or a derivative at a point. `orders` says how often it is
   differentiated by each coordinate, with four bits for each. */
static real lookup(const table *of, unsigned int orders, const real *at)
{
    const int count = of->count;
    const int bits = of->smooth ? 2 : 1;
    const int ends = 1 << bits;
    const int kinds = of->smooth ? 1 << count : 1;
    real weights[4][4];
    real corners[@CORNERS];
    int size = 1 << (bits * count);
    int base = 0;
    int axis, k, digit;

    for (axis = 0; axis < count; axis++) {
        const unsigned int order = (orders >> (4 * axis)) & 15u;
        base += weigh(of, axis, order, at[axis], weights[axis]) * of->strides[axis];
    }
    for (k = 0; k < size; k++) {
        int node = base;
        int kind = 0;
        for (axis = 0; axis < count; axis++) {
            digit = k >> (bits * (count - 1 - axis));
            node += (digit & 1) * of->strides[axis];
            kind |= of->smooth ? ((digit >> 1) & 1) << axis : 0;
        }
        corners[k] = of->nodes[node * kinds + kind];
    }
    /* Combines one coordinate after the other, from the last to the first. */
    for (axis = count - 1; axis >= 0; axis--) {
        const real *const own = weights[axis];
        size /= ends;
        for (k = 0; k < size; k++) {
            const real *const from = &corners[k * ends];
            real sum = own[0] * from[0] + own[1] * from[1];
            sum += own[2] * (of->smooth ? from[2] : from[1] - from[0]);
            corners[k] = of->smooth ? sum + own[3] * from[3] : sum;
        }
    }
    return corners[0];
}

";

/// Whether a point lies within the data.
pub(crate) const INSIDE: &str = "\
/* Whether a point lies within the data, apart from round-off at the edge. */
static int is_inside(const table *of, const real *at)
{
    int inside = 1;
    int axis;

    for (axis = 0; axis < of->count; axis++) {
        const real low = of->axes[axis][0];
        const real high = of->axes[axis][of->sizes[axis] - 1];
        const real slack = @SLACK * (high - low);
        inside &= at[axis] >= low - slack && at[axis] <= high + slack;
    }
    return inside;
}

";
