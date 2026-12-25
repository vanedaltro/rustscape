//! Writes the interpolation of data on a grid as machine code.
//!
//! The operations are those of the bytecode in the same order, so the bits are the
//! same. Two things make them fast. Lookups at one point share the search for the
//! cell, the weights and the numbers at its corners, also between tables with the
//! same breakpoints. And nothing branches: the search takes the same steps for
//! every point, and what holds outside the data is computed and then chosen.

use std::collections::{BTreeSet, HashMap};

use cranelift_codegen::ir::condcodes::FloatCC;
use cranelift_codegen::ir::types::{F64, I8, I64};
use cranelift_codegen::ir::{InstBuilder, MemFlagsData, Value};
use rustscape_ir::{Extrapolation, Interpolation, Layout, MAX_AXES, Partial, RANGE_SLACK, Table};

use crate::emit::Writer;

/// Positions of numbers have to fit into the offsets of machine instructions.
const LARGEST: usize = 1 << 27;

/// How a grid is interpolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Rules {
    smooth: bool,
    /// Whether the value at the edge is kept outside.
    hold: bool,
}

fn rules(table: &Table) -> Rules {
    Rules {
        smooth: table.layout() == Layout::Gridded(Interpolation::Smooth),
        hold: table.extrapolation() == Extrapolation::Nearest,
    }
}

/// Whether a table can be interpolated by machine code, with so many coordinates.
pub(crate) fn is_native(table: &Table, coordinates: usize) -> bool {
    table.nodes().is_some_and(|nodes| nodes.len() < LARGEST) && coordinates == table.axes().len()
}

/// How long a lookup is, compared to other steps. A lookup that shares nothing with
/// others has about three times as many operations, but most have much in common,
/// and share more in longer functions.
pub(crate) fn size(table: &Table) -> usize {
    let ends = if rules(table).smooth { 4_usize } else { 2 };
    (0..table.axes().len()).map(|axis| 7 + 3 * ends.pow(u32::try_from(axis).unwrap_or(0))).sum()
}

/// The cell in which a coordinate lies.
#[derive(Debug, Clone, Copy)]
struct Cell {
    /// Eight times its number.
    offset: Value,
    low: Value,
    high: Value,
    /// The reciprocal of its width.
    per: Value,
    width: Value,
    /// Where the coordinate lies in the cell, continued outside.
    free: Value,
    /// The same, but not less than zero and not more than one.
    part: Value,
    below: Value,
    above: Value,
}

/// A factor in a polynomial.
#[derive(Debug, Clone, Copy)]
enum Factor {
    Constant(f64),
    Computed(Value),
}

/// Factors of rising powers of the position in a cell.
type Polynomial = [f64; 4];

/// For the left value, right value, left slope and right slope.
const LINEAR: [Polynomial; 4] = [[1.0, -1.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0; 4], [0.0; 4]];
const CUBIC: [Polynomial; 4] =
    [[1.0, 0.0, -3.0, 2.0], [0.0, 0.0, 3.0, -2.0], [0.0, 1.0, -2.0, 1.0], [0.0, 0.0, -1.0, 1.0]];

/// A coordinate of a table: the position of its breakpoints in [`Memo::axes`],
/// and the value.
type Coordinate = (usize, Value);

/// What lookups in one function have in common.
#[derive(Debug, Default)]
pub(crate) struct Memo {
    /// Different lists of breakpoints, with a table and axis that have them.
    axes: Vec<(u32, usize)>,
    known: HashMap<(u32, usize), usize>,
    addresses: HashMap<u64, Value>,
    cells: HashMap<Coordinate, Cell>,
    /// Positions in `weights`.
    orders: HashMap<(Coordinate, u8, Rules), usize>,
    weights: Vec<[Value; 4]>,
    /// The address of the first corner of a cell.
    corners: HashMap<(u32, [Option<Value>; MAX_AXES]), Value>,
    /// Interpolated along the last axes, by the first corner, the weights along
    /// these axes, and which number that belongs to the corner.
    parts: HashMap<(Value, Vec<usize>, i32), Value>,
}

impl Memo {
    /// The tables with numbers that the function reads.
    pub fn tables(&self) -> impl Iterator<Item = u32> + use<> {
        // Every lookup first asks for the breakpoints of its table.
        self.known.keys().map(|(table, _)| *table).collect::<BTreeSet<u32>>().into_iter()
    }
}

/// A lookup being written.
struct Lookup {
    rules: Rules,
    corner: Value,
    weights: Vec<usize>,
    /// Distance between neighbours along each axis, in numbers.
    strides: Vec<i32>,
}

/// The distance in numbers between neighbours along each axis.
fn strides(table: &Table) -> Vec<i64> {
    let mut stride = if rules(table).smooth { 1 << table.axes().len() } else { 1 };
    let mut strides: Vec<i64> = (table.axes().iter().rev())
        .map(|axis| {
            let own = stride;
            stride *= i64::try_from(axis.data.len()).unwrap_or(i64::MAX);
            own
        })
        .collect();
    strides.reverse();
    strides
}

impl<'a> Writer<'a> {
    fn table(&self, table: u32) -> &'a Table {
        &self.listing.tables[table as usize]
    }

    /// The address of numbers that belong to a table of the listing. The code
    /// keeps the tables; see [`crate::memory::Code`].
    fn address(&mut self, numbers: &[f64]) -> Value {
        let address = numbers.as_ptr().expose_provenance() as u64;
        if let Some(known) = self.grids.addresses.get(&address) {
            return *known;
        }
        let made = self.cursor.ins().iconst(I64, address.cast_signed());
        self.grids.addresses.insert(address, made);
        made
    }

    fn number_at(&mut self, address: Value, position: i32) -> Value {
        // Nobody changes the numbers of a table.
        let flags = MemFlagsData::trusted().with_readonly(true);
        self.cursor.ins().load(F64, flags, address, 8 * position)
    }

    /// The position of a list of breakpoints among the different ones.
    fn axis(&mut self, table: u32, axis: usize) -> usize {
        if let Some(known) = self.grids.known.get(&(table, axis)) {
            return *known;
        }
        let points = |table: u32, axis: usize| &self.table(table).axes()[axis].data;
        let own = points(table, axis);
        let same = |(table, axis): &(u32, usize)| points(*table, *axis) == own;
        let position = self.grids.axes.iter().position(same);
        let position = position.unwrap_or_else(|| {
            self.grids.axes.push((table, axis));
            self.grids.axes.len() - 1
        });
        self.grids.known.insert((table, axis), position);
        position
    }

    fn cell(&mut self, coordinate: Coordinate) -> Cell {
        if let Some(cell) = self.grids.cells.get(&coordinate) {
            return *cell;
        }
        let (axis, x) = coordinate;
        let (table, axis) = self.grids.axes[axis];
        let points = &self.table(table).axes()[axis].data;
        let first = self.address(points);
        // The number of points up to `x`, without the first and last. Each step
        // halves how many are left. For what is not a number it is zero.
        let (mut start, mut left) = (first, points.len() - 2);
        while left > 0 {
            let half = left.div_ceil(2);
            let half_offset = i64::try_from(8 * half).expect("a list fits into memory");
            let next = self.cursor.ins().iadd_imm_s(start, half_offset);
            let point = self.number_at(next, 0);
            let up = self.cursor.ins().fcmp(FloatCC::LessThanOrEqual, point, x);
            start = self.cursor.ins().select(up, next, start);
            left -= half;
        }
        let offset = self.cursor.ins().isub(start, first);
        let (low, high) = (self.number_at(start, 0), self.number_at(start, 1));
        let (zero, one) = (self.constant(0.0), self.constant(1.0));
        let width = self.cursor.ins().fsub(high, low);
        let per = self.cursor.ins().fdiv(one, width);
        let distance = self.cursor.ins().fsub(x, low);
        let free = self.cursor.ins().fmul(distance, per);
        let below = self.cursor.ins().fcmp(FloatCC::LessThan, x, low);
        let above = self.cursor.ins().fcmp(FloatCC::GreaterThan, x, high);
        // The far end must be hit exactly.
        let ends = self.cursor.ins().fcmp(FloatCC::GreaterThanOrEqual, x, high);
        let part = self.cursor.ins().select(ends, one, free);
        let part = self.cursor.ins().select(below, zero, part);
        let cell = Cell { offset, low, high, per, width, free, part, below, above };
        self.grids.cells.insert(coordinate, cell);
        cell
    }

    fn scaled(&mut self, factor: Factor, by: f64, per: Value) -> Factor {
        let product = match factor {
            Factor::Constant(0.0) => return factor,
            Factor::Constant(value) => self.constant(by * value),
            Factor::Computed(value) if by == 1.0 => value,
            Factor::Computed(value) => {
                let by = self.constant(by);
                self.cursor.ins().fmul(by, value)
            }
        };
        Factor::Computed(self.cursor.ins().fmul(product, per))
    }

    /// The value of a polynomial, whose `order`th derivative is taken first.
    /// `nothing` is zero, or not a number if that has to follow from the position.
    fn polynomial(
        &mut self,
        own: Polynomial,
        order: u8,
        per: Value,
        (t, nothing): (Value, Value),
    ) -> Value {
        let mut factors = own.map(Factor::Constant);
        for _ in 0..order {
            let [_, one, two, three] = factors;
            let one = self.scaled(one, 1.0, per);
            let (two, three) = (self.scaled(two, 2.0, per), self.scaled(three, 3.0, per));
            factors = [one, two, three, Factor::Constant(0.0)];
        }
        let is_zero = |factor: &Factor| matches!(factor, Factor::Constant(0.0));
        let Some(highest) = factors.iter().rposition(|factor| !is_zero(factor)) else {
            return nothing;
        };
        // One times the position is the position.
        let is_one = highest > 0 && matches!(factors[highest], Factor::Constant(1.0));
        let mut sum = self.factor(factors[highest]);
        if nothing != self.constant(0.0) {
            sum = self.cursor.ins().fadd(sum, nothing);
        }
        for power in (0..highest).rev() {
            let first = is_one && power + 1 == highest;
            sum = if first { t } else { self.cursor.ins().fmul(sum, t) };
            // Only the last sum can depend on the sign of a zero.
            if power == 0 || !is_zero(&factors[power]) {
                let factor = self.factor(factors[power]);
                sum = self.cursor.ins().fadd(sum, factor);
            }
        }
        sum
    }

    fn factor(&mut self, factor: Factor) -> Value {
        match factor {
            Factor::Constant(value) => self.constant(value),
            Factor::Computed(value) => value,
        }
    }

    /// The weights of the left value, right value, left slope and right slope in a
    /// cell. With linear interpolation the third is that of the rise from left to
    /// right, and there is no fourth.
    fn weights(&mut self, coordinate: Coordinate, order: u8, rules: Rules) -> usize {
        let key = (coordinate, order, rules);
        if let Some(known) = self.grids.orders.get(&key) {
            return *known;
        }
        let cell = self.cell(coordinate);
        let x = coordinate.1;
        let (zero, one) = (self.constant(0.0), self.constant(1.0));
        let straight = !rules.smooth && !rules.hold;
        // The slope of a line that goes on outside is the same everywhere.
        let t = if straight && order > 0 { cell.free } else { cell.part };
        // Weights that do not depend on the position still must not hide that it is
        // none.
        let nothing = if order == 0 || rules.smooth && order < 3 {
            zero
        } else {
            let product = self.cursor.ins().fmul(zero, t);
            self.cursor.ins().fadd(product, zero)
        };
        let basis = if rules.smooth { CUBIC } else { LINEAR };
        let mut own = basis.map(|own| self.polynomial(own, order, cell.per, (t, nothing)));
        for slope in own.iter_mut().skip(2).filter(|slope| **slope != zero) {
            *slope = self.cursor.ins().fmul(*slope, cell.width);
        }
        let mut choose = |k: usize, condition: Value, other: Value| {
            own[k] = self.cursor.ins().select(condition, other, own[k]);
        };
        // With the limited position, the weights of an order of zero are already
        // right outside, apart from what continues with a slope.
        if order > 0 && !straight {
            for k in 0..if rules.smooth { 4 } else { 3 } {
                choose(k, cell.below, zero);
                choose(k, cell.above, zero);
            }
        }
        if !rules.hold && rules.smooth && order == 1 {
            choose(2, cell.below, one);
            choose(3, cell.above, one);
        }
        if !rules.hold && order == 0 {
            let under = self.cursor.ins().fsub(x, cell.low);
            let over = self.cursor.ins().fsub(x, cell.high);
            if rules.smooth {
                own[2] = self.cursor.ins().select(cell.below, under, own[2]);
                own[3] = self.cursor.ins().select(cell.above, over, own[3]);
            } else {
                let over = self.cursor.ins().fmul(over, cell.per);
                own[2] = self.cursor.ins().select(cell.below, cell.free, own[2]);
                own[2] = self.cursor.ins().select(cell.above, over, own[2]);
            }
        }
        self.grids.weights.push(own);
        self.grids.orders.insert(key, self.grids.weights.len() - 1);
        self.grids.weights.len() - 1
    }

    /// The value or a derivative of a table on a grid, for which [`is_native`]
    /// holds.
    pub(crate) fn lookup(&mut self, table: u32, partial: Partial, point: &[Value]) -> Value {
        if partial.0[point.len()..].iter().any(|order| *order > 0) {
            return self.constant(0.0);
        }
        let data = self.table(table);
        let (rules, strides) = (rules(data), strides(data));
        let coordinates: Vec<Coordinate> =
            point.iter().enumerate().map(|(axis, x)| (self.axis(table, axis), *x)).collect();
        let mut place = [None; MAX_AXES];
        for (place, coordinate) in place.iter_mut().zip(&coordinates) {
            *place = Some(self.cell(*coordinate).offset);
        }
        let corner = if let Some(known) = self.grids.corners.get(&(table, place)) {
            *known
        } else {
            let mut corner = self.address(data.nodes().unwrap_or_default());
            for (offset, stride) in place.into_iter().flatten().zip(&strides) {
                let offset = self.cursor.ins().imul_imm_s(offset, *stride);
                corner = self.cursor.ins().iadd(corner, offset);
            }
            self.grids.corners.insert((table, place), corner);
            corner
        };
        let weights = coordinates.iter().zip(partial.0);
        let weights = weights.map(|(x, order)| self.weights(*x, order, rules)).collect();
        // `is_native` has checked that the table is not too large.
        let strides = strides.iter().map(|s| i32::try_from(*s).unwrap_or(0)).collect();
        self.along(&Lookup { rules, corner, weights, strides }, 0, 0)
    }

    /// Interpolates along an axis and all after it, from the last to the first.
    /// `at` is the position of a number relative to the first corner.
    fn along(&mut self, lookup: &Lookup, axis: usize, at: i32) -> Value {
        let Some(weights) = lookup.weights.get(axis) else {
            return self.corner_number(lookup.corner, at);
        };
        let key = (lookup.corner, lookup.weights[axis..].to_vec(), at);
        if let Some(known) = self.grids.parts.get(&key) {
            return *known;
        }
        let weights = self.grids.weights[*weights];
        let mut sum = None;
        let mut ends =
            [0, lookup.strides[axis]].map(|step| self.along(lookup, axis + 1, at + step)).to_vec();
        if lookup.rules.smooth {
            let kind = 1 << axis;
            let slopes = [kind, kind + lookup.strides[axis]];
            ends.extend(slopes.map(|step| self.along(lookup, axis + 1, at + step)));
        } else {
            ends.push(self.cursor.ins().fsub(ends[1], ends[0]));
        }
        for (weight, end) in weights.into_iter().zip(ends) {
            let term = self.cursor.ins().fmul(weight, end);
            sum = Some(match sum {
                None => term,
                Some(sum) => self.cursor.ins().fadd(sum, term),
            });
        }
        let sum = sum.expect("there are at least two ends");
        self.grids.parts.insert(key, sum);
        sum
    }

    fn corner_number(&mut self, corner: Value, at: i32) -> Value {
        let key = (corner, Vec::new(), at);
        if let Some(known) = self.grids.parts.get(&key) {
            return *known;
        }
        let number = self.number_at(corner, at);
        self.grids.parts.insert(key, number);
        number
    }

    /// Whether a point lies within the data, as a truth.
    pub(crate) fn inside(&mut self, table: u32, point: &[Value]) -> Value {
        let mut all = self.cursor.ins().iconst(I8, 1);
        for (axis, x) in point.iter().enumerate() {
            let (low, high) = self.table(table).range(axis);
            let slack = RANGE_SLACK * (high - low);
            let limits = [
                (FloatCC::GreaterThanOrEqual, low - slack),
                (FloatCC::LessThanOrEqual, high + slack),
            ];
            for (condition, limit) in limits {
                let limit = self.constant(limit);
                let fine = self.cursor.ins().fcmp(condition, *x, limit);
                all = self.cursor.ins().band(all, fine);
            }
        }
        all
    }
}
