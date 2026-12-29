//! Moorings that hold a body by its place alone: as matrices near a position of
//! rest, and as tables of forces over the distance from an anchor.
//!
//! Lines that move by themselves are in [`lines`](crate::lines).

use std::array::from_fn;

use rustscape_ir::Diagnostic;

use crate::kept::{HAS_ROOM, miss};
use crate::layout::Layout;
use crate::math::{Frame, Matrix, Scalar, Spatial, Vector, dot, times, times_transposed};
use crate::mechanism::{BodyId, Mechanism, invalid};
use crate::water::{Water, Wet, is_mass, seat_of};
use crate::world::{Moving, carrier};

/// A mooring near a position of rest: a constant force, and forces that grow with
/// the distance from there and with the speed.
///
/// All matrices are along the axes of the position of rest, which stay where they
/// are, and hold for a point on the body. With the shift `d` of that point, the
/// force on it is `force - k_dd*d - k_dt*t` and the moment about it, where it is now,
/// `moment - k_td*d - k_tt*t`. The three numbers `t` are the sine of the angle by
/// which the body has turned times the axis of that turn; for small turns these are
/// the usual angles. All these forces come from an energy, for motions of any size.
///
/// A program that computes moorings, or `Holding` in `rustscape-waves`, gives such
/// a matrix. It must be that of the mooring alone, without the weight and the lift
/// of the body.
#[derive(Debug, Clone, PartialEq)]
pub struct Mooring {
    pub(crate) seat: (BodyId, Frame),
    stiffness: Vec<Vec<f64>>,
    damping: Vec<Vec<f64>>,
    force: [f64; 6],
    rest: Frame,
    symmetric: bool,
}

/// Beyond this sine of its tilt or its heading, a body gets a warning.
const TURNED: f64 = 0.5;

impl Mooring {
    /// A mooring from the six rows of its stiffness in N/m, N and N*m, for a frame
    /// on a body: the point that it holds, and its axes. The body rests where this
    /// frame is that of the ground, unless [`resting_at`](Self::resting_at) says
    /// another place.
    #[must_use]
    pub fn new(body: BodyId, frame: Frame, stiffness: Vec<Vec<f64>>) -> Self {
        Self {
            seat: (body, frame),
            stiffness,
            damping: vec![vec![0.0; 6]; 6],
            force: [0.0; 6],
            rest: Frame::identity(),
            symmetric: false,
        }
    }

    /// Where the frame is at rest, seen from the ground. All matrices and forces
    /// are along its axes.
    #[must_use]
    pub fn resting_at(mut self, rest: Frame) -> Self {
        self.rest = rest;
        self
    }

    /// The force in N and the moment in N*m at rest, along the axes of rest.
    #[must_use]
    pub fn pulling(mut self, force: Vector, moment: Vector) -> Self {
        self.force = from_fn(|k| if k < 3 { force[k] } else { moment[k - 3] });
        self
    }

    /// The forces against a velocity and an angular velocity along the axes of
    /// rest, as six rows in SI units. They must not give out energy.
    #[must_use]
    pub fn damped(mut self, damping: Vec<Vec<f64>>) -> Self {
        self.damping = damping;
        self
    }

    /// Takes the mean of both sides of the diagonal of the stiffness. Otherwise a
    /// matrix that is not symmetric is a mistake, because its forces have no
    /// energy.
    #[must_use]
    pub fn made_symmetric(mut self) -> Self {
        self.symmetric = true;
        self
    }

    #[expect(clippy::many_single_char_names, reason = "they are rows and columns")]
    fn act<T: Scalar>(
        &self,
        (place, own): (&Frame<T>, &Moving<T>),
        keep: &mut dyn FnMut(T) -> T,
    ) -> Held<T> {
        let seen = self.rest.inverse().lift().then(place);
        let r = seen.rotation.map(|row| row.map(&mut *keep));
        let half = T::from(0.5);
        let turn = [(2, 1), (0, 2), (1, 0)]
            .map(|(i, k)| half.clone() * (r[i][k].clone() - r[k][i].clone()));
        let [x, y, z] = seen.position;
        let [a, b, c] = turn;
        let moved = [x, y, z, a, b, c].map(&mut *keep);
        let row = |m: &[Vec<f64>], turned: bool, i: usize, by: &[T; 6]| {
            let entry = |k: usize| match (turned, self.symmetric) {
                (true, true) => f64::midpoint(m[i][k], m[k][i]),
                _ => m[i][k],
            };
            (0..6).fold(T::from(0.0), |sum, k| sum + T::from(entry(k)) * by[k].clone())
        };
        let pull: [T; 6] = from_fn(|i| keep(row(&self.stiffness, true, i, &moved)));
        let energy = (0..6).fold(T::from(0.0), |sum, k| {
            let force = half.clone() * pull[k].clone() - T::from(self.force[k]);
            sum + force * moved[k].clone()
        });
        let push: [T; 6] = from_fn(|k| T::from(self.force[k]) - pull[k].clone());
        // The three numbers of the turn change by `(tr(r) - r) w / 2`.
        let trace = r[0][0].clone() + r[1][1].clone() + r[2][2].clone();
        let turning: Vector<T> = from_fn(|k| push[3 + k].clone());
        let back = times_transposed(&r, &turning);
        let turning: Vector<T> = from_fn(|k| {
            keep(half.clone() * (trace.clone() * turning[k].clone() - back[k].clone()))
        });
        let mut load = Spatial { angular: turning, linear: from_fn(|k| push[k].clone()) };
        let mut taken = T::from(0.0);
        if self.is_damped() {
            let inward = |v: &Vector<T>| {
                times_transposed(&self.rest.rotation.map(|row| row.map(T::from)), v)
            };
            let (shift, spin) = (inward(&own.at(&place.position)), inward(&own.speed.angular));
            let speed: [T; 6] =
                from_fn(|k| keep(if k < 3 { shift[k].clone() } else { spin[k - 3].clone() }));
            let brake: [T; 6] = from_fn(|i| keep(row(&self.damping, false, i, &speed)));
            let pairs = brake.iter().zip(&speed);
            taken = pairs.fold(taken, |sum, (f, v)| sum + f.clone() * v.clone());
            load = load.minus(&Spatial {
                angular: from_fn(|k| brake[3 + k].clone()),
                linear: from_fn(|k| brake[k].clone()),
            });
        }
        let outward: Matrix<T> = self.rest.rotation.map(|row| row.map(T::from));
        let (force, moment) = (times(&outward, &load.linear), times(&outward, &load.angular));
        let mut load = own.load(&place.position, &force);
        let more = times_transposed(&own.pose.rotation, &moment);
        load.angular = crate::math::add(&load.angular, &more);
        let turned = dot(&turn_of(&moved), &turn_of(&moved)) - T::from(TURNED * TURNED);
        Held { load, energy, taken, beyond: Some(turned) }
    }

    fn is_damped(&self) -> bool {
        self.damping.iter().flatten().any(|x| *x != 0.0)
    }

    fn problem(&self) -> Option<&'static str> {
        let whole = |m: &[Vec<f64>]| m.len() == 6 && m.iter().all(|row| row.len() == 6);
        if !(whole(&self.stiffness) && whole(&self.damping)) {
            return Some("needs six rows of six numbers for each matrix");
        }
        let numbers = self.stiffness.iter().chain(&self.damping).flatten().chain(&self.force);
        if !(numbers.into_iter().all(|x| x.is_finite()) && self.rest.is_finite()) {
            return Some("has a number that is not finite");
        }
        let mean = (0..6).map(|i| {
            let one = |k: usize| f64::midpoint(self.damping[i][k], self.damping[k][i]);
            (0..6).map(one).collect::<Vec<f64>>()
        });
        let mean: Vec<Vec<f64>> = mean.collect();
        let parts: [f64; 6] = from_fn(|k| mean[k][k].abs());
        (!is_mass(mean, &parts)).then_some(
            "has a damping that gives out energy for some motion; the forces are those against \
             the motion",
        )
    }
}

fn turn_of<T: Clone>(moved: &[T; 6]) -> Vector<T> {
    from_fn(|k| moved[3 + k].clone())
}

/// The largest number of points in a table.
const MOST: usize = 2000;

/// How much the work around a cell of a table may differ from zero, as a part of
/// the work along its edges.
const OPEN: f64 = 0.05;

/// A mooring line as a table of its force on a body over the distance from its
/// anchor.
///
/// The force has a part along the level, towards the anchor, and one downwards. At
/// the points of the table they are the given ones, and between them they follow
/// from a smooth energy, so that the line gives back all that it takes. Beyond the
/// table the forces stay as they are at its edge, and a run warns.
///
/// The line has no mass and no drag here. That is right for slow motions.
#[derive(Debug, Clone, PartialEq)]
pub struct MooringTable {
    pub(crate) seat: (BodyId, Frame),
    anchor: Vector,
    distances: Vec<f64>,
    heights: Vec<f64>,
    level: Vec<f64>,
    down: Vec<f64>,
}

/// The energy at a point of a table, and its derivatives by the distance, by the
/// height and by both.
pub(crate) type Corner = [f64; 4];

impl MooringTable {
    /// A line from an anchor on the ground to a point of a body, with the force
    /// towards the anchor in N for each level distance in m.
    #[must_use]
    pub fn new(
        (body, point): (BodyId, Vector),
        anchor: Vector,
        distances: &[f64],
        level: &[f64],
    ) -> Self {
        Self {
            seat: (body, Frame::at(point)),
            anchor,
            distances: distances.to_vec(),
            heights: Vec::new(),
            level: level.to_vec(),
            down: Vec::new(),
        }
    }

    /// Lets the forces depend on the height of the point above the anchor too. The
    /// level forces then have one row for each height, one after the other, and so
    /// have the forces downwards.
    #[must_use]
    pub fn over_heights(mut self, heights: &[f64], down: &[f64]) -> Self {
        (self.heights, self.down) = (heights.to_vec(), down.to_vec());
        self
    }

    fn problem(&self) -> Option<String> {
        let (columns, rows) = (self.distances.len(), self.heights.len().max(1));
        let rises = |list: &[f64]| list.windows(2).all(|own| own[0] < own[1]);
        let numbers = self.distances.iter().chain(&self.heights).chain(&self.level);
        let numbers = numbers.chain(&self.down).chain(&self.anchor);
        if !numbers.into_iter().all(|x| x.is_finite()) {
            return Some("has a number that is not finite".into());
        }
        if columns < 2 || self.heights.len() == 1 || columns * rows > MOST {
            return Some(format!(
                "needs at least two distances, two heights or none, and at most {MOST} points"
            ));
        }
        if !(rises(&self.distances) && rises(&self.heights)) || self.distances[0] < 0.0 {
            return Some(
                "needs distances from zero on, and heights, that rise from one to the next".into(),
            );
        }
        let wanted = columns * rows;
        let below = if self.heights.is_empty() { 0 } else { wanted };
        if self.level.len() != wanted || self.down.len() != below {
            return Some(format!(
                "needs {wanted} level forces and {below} forces downwards, and has {} and {}",
                self.level.len(),
                self.down.len()
            ));
        }
        let (k, open) = self.gap();
        (open > OPEN).then(|| {
            format!(
                "has forces without an energy: around the cell from the distance {} m and the \
                 height {} m, the line would give or take {:.0} % of the work along the edges",
                crate::short(self.distances[k % columns]),
                crate::short(self.heights[k / columns]),
                100.0 * open
            )
        })
    }

    /// The work from each point to the next one along the distance, and along the
    /// height.
    fn works(&self) -> [Vec<f64>; 2] {
        let (columns, rows) = (self.distances.len(), self.heights.len());
        let along = self.level.chunks(columns).flat_map(|row| works(&self.distances, row));
        let mut across = vec![0.0; columns * rows.saturating_sub(1)];
        for k in 0..if rows > 1 { columns } else { 0 } {
            let list: Vec<f64> = (0..rows).map(|i| self.down[i * columns + k]).collect();
            for (i, own) in works(&self.heights, &list).into_iter().enumerate() {
                across[i * columns + k] = own;
            }
        }
        [along.collect(), across]
    }

    /// The cell whose forces fit an energy least, by its first corner, and the
    /// part of the work that is left after going around it.
    fn gap(&self) -> (usize, f64) {
        let [along, across] = self.works();
        let columns = self.distances.len();
        let mut worst = (0, 0.0);
        // Cells with hardly any work in them say nothing.
        let all = along.iter().chain(&across).fold(0.0_f64, |most, own| most.max(own.abs()));
        for i in 0..self.heights.len().saturating_sub(1) {
            for k in 0..columns - 1 {
                let level = [along[i * (columns - 1) + k], along[(i + 1) * (columns - 1) + k]];
                let upright = [across[i * columns + k], across[i * columns + k + 1]];
                let open = (level[0] + upright[1] - level[1] - upright[0]).abs();
                let sum: f64 = level.iter().chain(&upright).map(|own| own.abs()).sum();
                let part = open / (sum + 1e-3 * all);
                if part > worst.1 {
                    worst = (i * columns + k, part);
                }
            }
        }
        worst
    }

    /// The energy at all points with its derivatives.
    pub(crate) fn corners(&self) -> Vec<Corner> {
        let (columns, rows) = (self.distances.len(), self.heights.len().max(1));
        let [along, across] = self.works();
        let mut energy = vec![0.0; columns * rows];
        for i in 0..rows {
            for k in 0..columns {
                // The mean of two ways that begin at the first point.
                let row = |i: usize| along[i * (columns - 1)..][..k].iter().sum::<f64>();
                let column = |k: usize| (0..i).map(|n| across[n * columns + k]).sum::<f64>();
                energy[i * columns + k] =
                    if rows > 1 { 0.5 * (row(0) + column(k) + column(0) + row(i)) } else { row(0) };
            }
        }
        let mut mixed = vec![0.0; columns * rows];
        if rows > 1 {
            for i in 0..rows {
                let list = &self.down[i * columns..][..columns];
                for (k, own) in slopes(&self.distances, list).into_iter().enumerate() {
                    mixed[i * columns + k] += 0.5 * own;
                }
            }
            for k in 0..columns {
                let list: Vec<f64> = (0..rows).map(|i| self.level[i * columns + k]).collect();
                for (i, own) in slopes(&self.heights, &list).into_iter().enumerate() {
                    mixed[i * columns + k] += 0.5 * own;
                }
            }
        }
        let down = |k: usize| self.down.get(k).copied().unwrap_or(0.0);
        (0..columns * rows).map(|k| [energy[k], self.level[k], down(k), mixed[k]]).collect()
    }

    fn act<T: Scalar>(
        &self,
        corners: &[Corner],
        (place, own): (&Frame<T>, &Moving<T>),
        keep: &mut dyn FnMut(T) -> T,
    ) -> Held<T> {
        let from: Vector<T> =
            from_fn(|k| keep(place.position[k].clone() - T::from(self.anchor[k])));
        let [x, y, z] = &from;
        // The direction is lost right above the anchor; this has no jump there.
        let square = x.clone() * x.clone() + y.clone() * y.clone() + T::from(1e-12);
        let far = keep(square.sqrt());
        let columns = self.distances.len();
        let level = Cell::new(&self.distances, &far, keep);
        let upright = (!self.heights.is_empty()).then(|| Cell::new(&self.heights, z, keep));
        // First along the level for both heights and both kinds of numbers, then
        // along the height.
        let mut rows = |lower: usize, by_height: bool| {
            let first = usize::from(by_height) * 2;
            let ends: [[T; 2]; 2] = from_fn(|end| {
                from_fn(|slope| {
                    let value =
                        |k: usize, i: usize| corners[(i + lower) * columns + k][first + slope];
                    keep(level.pick(end, &|k| {
                        upright.as_ref().map_or_else(
                            || T::from(value(k, 0)),
                            |own| own.pick(0, &|i| T::from(value(k, i))),
                        )
                    }))
                })
            });
            [false, true].map(|slope| keep(level.sum(&ends, slope)))
        };
        let (energy, pull, down);
        if let Some(upright) = &upright {
            let ends = [0, 1].map(|lower| [rows(lower, false), rows(lower, true)]);
            let whole =
                |slope: usize| ends.each_ref().map(|own| own.each_ref().map(|x| x[slope].clone()));
            energy = upright.sum(&whole(0), false);
            pull = keep(upright.sum(&whole(1), false));
            down = keep(upright.sum(&whole(0), true));
        } else {
            let [own, slope] = rows(0, false);
            (energy, pull, down) = (own, slope, T::from(0.0));
        }
        let part = keep(-(pull / far.clone()));
        let force = [part.clone() * x.clone(), part * y.clone(), -down];
        let load = own.load(&place.position, &force.map(&mut *keep));
        let end = |list: &[f64]| (list[0], list[list.len() - 1]);
        let (low, high) = end(&self.distances);
        // Closer to the anchor than zero there is nothing.
        let mut beyond = far.clone() - T::from(high);
        if low > 0.0 {
            beyond = beyond.max(T::from(low) - far);
        }
        if upright.is_some() {
            let (low, high) = end(&self.heights);
            beyond = beyond.max(z.clone() - T::from(high)).max(T::from(low) - z.clone());
        }
        Held { load, energy, taken: T::from(0.0), beyond: Some(beyond) }
    }
}

/// Slopes at points of a curve that neither rises nor falls more than its points
/// do: the harmonic mean of both sides, or zero at a corner. After F. N. Fritsch
/// and J. Butland, SIAM J. Sci. Stat. Comput. 5, 300 (1984).
#[expect(clippy::many_single_char_names, reason = "as in the paper")]
fn slopes(x: &[f64], y: &[f64]) -> Vec<f64> {
    let steps: Vec<f64> =
        x.windows(2).zip(y.windows(2)).map(|(x, y)| (y[1] - y[0]) / (x[1] - x[0])).collect();
    let one = |k: usize| {
        if k == 0 || k == steps.len() {
            return steps[k.saturating_sub(1)];
        }
        let (a, b) = (steps[k - 1], steps[k]);
        if a * b <= 0.0 {
            return 0.0;
        }
        let (h, g) = (x[k] - x[k - 1], x[k + 1] - x[k]);
        let (v, w) = (h + 2.0 * g, 2.0 * h + g);
        (v + w) / (v / a + w / b)
    };
    (0..x.len()).map(one).collect()
}

/// The integrals of a curve from each of its points to the next one.
fn works(x: &[f64], y: &[f64]) -> Vec<f64> {
    let slopes = slopes(x, y);
    let one = |k: usize| {
        let h = x[k + 1] - x[k];
        0.5 * h * (y[k] + y[k + 1]) + h * h / 12.0 * (slopes[k] - slopes[k + 1])
    };
    (0..x.len() - 1).map(one).collect()
}

/// Where a number is in a rising list.
struct Cell<T> {
    /// For each point but the first and the last, how far the number is beyond it.
    past: Vec<T>,
    width: T,
    /// The four polynomials of Hermite: for each end the one for the value and the
    /// one for the slope. Beyond the list they go on as straight lines.
    values: [[T; 2]; 2],
    /// Their slopes.
    slopes: [[T; 2]; 2],
}

impl<T: Scalar> Cell<T> {
    fn new(list: &[f64], x: &T, keep: &mut dyn FnMut(T) -> T) -> Self {
        let middle = &list[1..list.len() - 1];
        let past: Vec<T> = middle.iter().map(|own| keep(x.clone() - T::from(*own))).collect();
        let (zero, one) = (T::from(0.0), T::from(1.0));
        let mut own = Self {
            past,
            width: one.clone(),
            values: from_fn(|_| from_fn(|_| zero.clone())),
            slopes: from_fn(|_| from_fn(|_| zero.clone())),
        };
        let first = keep(own.pick(0, &|k| T::from(list[k])));
        own.width = keep(own.pick(0, &|k| T::from(list[k + 1] - list[k])));
        let way = keep((x.clone() - first) / own.width.clone());
        let within = way.clone().if_positive_quietly(way.clone(), zero);
        let ahead = keep((within.clone() - one.clone()).if_positive_quietly(one.clone(), within));
        let more = keep(way - ahead.clone());
        let n = |x: f64| T::from(x);
        let left = keep(one.clone() - ahead.clone());
        let both = keep(ahead.clone() * left.clone());
        let steep = keep(n(6.0) * both.clone() / own.width.clone());
        let ends = [
            keep(left.clone() * left.clone() * (one.clone() + n(2.0) * ahead.clone())),
            keep(ahead.clone() * ahead.clone() * (n(3.0) - n(2.0) * ahead.clone())),
        ];
        let inner = [
            keep(own.width.clone() * both.clone() * left.clone()),
            keep(-(own.width.clone() * both * ahead.clone())),
        ];
        let bend = [
            keep(left.clone() * (one - n(3.0) * ahead.clone())),
            keep(ahead.clone() * (n(3.0) * ahead - n(2.0))),
        ];
        let [start, end] = ends;
        let [rise, fall] = inner;
        let [leaving, arriving] = bend;
        own.slopes = [[-steep.clone(), leaving], [steep, arriving]];
        let excess = keep(more * own.width.clone());
        let on = |value: T, slope: &T| value + excess.clone() * slope.clone();
        own.values = [
            [on(start, &own.slopes[0][0]), on(rise, &own.slopes[0][1])],
            [on(end, &own.slopes[1][0]), on(fall, &own.slopes[1][1])],
        ];
        own.values = own.values.map(|pair| pair.map(&mut *keep));
        own
    }

    /// A number that belongs to a point of the list: the one before the place, or
    /// the one after it.
    fn pick(&self, end: usize, value: &dyn Fn(usize) -> T) -> T {
        self.search(0, self.past.len() + 1, &|k| value(k + end))
    }

    fn search(&self, first: usize, count: usize, value: &dyn Fn(usize) -> T) -> T {
        if count == 1 {
            return value(first);
        }
        let half = count / 2;
        let low = self.search(first, half, value);
        let high = self.search(first + half, count - half, value);
        self.past[first + half - 1].clone().if_positive_quietly(high, low)
    }

    /// The curve with a value and a slope at both ends, or how it rises.
    fn sum(&self, ends: &[[T; 2]; 2], slope: bool) -> T {
        let own = if slope { &self.slopes } else { &self.values };
        let pairs = own.iter().flatten().zip(ends.iter().flatten());
        pairs.fold(T::from(0.0), |sum, (a, b)| sum + a.clone() * b.clone())
    }
}

/// What a mooring does at a moment.
pub(crate) struct Held<T> {
    /// The force on the segment of the body, in its frame.
    pub load: Spatial<T>,
    pub energy: T,
    /// The power that its damping takes.
    pub taken: T,
    /// A number above zero when its law ends.
    pub beyond: Option<T>,
}

/// What a mooring does if `wet` is one, with the segment that it holds.
#[inline(never)]
pub(crate) fn held<T: Scalar>(
    wet: &Wet,
    layout: &Layout,
    moving: &[Option<Moving<T>>],
    keep: &mut dyn FnMut(T) -> T,
) -> Option<(usize, Held<T>)> {
    let seat = match &wet.water {
        Water::Mooring(own) => &own.seat,
        Water::Table(own) => &own.0.seat,
        _ => return None,
    };
    let seat = seat_of(layout, seat);
    let segment = seat.segment?;
    let own = carrier(moving, &seat);
    let place = own.pose.then(&seat.frame.lift());
    let found = match &wet.water {
        Water::Mooring(mooring) => mooring.act((&place, &own), keep),
        Water::Table(table) => table.0.act(&table.1, (&place, &own), keep),
        _ => return None,
    };
    Some((segment, found))
}

/// What to say when a body leaves the range of its mooring.
pub(crate) fn left(mechanism: &Mechanism, wet: &Wet) -> Option<String> {
    let name = |seat: &(BodyId, Frame)| &mechanism.bodies[seat.0.0].name;
    match &wet.water {
        Water::Mooring(own) => Some(format!(
            "`{}` has turned by more than 30 degrees from its rest; the matrices of `{}` are for \
             small motions",
            name(&own.seat),
            wet.name
        )),
        Water::Table(own) => Some(format!(
            "`{}` leaves the distances that the table of `{}` has; the forces stay as they are at \
             its edge",
            name(&own.0.seat),
            wet.name
        )),
        _ => None,
    }
}

impl Mechanism {
    /// Holds a body near a position of rest. The energy that this stores is in the
    /// results as `<name>.energy`, and the power that the damping takes as
    /// `<name>.power`.
    #[track_caller]
    pub fn mooring(&mut self, name: &str, mooring: Mooring) {
        let origin = self.here();
        if !HAS_ROOM {
            miss(&mut self.waters);
            return;
        }
        self.waters.push(Wet {
            name: name.into(),
            water: Water::Mooring(Box::new(mooring)),
            origin,
        });
    }

    /// Holds a body with a line whose force follows from a table. The energy that
    /// it stores is in the results as `<name>.energy`, and its power, which is
    /// always zero, as `<name>.power`.
    #[track_caller]
    pub fn mooring_table(&mut self, name: &str, table: MooringTable) {
        let origin = self.here();
        if !HAS_ROOM {
            miss(&mut self.waters);
            return;
        }
        let corners = if table.problem().is_none() { table.corners() } else { Vec::new() };
        let water = Water::Table(Box::new((table, corners)));
        self.waters.push(Wet { name: name.into(), water, origin });
    }

    /// What is wrong with the numbers of a mooring.
    pub(crate) fn check_mooring(&self, wet: &Wet, found: &mut Vec<Diagnostic>) {
        let text = match &wet.water {
            Water::Mooring(own) => own.problem().map(str::to_owned),
            Water::Table(own) => own.0.problem(),
            _ => None,
        };
        if let Some(text) = text {
            found.push(invalid(&format!("`{}` {text}", wet.name), &wet.origin));
        } else if let Water::Mooring(own) = &wet.water
            && !own.symmetric
        {
            found.extend(self.uneven(wet, std::slice::from_ref(&own.seat), &own.stiffness));
        }
        if matches!(&wet.water, Water::Table(_)) && !self.is_upright(&Frame::identity()) {
            let text = format!("the forces of `{}` are level and downwards", wet.name);
            found.push(invalid(&format!("{text}, so gravity must be along -z"), &wet.origin));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(
        distances: &[f64],
        heights: &[f64],
        own: impl Fn(f64, f64) -> [f64; 2],
    ) -> MooringTable {
        let all = || heights.iter().flat_map(|z| distances.iter().map(|x| own(*x, *z)));
        let level: Vec<f64> = all().map(|own| own[0]).collect();
        let down: Vec<f64> = all().map(|own| own[1]).collect();
        MooringTable::new((BodyId(1), [0.0; 3]), [0.0; 3], distances, &level)
            .over_heights(heights, &down)
    }

    /// The force at a place, and the energy.
    fn at(own: &MooringTable, place: Vector) -> (Vector, f64) {
        let moving = Moving { pose: Frame::at(place), speed: Spatial::zero() };
        let held = own.act(&own.corners(), (&Frame::at(place), &moving), &mut |x| x);
        (held.load.linear, held.energy)
    }

    #[test]
    fn a_table_has_its_forces_and_they_come_from_its_energy() {
        // Of the energy x^3 + x z^2 + 5 z.
        let law = |x: f64, z: f64| [3.0 * x * x + z * z, 2.0 * x * z + 5.0];
        let own = table(&[1.0, 1.5, 2.5, 3.0], &[-1.0, 0.0, 2.0], law);
        assert_eq!(own.problem(), None);
        let (force, _) = at(&own, [1.5, 2.0, 0.0]);
        let wanted = law(2.5, 0.0);
        for (own, wanted) in force.into_iter().zip([-0.6 * wanted[0], -0.8 * wanted[0], -wanted[1]])
        {
            assert!((own - wanted).abs() < 1e-9, "{own} {wanted}");
        }
        // Inside, at both edges and beyond them.
        for place in [[1.1, 0.9, 0.7], [0.3, 0.2, -3.0], [2.0, 5.0, 4.0], [1.5, 2.0, 0.0]] {
            let (force, _) = at(&own, place);
            for (axis, force) in force.into_iter().enumerate() {
                let h = 1e-5;
                let ends = [h, -h]
                    .map(|h| at(&own, from_fn(|k| place[k] + if k == axis { h } else { 0.0 })).1);
                let slope = (ends[0] - ends[1]) / (2.0 * h);
                assert!((force + slope).abs() < 1e-6 * (1.0 + slope.abs()), "{force} {slope}");
            }
        }
        // A finer table is closer to the law between its points.
        let error = |count: u32| {
            let list = |low: f64, high: f64| -> Vec<f64> {
                let step = (high - low) / f64::from(count);
                (0..=count).map(|k| low + step * f64::from(k)).collect()
            };
            let own = table(&list(1.0, 3.0), &list(-1.0, 2.0), law);
            let places = (0..50).map(|k| (1.0 + 0.04 * f64::from(k), 0.41));
            let off = places.map(|(x, z)| (at(&own, [x, 0.0, z]).0[0] + law(x, z)[0]).abs());
            off.fold(0.0, f64::max)
        };
        assert!(error(40) < 0.2 * error(10) && error(40) < 1e-2, "{} {}", error(10), error(40));
    }

    #[test]
    fn forces_without_an_energy_are_found() {
        let own = table(&[1.0, 2.0, 3.0], &[0.0, 1.0], |x, z| [x * z, -x * x]);
        assert!(own.problem().unwrap().contains("without an energy"));
    }
}
