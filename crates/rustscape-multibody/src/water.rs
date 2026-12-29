//! What water does to bodies that move in it, by linear theory.
//!
//! Three things are here: the water that a body has to accelerate along with
//! itself, the buoyancy near a position of rest, and the memory of the water,
//! which goes on moving after a body has disturbed it. Their matrices are those
//! that programs for potential flow give: six rows for each body, first the
//! forces along x, y and z and then the moments, and six columns for the
//! motions in the same order.
//!
//! The matrices are constant in a frame on the body and turn with it, but only
//! the added mass and the stiffness also tilt with it; see [`Memory`]. The added
//! mass is a part of the inertia. With `T = 1/2 sum V_i' A_ik V_k` for the
//! velocities `V` that the bodies see themselves, the equations of Kirchhoff
//! follow, `d/dt p_i + V_i x p_i = f_i` with `p_i = sum A_ik V_k`, which keep the
//! energy and the momentum of the whole. H. Lamb, *Hydrodynamics*, Cambridge
//! University Press (1932), chapter VI.

use std::array::from_fn;

use rustscape_ir::{Diagnostic, Origin};

use crate::layout::{Layout, Seat};
use crate::lines::{MooringLine, Tied};
use crate::math::{
    Frame, Matrix, Scalar, Spatial, Vector, add, column, constant, cross, dot, identity, product,
    scale, sub, times, times_transposed, transposed, unit,
};
use crate::mechanism::{BodyId, Mechanism, invalid};
use crate::mooring::{Corner, Mooring, MooringTable, held};
use crate::pressure::{Pressure, pushed};
use crate::sea::{Drag, Morison, Waves};
use crate::world::{Loads, Moving};

type Six = [f64; 6];

/// Two entries on both sides of the diagonal may differ by this part of their
/// size.
const EVEN: f64 = 1e-9;

/// The largest slope of a vertical axis, which leaves room for angles that are
/// written with few digits.
const UPRIGHT: f64 = 1e-6;

/// The names of the six motions of a floating body.
const MOTIONS: [&str; 6] = ["surge", "sway", "heave", "roll", "pitch", "yaw"];

/// The mass of water that bodies have to accelerate, as a matrix with six rows
/// and columns for each of them. It can also couple bodies.
///
/// ```
/// use rustscape_multibody::{AddedMass, BodyId, Frame, Joint, MassProperties, Mechanism};
///
/// let mut m = Mechanism::new("bubble");
/// let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
/// m.joint("free", BodyId::GROUND, ball, Joint::free());
/// // A ball in an ideal fluid moves half of the water that it displaces.
/// let mut matrix = vec![vec![0.0; 6]; 6];
/// for k in 0..3 {
///     matrix[k][k] = 2.0;
/// }
/// m.added_mass("water", AddedMass::new(&[(ball, Frame::identity())], matrix));
/// let own = m.assemble().map_err(|mut errors| errors.remove(0))?;
/// // The water has no weight here, so it falls with a third of g.
/// let fall = own.forward_dynamics(&own.start(), &[0.0; 6])?;
/// assert!((fall[2] + 9.80665 / 3.0).abs() < 1e-14);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct AddedMass {
    seats: Vec<(BodyId, Frame)>,
    matrix: Vec<Vec<f64>>,
    symmetric: bool,
}

impl AddedMass {
    /// An added mass from its rows in kg, kg*m and kg*m^2. Each body comes with
    /// the frame on it in which its part of the matrix is constant and about
    /// whose origin moments are taken.
    #[must_use]
    pub fn new(seats: &[(BodyId, Frame)], matrix: Vec<Vec<f64>>) -> Self {
        Self { seats: seats.to_vec(), matrix, symmetric: false }
    }

    /// Takes the mean of both sides of the diagonal. Otherwise a matrix that is
    /// not symmetric is a mistake, because no body of water has one.
    #[must_use]
    pub fn made_symmetric(mut self) -> Self {
        self.symmetric = true;
        self
    }
}

/// The buoyancy of a body near a position of rest: a constant lift, and forces
/// that grow with the distance from there.
///
/// With the place `d` along the axes of the position of rest, and `u` as the
/// upward direction of rest that the body sees, the distance is `d.x`, `d.y`,
/// `d.z`, `u.y`, `-u.x` and the heading. For small motions these are the usual
/// six. The tilt is seen by the body, so that the part of the matrix for heave,
/// roll and pitch turns with it about the vertical. Shifts to the side are along
/// the axes of rest. The forces always come from an energy.
///
/// Gravity pulls at the body by itself, wherever its centre of mass is. Programs
/// for potential flow count the moment of the weight in the stiffness against
/// roll and pitch. Their matrix is therefore right for a frame whose origin is
/// the centre of mass. For another one, add the weight times the height of the
/// centre of mass above it to both.
#[derive(Debug, Clone, PartialEq)]
pub struct Buoyancy {
    pub(crate) seat: (BodyId, Frame),
    matrix: Vec<Vec<f64>>,
    pub(crate) rest: Frame,
    lift: f64,
    symmetric: bool,
    size: Option<f64>,
}

/// From these parts of its size on, a motion gets a warning. The law of a
/// sphere that floats half under water is wrong by 5 % at the first one: the
/// force differs by the part `(z/r)^2/3` at the height `z`.
const FAR: [(f64, &str); 3] = [(0.2, "a fifth of "), (0.5, "half "), (1.0, "")];

impl Buoyancy {
    /// Buoyancy from the six rows of its stiffness in N/m, N and N*m, for a
    /// frame on a body that rests at the origin of the ground.
    #[must_use]
    pub fn new(body: BodyId, frame: Frame, stiffness: Vec<Vec<f64>>) -> Self {
        let rest = Frame::identity();
        Self {
            seat: (body, frame),
            matrix: stiffness,
            rest,
            lift: 0.0,
            symmetric: false,
            size: None,
        }
    }

    /// Where the frame is at rest, seen from the ground. Its axis z has to point
    /// upwards, against gravity.
    #[must_use]
    pub fn resting_at(mut self, rest: Frame) -> Self {
        self.rest = rest;
        self
    }

    /// The force in N at rest, upwards at the origin of the frame. For a body
    /// that floats by itself it is its weight.
    #[must_use]
    pub fn lifting(mut self, force: f64) -> Self {
        self.lift = force;
        self
    }

    /// Sets the size of the body in metres, against which its motions have to be
    /// small. A run warns when the body moves by more than a fifth of it. Without
    /// this, the smallest extent of its shapes counts, if it has any, and a body
    /// without both gets no warning.
    #[must_use]
    pub fn of_size(mut self, size: f64) -> Self {
        self.size = Some(size);
        self
    }

    /// Whether it carries the body, and does not only say where that rests.
    pub(crate) fn floats(&self) -> bool {
        let rows = self.matrix.iter().skip(2).take(3);
        self.lift != 0.0 || rows.flat_map(|row| row.iter().skip(2).take(3)).any(|x| *x != 0.0)
    }

    /// The size that its motions are compared with.
    fn extent(&self, mechanism: &Mechanism) -> Option<f64> {
        let looks = mechanism.bodies[self.seat.0.0].looks.iter();
        let largest = |own: f64, next: f64| own.max(next);
        self.size.or_else(|| looks.filter_map(|(own, _)| own.shape.thinnest()).reduce(largest))
    }

    /// For each limit a number that is above zero when the body is beyond it, and
    /// what to say then. A tilt counts by the way of a point that is half the size
    /// away.
    pub(crate) fn limits<T: Scalar>(
        &self,
        mechanism: &Mechanism,
        place: &Frame<T>,
    ) -> Vec<(T, String)> {
        let Some(size) = self.extent(mechanism).filter(|own| *own > 0.0) else {
            return Vec::new();
        };
        let ([x, y, z, roll, pitch, _], _) = self.moved(place);
        let square = |own: [T; 3]| dot(&own, &own);
        let turned = square([roll, pitch, T::from(0.0)]) * T::from(0.25 * size * size);
        let way = square([x, y, z]) + turned;
        let name = &mechanism.bodies[self.seat.0.0].name;
        let one = |(part, words): (f64, &str)| {
            let text = format!(
                "`{name}` moves by more than {words}its size of {} m away from its rest; the \
                 linear theory of its forces in the water is only for motions that are small \
                 against the body",
                crate::short(size)
            );
            let limit = part * size;
            (way.clone() - T::from(limit * limit), text)
        };
        FAR.into_iter().map(one).collect()
    }

    /// Takes the mean of both sides of the diagonal. Otherwise a matrix that is
    /// not symmetric is a mistake, because its forces have no energy.
    #[must_use]
    pub fn made_symmetric(mut self) -> Self {
        self.symmetric = true;
        self
    }

    /// The distances from rest, and the frame on the body as rest sees it.
    #[inline(never)]
    fn moved<T: Scalar>(&self, place: &Frame<T>) -> ([T; 6], Frame<T>) {
        let seen = self.rest.inverse().lift().then(place);
        let up = &seen.rotation[2];
        // Without a stiffness against turning, the heading is not needed.
        let heading = if self.matrix.iter().any(|row| row[5] != 0.0) {
            seen.rotation[1][0].clone().atan2(seen.rotation[0][0].clone())
        } else {
            T::from(0.0)
        };
        let [x, y, z] = seen.position.clone();
        ([x, y, z, up[1].clone(), -up[0].clone(), heading], seen)
    }

    /// The forces for the distances, and the energy.
    #[inline(never)]
    fn stretched<T: Scalar>(&self, moved: &[T; 6]) -> ([T; 6], T) {
        let forces: [T; 6] = from_fn(|i| weighted(&self.matrix[i], moved));
        let pairs = forces.iter().zip(moved);
        let work = pairs.fold(T::from(0.0), |sum, (f, x)| sum + f.clone() * x.clone());
        let energy = T::from(0.5) * work - T::from(self.lift) * moved[2].clone();
        (forces, energy)
    }

    /// The energy that it stores, which is zero at rest.
    pub(crate) fn energy<T: Scalar>(&self, place: &Frame<T>) -> T {
        self.stretched(&self.moved(place).0).1
    }

    /// The force on the body in its frame.
    #[inline(never)]
    fn load<T: Scalar>(&self, place: &Frame<T>, keep: &mut dyn FnMut(T) -> T) -> Spatial<T> {
        let (moved, seen) = self.moved(place);
        let moved = moved.map(&mut *keep);
        let forces = self.stretched(&moved).0.map(&mut *keep);
        let [x, y, z, roll, pitch, yaw] = forces.map(|own| -own);
        let force = [x, y, z + T::from(self.lift)];
        // How fast the distances grow while the body turns: `u' = u x w`.
        let up = &seen.rotation[2];
        let axis = |k: usize| constant::<T>(from_fn(|i| f64::from(u8::from(i == k))));
        let mut moment = scale(&cross(&axis(1), up), &roll);
        moment = sub(&moment, &scale(&cross(&axis(0), up), &pitch));
        if self.matrix.iter().any(|row| row[5] != 0.0) {
            let ahead = [&seen.rotation[0][0], &seen.rotation[1][0]].map(Clone::clone);
            let square = ahead[0].clone() * ahead[0].clone() + ahead[1].clone() * ahead[1].clone();
            let aside = [-ahead[1].clone(), ahead[0].clone(), T::from(0.0)];
            let aside = times_transposed(&seen.rotation, &aside);
            let turn = cross(&axis(0), &aside);
            moment = add(&moment, &scale(&turn, &(yaw / square)));
        }
        Spatial { angular: moment, linear: times_transposed(&seen.rotation, &force) }
    }
}

/// The memory of the water: forces that follow from earlier motions, given as a
/// linear system with states of its own.
///
/// With the velocities `v` of all its bodies, six for each, the states follow
/// `x' = a x + b v`, and the force on the bodies is `-(c x + d v)`. The states
/// begin at zero, for water at rest.
///
/// Velocities and forces are those at the origin of a frame on each body, whose
/// axis z points upwards when the body rests. Their axes are those of this frame
/// put upright, so they do not tilt with the body. The waves that a body made do
/// not tilt with it either, and neither do the forces of [`Waves`] and the lift.
///
/// If [`Waves`] push one of the bodies, the axes keep the heading of rest, for
/// which the forces of the waves are given. Otherwise they turn with the heading of
/// the body. If they turned or tilted while the forces of the waves do not, a body
/// that heaves and pitches in waves, or that sways and yaws, would be pushed to one
/// side without end, by a force that is no part of the linear theory.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    seats: Vec<(BodyId, Frame)>,
    a: Vec<Vec<f64>>,
    b: Vec<Vec<f64>>,
    c: Vec<Vec<f64>>,
    d: Vec<Vec<f64>>,
}

impl Memory {
    /// A memory from the rows of its four matrices in SI units. For `n` bodies
    /// and `m` states these are `m` by `m`, `m` by `6 n`, `6 n` by `m` and `6 n`
    /// by `6 n`.
    ///
    /// The matrices are not checked for being passive. What the memory takes is
    /// in the results as `<name>.power`.
    #[must_use]
    pub fn new(
        seats: &[(BodyId, Frame)],
        a: Vec<Vec<f64>>,
        b: Vec<Vec<f64>>,
        c: Vec<Vec<f64>>,
        d: Vec<Vec<f64>>,
    ) -> Self {
        Self { seats: seats.to_vec(), a, b, c, d }
    }

    /// How many states it has.
    #[must_use]
    pub fn states(&self) -> usize {
        self.a.len()
    }

    /// The axes of its bodies at rest, seen from the ground, if they are kept
    /// because waves push one of the bodies. `resting` is where a segment rests.
    pub(crate) fn kept(
        &self,
        (mechanism, layout): (&Mechanism, &Layout),
        resting: &dyn Fn(usize) -> Frame,
    ) -> Vec<Matrix> {
        let is_pushed = |seat: &(BodyId, Frame)| {
            mechanism.sea().is_some_and(|(_, waves)| pushed(layout, waves, seat.0).is_some())
        };
        if !self.seats.iter().any(is_pushed) {
            return Vec::new();
        }
        let level = level(&mechanism.gravity);
        let one = |own: &(BodyId, Frame)| {
            let Seat { segment, frame } = seat_of(layout, own);
            let pose = segment.map_or_else(Frame::identity, resting).rotation;
            product(&pose, &untilted(&level, &pose, &frame.rotation, &mut |x| x))
        };
        self.seats.iter().map(one).collect()
    }

    /// What it does at a moment. `kept` are its axes if they do not turn.
    #[inline(never)]
    pub(crate) fn act<T: Scalar>(
        &self,
        (mechanism, layout, kept): (&Mechanism, &Layout, &[Matrix]),
        (speeds, moving): (&[Spatial<T>], &[Option<Moving<T>>]),
        states: &[T],
        keep: &mut dyn FnMut(T) -> T,
    ) -> Remembered<T> {
        let level = level(&mechanism.gravity);
        let mut upright = |(n, own): (usize, &(BodyId, Frame))| {
            let Seat { segment, frame } = seat_of(layout, own);
            let pose = segment.and_then(|k| moving[k].as_ref()).map(|own| &own.pose.rotation);
            let rotation = match (pose, kept.get(n)) {
                (Some(pose), Some(axes)) => {
                    let axes = axes.map(|row| row.map(T::from));
                    product(&transposed(pose), &axes).map(|row| row.map(&mut *keep))
                }
                (Some(pose), None) => untilted(&level, pose, &frame.rotation, keep),
                (None, _) => frame.lift().rotation,
            };
            (segment, Frame { rotation, ..frame.lift() })
        };
        let seats: Vec<_> = self.seats.iter().enumerate().map(&mut upright).collect();
        let mut rates: Vec<T> = Vec::new();
        for (segment, frame) in &seats {
            let own = segment.map_or_else(Spatial::zero, |k| frame.motion_inward(&speeds[k]));
            rates.extend(own.linear.into_iter().chain(own.angular).map(&mut *keep));
        }
        let sum = |(states_by, rates_by): (&Vec<f64>, &Vec<f64>)| {
            weighted(states_by, states) + weighted(rates_by, &rates)
        };
        let changes = self.a.iter().zip(&self.b).map(sum).collect();
        let forces: Vec<T> = self.c.iter().zip(&self.d).map(sum).map(&mut *keep).collect();
        let pairs = forces.iter().zip(&rates);
        let power = pairs.fold(T::from(0.0), |sum, (f, v)| sum + f.clone() * v.clone());
        let mut loads = Vec::new();
        for ((segment, frame), own) in seats.iter().zip(forces.as_chunks::<6>().0) {
            let Some(segment) = segment else { continue };
            let [x, y, z, roll, pitch, yaw] = own.clone().map(|own| -own);
            let load = Spatial { angular: [roll, pitch, yaw], linear: [x, y, z] };
            loads.push((*segment, frame.force_outward(&load)));
        }
        Remembered { loads, changes, power }
    }
}

/// Axes of which the third one points upwards, against gravity. They are those of
/// the ground where gravity is along `-z`, and where there is none.
fn level(gravity: &Vector) -> Matrix {
    let Some(up) = unit(&gravity.map(|x| -x)) else { return identity() };
    if up == [0.0, 0.0, 1.0] {
        return identity();
    }
    // Any level direction will do.
    let least = (0..3).fold(0, |best, k| if up[k].abs() < up[best].abs() { k } else { best });
    let aside = cross(&up, &from_fn(|k| f64::from(u8::from(k == least))));
    let x = unit(&aside).unwrap_or([1.0, 0.0, 0.0]);
    let y = cross(&up, &x);
    from_fn(|i| [x[i], y[i], up[i]])
}

/// Below this, a body has turned over, and its heading is lost.
const OVER: f64 = 1e-6;

/// The axes of a frame on a segment without its tilt, as the segment sees them:
/// of the turn from level axes to the frame only the part about the vertical is
/// left. `pose` turns the segment, and `own` the frame on it.
#[inline(never)]
fn untilted<T: Scalar>(
    level: &Matrix,
    pose: &Matrix<T>,
    own: &Matrix,
    keep: &mut dyn FnMut(T) -> T,
) -> Matrix<T> {
    // The rotation of the segment as the level axes see it.
    let level = level.map(|row| row.map(T::from));
    let seen = product(&transposed(&level), pose);
    let frame = product(&seen, &own.map(|row| row.map(T::from)));
    // A tilt about a level axis does not change the direction of these two.
    let cosine = frame[0][0].clone() + frame[1][1].clone();
    let sine = frame[1][0].clone() - frame[0][1].clone();
    let whole = keep(T::from(1.0) + frame[2][2].clone());
    let over = T::from(OVER);
    let whole = keep((whole.clone() - over.clone()).if_positive_quietly(whole, over));
    let (cosine, sine) = (keep(cosine / whole.clone()), keep(sine / whole));
    let (zero, one) = (T::from(0.0), T::from(1.0));
    let heading = [
        [cosine.clone(), -sine.clone(), zero.clone()],
        [sine, cosine, zero.clone()],
        [zero.clone(), zero, one],
    ];
    product(&transposed(&seen), &heading).map(|row| row.map(&mut *keep))
}

/// A memory whose frame does not point upwards where its body rests.
pub(crate) fn tilted(
    mechanism: &Mechanism,
    layout: &Layout,
    poses: &[Frame],
) -> Option<Diagnostic> {
    let up = level(&mechanism.gravity);
    mechanism.memories().find_map(|(wet, own)| {
        let (body, _) = own.seats.iter().find(|seat| {
            let Seat { segment: Some(segment), frame } = seat_of(layout, seat) else {
                return false;
            };
            let (pose, least) = match resting(mechanism, layout, segment) {
                Some(rest) => (rest, 1.0 - 1e-6),
                // It may start with a tilt.
                None => (poses[segment], 0.0),
            };
            let axis = pose.then(&frame).rotation;
            dot(&column(&axis, 2), &column(&up, 2)) <= least
        })?;
        let text = format!(
            "the axis z of `{}` does not point upwards when `{}` is at rest",
            wet.name, mechanism.bodies[body.0].name
        );
        let help = "its axes stay level while the body tilts; if the body has other axes, turn the \
            frame on the body";
        Some(invalid(&text, &wet.origin).help(help))
    })
}

/// Where a segment rests, if the buoyancy of a body says it.
pub(crate) fn resting(mechanism: &Mechanism, layout: &Layout, segment: usize) -> Option<Frame> {
    mechanism.waters.iter().find_map(|own| match &own.water {
        Water::Buoyancy(own) => {
            let seat = seat_of(layout, &own.seat);
            (seat.segment == Some(segment)).then(|| own.rest.then(&seat.frame.inverse()))
        }
        _ => None,
    })
}

/// What a memory does at a moment.
pub(crate) struct Remembered<T> {
    pub loads: Loads<T>,
    /// How fast its states change.
    pub changes: Vec<T>,
    /// The power that it takes from the bodies.
    pub power: T,
}

#[derive(Debug, Clone)]
pub(crate) enum Water {
    Mass(AddedMass),
    Buoyancy(Buoyancy),
    Memory(Memory),
    Waves(Waves),
    Drag(Drag),
    Morison(Box<Morison>),
    Pressure(Box<Pressure>),
    Mooring(Box<Mooring>),
    /// A table with its energy.
    Table(Box<(MooringTable, Vec<Corner>)>),
    Line(Box<MooringLine>),
    Knot(Box<Tied>),
}

impl Water {
    /// The added mass that it has, if any.
    fn mass(&self) -> Option<&AddedMass> {
        match self {
            Self::Mass(own) => Some(own),
            Self::Morison(own) => Some(&own.mass),
            Self::Line(own) => Some(&own.mass),
            Self::Knot(own) => Some(&own.mass),
            _ => None,
        }
    }
}

/// Something in the water, with its name.
#[derive(Debug, Clone)]
pub(crate) struct Wet {
    pub name: String,
    pub water: Water,
    pub origin: Origin,
}

#[inline(never)]
fn weighted<T: Scalar>(row: &[f64], values: &[T]) -> T {
    let pairs = row.iter().zip(values);
    pairs.fold(T::from(0.0), |sum, (a, x)| sum + T::from(*a) * x.clone())
}

/// Where a frame on a body is on its segment.
pub(crate) fn seat_of(layout: &Layout, (body, frame): &(BodyId, Frame)) -> Seat {
    let Seat { segment, frame: own } = layout.seats[body.0];
    Seat { segment, frame: own.then(frame) }
}

/// The mass of water that the motion of one segment gives to another one, as a
/// matrix with turns before shifts.
#[derive(Debug, Clone)]
pub(crate) struct Carried {
    pub row: usize,
    pub column: usize,
    matrix: [Six; 6],
}

impl Carried {
    fn times<T: Scalar>(&self, motion: &Spatial<T>) -> Spatial<T> {
        let motion = motion.angular.iter().chain(&motion.linear).cloned();
        let motion: Vec<T> = motion.collect();
        let part = |first: usize| from_fn(|i| weighted(&self.matrix[first + i], &motion));
        Spatial { angular: part(0), linear: part(3) }
    }

    pub fn matrix(&self) -> &[Six; 6] {
        &self.matrix
    }
}

/// The matrix `x' m y` for motions of two segments, where `m` belongs to frames
/// on them and has shifts before turns.
#[inline(never)]
fn brought(m: impl Fn(usize, usize) -> f64, row: &Frame, column: &Frame) -> [Six; 6] {
    let unit = |k: usize| Spatial::from_array(from_fn(|i| f64::from(u8::from(i == k))));
    let seen = |frame: &Frame, k: usize| -> Six {
        let Spatial { angular, linear } = frame.motion_inward(&unit(k));
        from_fn(|i| if i < 3 { linear[i] } else { angular[i - 3] })
    };
    let rows: [Six; 6] = from_fn(|k| seen(row, k));
    let columns: [Six; 6] = from_fn(|k| seen(column, k));
    from_fn(|i| {
        from_fn(|k| {
            let one = |a: usize| (0..6).map(|b| m(a, b) * columns[k][b]).sum::<f64>();
            (0..6).filter(|a| rows[i][*a] != 0.0).map(|a| rows[i][a] * one(a)).sum()
        })
    })
}

/// The added masses of a mechanism by segments, and for each segment with some
/// the names of its bodies. Seats must be known already.
#[inline(never)]
pub(crate) fn carried(mechanism: &Mechanism, layout: &Layout) -> Vec<Carried> {
    let mut found: Vec<Carried> = Vec::new();
    for wet in &mechanism.waters {
        let Some(own) = wet.water.mass() else { continue };
        let seats: Vec<Seat> = own.seats.iter().map(|seat| seat_of(layout, seat)).collect();
        for (i, first) in seats.iter().enumerate() {
            for (k, second) in seats.iter().enumerate() {
                let (Some(row), Some(column)) = (first.segment, second.segment) else { continue };
                let mean = |a: usize, b: usize| {
                    let (a, b) = (6 * i + a, 6 * k + b);
                    f64::midpoint(own.matrix[a][b], own.matrix[b][a])
                };
                let matrix = brought(mean, &first.frame, &second.frame);
                if matrix.iter().flatten().all(|x| *x == 0.0) {
                    continue;
                }
                match found.iter_mut().find(|own| (own.row, own.column) == (row, column)) {
                    Some(own) => {
                        let entries = own.matrix.iter_mut().flatten();
                        entries.zip(matrix.iter().flatten()).for_each(|(sum, x)| *sum += x);
                    }
                    None => found.push(Carried { row, column, matrix }),
                }
            }
        }
    }
    // Rounding must not make one side differ from the other.
    let other = found.clone();
    for own in &mut found {
        let turned = other.iter().find(|b| (b.row, b.column) == (own.column, own.row));
        for (i, row) in own.matrix.iter_mut().enumerate() {
            for (k, x) in row.iter_mut().enumerate() {
                *x = f64::midpoint(*x, turned.map_or(0.0, |b| b.matrix[k][i]));
            }
        }
    }
    found
}

impl Layout {
    /// The momentum of the water at a segment for the motions of all of them, or
    /// the force for accelerations.
    #[inline(never)]
    pub fn water<T: Scalar>(&self, segment: usize, motions: &[Spatial<T>]) -> Option<Spatial<T>> {
        let own = self.carried.iter().filter(|own| own.row == segment);
        own.map(|own| own.times(&motions[own.column])).reduce(|sum, more| sum.plus(&more))
    }

    /// The momentum of a segment with its water.
    pub fn momentum<T: Scalar>(&self, segment: usize, motions: &[Spatial<T>]) -> Spatial<T> {
        let own = self.segments[segment].inertia.times(&motions[segment]);
        match self.water(segment, motions) {
            Some(water) => own.plus(&water),
            None => own,
        }
    }

    /// Whether the water couples segments with each other.
    pub fn is_coupled(&self) -> bool {
        self.carried.iter().any(|own| own.row != own.column)
    }

    /// The largest mass in kg that water adds to a shift.
    pub fn water_mass(&self) -> f64 {
        let own = self.carried.iter().filter(|own| own.row == own.column);
        let largest = own.map(|own| (3..6).fold(0.0_f64, |most, k| most.max(own.matrix[k][k])));
        largest.sum()
    }
}

/// Which of the masses, with that of the bodies, is below zero for some motion.
#[inline(never)]
pub(crate) fn negative(mechanism: &Mechanism, layout: &Layout) -> Option<Diagnostic> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for own in &layout.carried {
        let (mut joined, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut groups)
            .into_iter()
            .partition(|group| group.contains(&own.row) || group.contains(&own.column));
        let mut all = joined.drain(..).flatten().collect::<Vec<usize>>();
        all.extend([own.row, own.column]);
        all.sort_unstable();
        all.dedup();
        groups = rest;
        groups.push(all);
    }
    let bad = groups.into_iter().find(|group| {
        let size = 6 * group.len();
        let (mut sum, mut parts) = (vec![vec![0.0; size]; size], vec![0.0; size]);
        let mut put = |(i, k): (usize, usize), matrix: &[Six; 6]| {
            for (a, row) in matrix.iter().enumerate() {
                for (b, x) in row.iter().enumerate() {
                    sum[6 * i + a][6 * k + b] += x;
                }
                if i == k {
                    parts[6 * i + a] += row[a].abs();
                }
            }
        };
        let place = |segment: usize| group.binary_search(&segment).unwrap_or_default();
        for (k, segment) in group.iter().enumerate() {
            put((k, k), &layout.segments[*segment].inertia.matrix());
        }
        for own in layout.carried.iter().filter(|own| group.contains(&own.row)) {
            put((place(own.row), place(own.column)), &own.matrix);
        }
        !is_mass(sum, &parts)
    })?;
    let is_wet = |own: &&Wet| own.water.mass().is_some();
    let mut names: Vec<String> = Vec::new();
    let mut error = Diagnostic::error("negative-mass", "");
    for wet in mechanism.waters.iter().filter(is_wet) {
        let Some(own) = wet.water.mass() else { continue };
        let here = |(body, _): &&(BodyId, Frame)| {
            layout.seats[body.0].segment.is_some_and(|own| bad.contains(&own))
        };
        let mut any = false;
        for (body, _) in own.seats.iter().filter(here) {
            any = true;
            let name = format!("`{}`", mechanism.bodies[body.0].name);
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if any {
            error = error.at(&wet.origin, "adds this water");
        }
    }
    error.message = format!(
        "the mass of {} together with that of the water is below zero for some motion",
        names.join(" and ")
    );
    Some(error.help(
        "an added mass may have entries below zero, but the sum with the body may not; this \
         counts for all motions, also those that joints prevent, so give the body a mass and an \
         inertia, or leave out rows and columns that are not needed",
    ))
}

/// Whether a symmetric matrix has no motion with an energy below zero. `parts`
/// has the sizes of what was added up in its diagonal.
#[inline(never)]
pub(crate) fn is_mass(mut m: Vec<Vec<f64>>, parts: &[f64]) -> bool {
    const ROUNDING: f64 = 1e-11;
    // Relative to the diagonal, all motions have the same size.
    let sizes: Vec<f64> = parts.iter().map(|own| own.sqrt()).collect();
    for (i, row) in m.iter_mut().enumerate() {
        for (k, x) in row.iter_mut().enumerate() {
            let size = sizes[i] * sizes[k];
            if size > 0.0 {
                *x /= size;
            } else if *x != 0.0 {
                return false;
            }
        }
    }
    let mut open: Vec<usize> = (0..m.len()).collect();
    loop {
        let Some(best) = (0..open.len()).max_by(|a, b| {
            let own = |k: usize| m[open[k]][open[k]];
            own(*a).total_cmp(&own(*b))
        }) else {
            return true;
        };
        let k = open[best];
        let pivot = m[k][k];
        if pivot.is_nan() || open.iter().any(|i| m[*i][*i] < -ROUNDING) {
            return false;
        }
        if pivot <= ROUNDING {
            // What is left has no energy, so nothing may be coupled to it. The
            // square of an entry is at most the product of the diagonal ones.
            return open.iter().all(|i| open.iter().all(|n| m[*i][*n].abs() <= 3.0 * ROUNDING));
        }
        open.swap_remove(best);
        let row = m[k].clone();
        for i in &open {
            let factor = row[*i] / pivot;
            for n in &open {
                m[*i][*n] -= factor * row[*n];
            }
        }
    }
}

/// The segments whose places the water needs.
#[inline(never)]
pub(crate) fn wet_segments(mechanism: &Mechanism, layout: &Layout) -> Vec<usize> {
    let own = |body: BodyId| layout.seats[body.0].segment;
    let floating = mechanism.waters.iter().flat_map(|wet| match &wet.water {
        Water::Buoyancy(Buoyancy { seat, .. }) | Water::Drag(Drag { seat, .. }) => {
            [own(seat.0), None]
        }
        Water::Morison(piece) => [own(piece.seat.0), None],
        Water::Pressure(surface) => [own(surface.seat.0), None],
        Water::Mooring(mooring) => [own(mooring.seat.0), None],
        Water::Table(table) => [own(table.0.seat.0), None],
        Water::Line(line) => line.ends.map(|(body, _)| own(body)),
        Water::Knot(knot) => [own(knot.seat.0), None],
        _ => [None, None],
    });
    let floating = floating.flatten();
    let pushed = mechanism.sea().into_iter().flat_map(|(_, own)| &own.seats);
    let pushed = pushed.filter_map(|(body, _)| layout.seats[body.0].segment);
    let felt = mechanism.memories().flat_map(|(_, own)| &own.seats);
    let felt = felt.filter_map(|(body, _)| layout.seats[body.0].segment);
    let carried = layout.carried.iter().map(|own| own.row);
    carried.chain(floating).chain(pushed).chain(felt).collect()
}

/// The place of the frame of a buoyancy, seen from the ground.
pub(crate) fn afloat<T: Scalar>(
    own: &Buoyancy,
    layout: &Layout,
    pose: &dyn Fn(usize) -> Option<Frame<T>>,
) -> Frame<T> {
    let Seat { segment, frame } = seat_of(layout, &own.seat);
    let frame = frame.lift();
    segment.and_then(pose).map_or_else(|| frame.clone(), |outer| outer.then(&frame))
}

/// The forces of buoyancy, and those of moorings that follow from the place and the
/// speed of a body. The accelerations of segments leave out that of free
/// fall, by which gravity would also pull at the added mass; that is taken back
/// here.
#[inline(never)]
pub(crate) fn still<T: Scalar>(
    mechanism: &Mechanism,
    layout: &Layout,
    moving: &[Option<Moving<T>>],
    keep: &mut dyn FnMut(T) -> T,
) -> Loads<T> {
    let mut loads = Vec::new();
    let pose = |segment: usize| Some(moving[segment].as_ref()?.pose.clone());
    if !layout.carried.is_empty() && mechanism.gravity != [0.0; 3] {
        let gravity = constant::<T>(mechanism.gravity.map(|x| -x));
        let seen: Vec<Spatial<T>> = (0..layout.segments.len())
            .map(|segment| match pose(segment) {
                Some(pose) if layout.carried.iter().any(|own| own.column == segment) => {
                    let linear = times_transposed(&pose.rotation, &gravity).map(&mut *keep);
                    Spatial { linear, ..Spatial::zero() }
                }
                _ => Spatial::zero(),
            })
            .collect();
        let own = |k: usize| Some((k, layout.water(k, &seen)?));
        loads.extend((0..layout.segments.len()).filter_map(own));
    }
    for wet in &mechanism.waters {
        if let Some((segment, held)) = held(wet, layout, moving, keep) {
            loads.push((segment, held.load));
        }
        let Water::Buoyancy(own) = &wet.water else { continue };
        let Seat { segment: Some(segment), frame } = seat_of(layout, &own.seat) else { continue };
        let load = own.load(&afloat(own, layout, &pose), keep);
        loads.push((segment, frame.lift().force_outward(&load)));
    }
    loads
}

impl Mechanism {
    /// Lets bodies accelerate water along with them. This is a part of their
    /// inertia: it counts in all equations, in the kinetic energy and in the
    /// momentum, and gravity does not pull at it. Several added masses add up.
    ///
    /// The matrix turns with its bodies. The sum of the masses of its bodies and
    /// of the water must not be below zero for any motion.
    #[track_caller]
    pub fn added_mass(&mut self, name: &str, mass: AddedMass) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Mass(mass), origin });
    }

    /// Lets a body float. The energy that this stores is in the results as
    /// `<name>.energy`.
    #[track_caller]
    pub fn buoyancy(&mut self, name: &str, buoyancy: Buoyancy) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Buoyancy(buoyancy), origin });
    }

    /// Adds forces that follow from earlier motions of bodies. The states are in
    /// the results as `<name>.x1` and so on, and the power that this takes from
    /// the bodies as `<name>.power`.
    #[track_caller]
    pub fn memory(&mut self, name: &str, memory: Memory) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Memory(memory), origin });
    }

    /// All memories with their names and places.
    pub(crate) fn memories(&self) -> impl Iterator<Item = (&Wet, &Memory)> {
        self.waters.iter().filter_map(|own| match &own.water {
            Water::Memory(memory) => Some((own, memory)),
            _ => None,
        })
    }

    /// What is wrong with the numbers of the water.
    #[inline(never)]
    pub(crate) fn check_waters(&self, found: &mut Vec<Diagnostic>) {
        for wet in &self.waters {
            let Wet { name, water, origin } = wet;
            let seats = match water {
                Water::Mass(own) => &own.seats[..],
                Water::Buoyancy(own) => std::slice::from_ref(&own.seat),
                Water::Memory(own) => &own.seats[..],
                Water::Waves(own) => &own.seats[..],
                Water::Drag(Drag { seat, .. }) => std::slice::from_ref(seat),
                Water::Morison(own) => std::slice::from_ref(&own.seat),
                Water::Pressure(own) => std::slice::from_ref(&own.seat),
                Water::Mooring(own) => std::slice::from_ref(&own.seat),
                Water::Table(own) => std::slice::from_ref(&own.0.seat),
                Water::Knot(own) => std::slice::from_ref(&own.seat),
                Water::Line(own) => {
                    self.check_line_ends(own, wet, found);
                    self.check_line(wet, found);
                    continue;
                }
            };
            let before = found.len();
            // A sea can be there for slender pieces alone.
            if !(seats.is_empty() && matches!(water, Water::Waves(_))) {
                self.check_seats(wet, seats, found);
            }
            let size = 6 * seats.len();
            let mut table = |what: &str, own: &[Vec<f64>], rows: usize, columns: usize| {
                let fits = own.len() == rows && own.iter().all(|row| row.len() == columns);
                let text = if !fits {
                    format!("{what} of `{name}` needs {rows} rows of {columns} numbers")
                } else if own.iter().flatten().any(|x| !x.is_finite()) {
                    format!("{what} of `{name}` has a number that is not finite")
                } else {
                    return;
                };
                found.push(invalid(&text, origin));
            };
            let even = match water {
                Water::Waves(own) => {
                    self.check_sea(own, wet, found);
                    None
                }
                Water::Drag(_) | Water::Morison(_) => {
                    Self::check_drag(wet, found);
                    None
                }
                Water::Pressure(own) => {
                    self.check_pressure(own, wet, found);
                    None
                }
                Water::Mooring(_) | Water::Table(_) => {
                    self.check_mooring(wet, found);
                    None
                }
                Water::Knot(_) | Water::Line(_) => {
                    self.check_line(wet, found);
                    None
                }
                Water::Mass(own) => {
                    table("the matrix", &own.matrix, size, size);
                    (!own.symmetric).then_some(&own.matrix)
                }
                Water::Buoyancy(own) => {
                    table("the matrix", &own.matrix, size, size);
                    if !(own.rest.is_finite() && own.lift.is_finite()) {
                        let text = format!("the position of rest or the lift of `{name}`");
                        found.push(invalid(&format!("{text} is not finite"), origin));
                    } else if !self.is_upright(&own.rest) {
                        let text = format!("the axis z of `{name}` does not point upwards at rest");
                        let help = "at rest it may only be turned about the vertical; if the body \
                            has other axes, turn the frame on the body";
                        found.push(invalid(&text, origin).help(help));
                    }
                    if own.size.is_some_and(|size| !(size > 0.0 && size.is_finite())) {
                        found.push(invalid(
                            &format!("the size of `{name}` is not positive"),
                            origin,
                        ));
                    }
                    (!own.symmetric).then_some(&own.matrix)
                }
                Water::Memory(own) => {
                    let states = own.states();
                    table("the matrix a", &own.a, states, states);
                    table("the matrix b", &own.b, states, size);
                    table("the matrix c", &own.c, size, states);
                    table("the matrix d", &own.d, size, size);
                    None
                }
            };
            if found.len() == before
                && let Some(matrix) = even
            {
                found.extend(self.uneven(wet, seats, matrix));
            }
        }
    }

    /// The ends of a line may be at the ground, and both at one body.
    fn check_line_ends(&self, own: &MooringLine, wet: &Wet, found: &mut Vec<Diagnostic>) {
        for (body, point) in own.ends.iter().filter(|(body, _)| *body != BodyId::GROUND) {
            self.check_seats(wet, &[(*body, Frame::at(*point))], found);
        }
    }

    /// Whether the axis z of a frame points against gravity, if there is any.
    pub(crate) fn is_upright(&self, frame: &Frame) -> bool {
        let up = times_transposed(&frame.rotation, &self.gravity.map(|x| -x));
        up[0].abs().max(up[1].abs()) <= UPRIGHT * up[2] || self.gravity == [0.0; 3]
    }

    #[inline(never)]
    fn check_seats(&self, wet: &Wet, seats: &[(BodyId, Frame)], found: &mut Vec<Diagnostic>) {
        let Wet { name, origin, .. } = wet;
        if seats.is_empty() {
            found.push(invalid(&format!("`{name}` needs a body"), origin));
        }
        for (k, (body, frame)) in seats.iter().enumerate() {
            if body.0 >= self.bodies.len() {
                found.push(invalid("this body belongs to another mechanism", origin));
                continue;
            }
            if *body == BodyId::GROUND {
                let text = format!("`{name}` is for bodies that move, not for the ground");
                found.push(invalid(&text, origin));
            }
            if let Some((beam, _)) = self.plate(body.0) {
                let text = format!("`{name}` cannot act on the beam `{}`, which bends", beam.name);
                let help = "the matrices are those of rigid bodies; fix a body to the beam";
                found.push(invalid(&text, origin).help(help));
            }
            if seats[..k].iter().any(|(other, _)| other == body) {
                let text = format!("`{name}` has {} twice", self.called(body.0));
                found.push(invalid(&text, origin));
            }
            if !frame.is_finite() {
                found.push(invalid(&format!("the place of `{name}` is not finite"), origin));
            }
        }
    }

    /// The pair of entries that differs most from a symmetric matrix.
    #[inline(never)]
    pub(crate) fn uneven(
        &self,
        wet: &Wet,
        seats: &[(BodyId, Frame)],
        matrix: &[Vec<f64>],
    ) -> Option<Diagnostic> {
        let pairs = (0..matrix.len()).flat_map(|i| (0..i).map(move |k| (k, i)));
        let apart = |(i, k): (usize, usize)| {
            let (a, b) = (matrix[i][k], matrix[k][i]);
            // Next to large entries of these motions, a rounding error is nothing.
            let beside = 1e-4 * (matrix[i][i] * matrix[k][k]).abs().sqrt();
            let size = a.abs().max(b.abs()).max(beside);
            if size > 0.0 { (a - b).abs() / size } else { 0.0 }
        };
        let (i, k) = pairs.max_by(|a, b| apart(*a).total_cmp(&apart(*b)))?;
        if apart((i, k)) <= EVEN {
            return None;
        }
        let motion =
            |n: usize| format!("{} of `{}`", MOTIONS[n % 6], self.bodies[seats[n / 6].0.0].name);
        let text = format!(
            "the matrix of `{}` is not symmetric: between {} and {} it has {} and {}",
            wet.name,
            motion(i),
            motion(k),
            matrix[i][k],
            matrix[k][i]
        );
        let help = "check the order of the rows and the units; if it is only inexact, \
            `made_symmetric()`, or `symmetric = true` in a file, takes the mean";
        Some(invalid(&text, &wet.origin).help(help))
    }
}

/// The energy that the buoyancy of all bodies stores.
pub(crate) fn floating_energy(mechanism: &Mechanism, layout: &Layout, poses: &[Frame]) -> f64 {
    let own = mechanism.waters.iter().filter_map(|own| match &own.water {
        Water::Buoyancy(own) => Some(own.energy(&afloat(own, layout, &|k| Some(poses[k])))),
        _ => None,
    });
    own.sum()
}

/// The force of gravity's field on a mass: its height times its weight.
pub(crate) fn height<T: Scalar>(pose: &Frame<T>, centre: &Vector, gravity: &Vector) -> T {
    let centre = add(&pose.position, &times(&pose.rotation, &constant(*centre)));
    dot(&constant(*gravity), &centre)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_a_mass_is_below_zero() {
        let check = |m: [[f64; 2]; 2], parts: [f64; 2]| is_mass(m.map(Vec::from).to_vec(), &parts);
        assert!(check([[2.0, 1.0], [1.0, 2.0]], [2.0, 2.0]));
        // Without inertia in one motion, that is all right as long as nothing
        // is coupled to it.
        assert!(check([[2.0, 0.0], [0.0, 0.0]], [2.0, 0.0]));
        assert!(!check([[2.0, 1e-3], [1e-3, 0.0]], [2.0, 0.0]));
        assert!(!check([[1.0, 1.1], [1.1, 1.0]], [1.0, 1.0]));
        assert!(check([[1.0, 1.0], [1.0, 1.0]], [1.0, 1.0]));
        assert!(!check([[-1e-3, 0.0], [0.0, 1.0]], [5.0, 1.0]));
        assert!(!check([[f64::NAN, 0.0], [0.0, 1.0]], [5.0, 1.0]));
        // Sizes that differ much, as with kg and kg*m^2 of a large body.
        assert!(check([[1e9, 0.99e2], [0.99e2, 1e-5]], [1e9, 1e-5]));
        assert!(!check([[1e9, 1.01e2], [1.01e2, 1e-5]], [1e9, 1e-5]));
    }
}
