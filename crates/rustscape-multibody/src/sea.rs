//! Waves and currents, and how they push bodies.
//!
//! A mechanism has one [`Waves`]: a sea with its current, and the forces that it
//! has on bodies by linear theory. These come from programs for potential flow
//! as one amplitude and one angle for each wave. [`Drag`] and [`Morison`]
//! follow from the difference between the motion of a body and that of the
//! water.
//!
//! Linear theory applies the waves where a body rests. All angles between waves
//! are therefore numbers, and each wave needs one cosine and one sine at a time,
//! whatever the number of bodies and motions that use them.

use std::array::from_fn;

use rustscape_ir::Diagnostic;
use rustscape_waves::{Harmonic, Sea, wave_number};

use crate::assembled::Assembled;
use crate::kept::HAS_ROOM;
use crate::layout::Layout;
use crate::lines::Hung;
use crate::math::{
    Frame, Matrix, Scalar, Spatial, Vector, add, constant, cross, dot, length, scale, sub, times,
    times_transposed, unit, zero,
};
use crate::mechanism::{BodyId, Mechanism, invalid};
use crate::pressure::{Pressing, pushed, remaining};
use crate::water::{AddedMass, Memory, Water, Wet, resting, seat_of};
use crate::world::{Loads, Moving, carrier};

/// Below this speed in m/s, quadratic drag along a line passes smoothly through
/// zero.
const SLOW: f64 = 1e-6;

/// A wave whose speed at a place is less than this part of that of the whole sea at
/// the surface has no influence on a line there.
const LOST: f64 = 1e-4;

/// A sea with its current, and the forces of its waves on bodies.
///
/// Height and forces are sums of waves, and grow together from zero during the
/// soft start of the sea. The surface at rest is the plane `z = 0` of the
/// ground. A mechanism has at most one sea.
///
/// The forces are along the axes of the ground, also when the body has turned,
/// and act at a point of the body. Their angles are those for the place where
/// the body rests, so a body that drifts far still gets the waves of that place.
#[derive(Debug, Clone, PartialEq)]
pub struct Waves {
    pub(crate) sea: Sea,
    pub(crate) seats: Vec<(BodyId, Frame)>,
    /// For each body six rows with a part for the cosine and one for the sine of
    /// each wave.
    pub(crate) forces: Vec<[Vec<f64>; 2]>,
    /// Whether the forces had the waves of the sea.
    fits: bool,
    current: Vector,
    /// How the current changes with the depth.
    fading: Option<(f64, f64)>,
}

impl Waves {
    /// Waves that push nothing yet. [`Morison`] elements feel them.
    #[must_use]
    pub fn new(sea: &Sea) -> Self {
        Self {
            sea: sea.clone(),
            seats: Vec::new(),
            forces: Vec::new(),
            fits: true,
            current: [0.0; 3],
            fading: None,
        }
    }

    /// Lets the waves push bodies at points on them. For each body there are six
    /// lists: the forces along x, y and z and the moments about these axes, each
    /// with one part for each wave of the sea, as `Sea::force` gives them.
    #[must_use]
    pub fn pushing(mut self, seats: &[(BodyId, Vector)], forces: &[Vec<Harmonic>]) -> Self {
        self.seats = seats.iter().map(|(body, point)| (*body, Frame::at(*point))).collect();
        let same = |own: &Vec<Harmonic>| {
            own.len() == self.sea.waves.len()
                && own.iter().zip(&self.sea.waves).all(|(a, b)| a.frequency == b.frequency)
        };
        self.fits = forces.len() == 6 * seats.len() && forces.iter().all(same);
        let parts = |own: &Vec<Harmonic>| {
            let part = |own: &Harmonic| {
                let (sine, cosine) = libm::sincos(own.phase);
                (own.amplitude * cosine, -own.amplitude * sine)
            };
            let (cosines, sines) = own.iter().map(part).unzip();
            [cosines, sines]
        };
        self.forces = forces.iter().map(parts).collect();
        self
    }

    /// Adds a steady current with its velocity in m/s at the surface. It moves
    /// [`Drag`] and [`Morison`] elements; the waves stay as they are.
    #[must_use]
    pub fn with_current(mut self, velocity: Vector) -> Self {
        self.current = velocity;
        self
    }

    /// Lets the current decrease with the depth: at the height `z` below the
    /// surface it has the part `(1 + z/depth)^power`, and none below that depth.
    /// The power 1/7 is usual for tides, and 1 for currents that wind makes.
    #[must_use]
    pub fn fading(mut self, depth: f64, power: f64) -> Self {
        self.fading = Some((depth, power));
        self
    }

    /// Whether there is a current.
    pub(crate) fn flows(&self) -> bool {
        self.current != [0.0; 3]
    }

    /// How the water moves at a place that may be above the surface. Waves of which
    /// hardly anything arrives there are left out, or all of them for `calm` water.
    pub(crate) fn passing(&self, [x, y, z]: Vector, calm: bool) -> Stream {
        let mut own = self.stream([x, y, z.clamp(-self.sea.depth, 0.0)]);
        let above: f64 = self.sea.waves.iter().map(|own| own.amplitude * own.frequency).sum();
        for k in 0..self.sea.waves.len() {
            let parts = own.speeds.iter().flatten();
            let most = parts.fold(0.0_f64, |most, own| most.max(own[k].abs()));
            if calm || most < LOST * above {
                let all = own.speeds.iter_mut().chain(&mut own.changes);
                all.flatten().for_each(|own| own[k] = 0.0);
            }
        }
        own
    }

    /// How the water moves at a place.
    fn stream(&self, [x, y, z]: Vector) -> Stream {
        let Sea { depth, gravity, .. } = self.sea;
        let mut own = Stream::default();
        for wave in &self.sea.waves {
            let number = wave_number(wave.frequency, depth, gravity);
            let (sine, cosine) = libm::sincos(wave.direction);
            // The ratios of hyperbolic functions, without large numbers.
            let (down, up) = (libm::exp(number * z), libm::exp(-number * (z + 2.0 * depth)));
            let whole = 1.0 - libm::exp(-2.0 * number * depth);
            let speed = wave.amplitude * wave.frequency / whole;
            let (level, upright) = (speed * (down + up), speed * (down - up));
            let (late, early) = libm::sincos(wave.phase - number * (x * cosine + y * sine));
            let parts = [
                [level * cosine * early, -level * cosine * late],
                [level * sine * early, -level * sine * late],
                [-upright * late, -upright * early],
            ];
            for (axis, [with_cosine, with_sine]) in parts.into_iter().enumerate() {
                own.speeds[axis][0].push(with_cosine);
                own.speeds[axis][1].push(with_sine);
                own.changes[axis][0].push(wave.frequency * with_sine);
                own.changes[axis][1].push(-wave.frequency * with_cosine);
            }
        }
        let part = match self.fading {
            None => 1.0,
            Some((depth, power)) => {
                let left = 1.0 + z / depth;
                if left > 0.0 { libm::pow(left, power) } else { 0.0 }
            }
        };
        own.current = self.current.map(|x| x * part);
        own
    }
}

/// Two parts of a sum of waves: those with the cosines and those with the sines.
pub(crate) type Parts = [Vec<f64>; 2];

/// What is known of the water before a run for one item: how it moves at the place
/// where that rests, and more for some.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stream {
    speeds: [Parts; 3],
    changes: [Parts; 3],
    current: Vector,
    /// The forces of [`Waves`] that no [`Pressure`](crate::Pressure) has.
    forces: Vec<Parts>,
    /// The surface of a [`Pressure`](crate::Pressure).
    pressing: Option<Box<Pressing>>,
    /// The axes of a [`Memory`] if they stay as they are at rest.
    kept: Vec<Matrix>,
    /// What is known of a mooring line.
    pub(crate) hung: Option<Box<Hung>>,
}

impl Stream {
    /// The speed of the water, and its acceleration if there are waves.
    pub(crate) fn water<T: Scalar>(
        &self,
        swell: Option<&Swell<T>>,
        keep: &mut dyn FnMut(T) -> T,
    ) -> (Vector<T>, Option<Vector<T>>) {
        let current = constant(self.current);
        let moves = self.speeds.iter().flatten().flatten().any(|own| *own != 0.0);
        match swell.filter(|_| moves) {
            Some(swell) => {
                let speed = add(&current, &swell.vector(&self.speeds, keep));
                (speed, Some(swell.vector(&self.changes, keep)))
            }
            None => (current, None),
        }
    }

    pub(crate) fn current(&self) -> Vector {
        self.current
    }
}

/// Damping of a body by the water that its speed causes, with one part that
/// grows with the speed and one that grows with its square.
///
/// With the six velocities `v` of a frame on the body, less the current, the
/// force is `-(linear*v + quadratic*(v*abs(v)))`. The waves do not count here,
/// because their forces contain the motion of the water already; [`Morison`]
/// elements have the speed against the waves.
#[derive(Debug, Clone, PartialEq)]
pub struct Drag {
    pub(crate) seat: (BodyId, Frame),
    pub(crate) linear: Vec<Vec<f64>>,
    pub(crate) quadratic: Vec<Vec<f64>>,
}

impl Drag {
    /// Drag from two matrices with six rows and columns, for forces and moments
    /// in SI units along the axes of a frame on a body.
    #[must_use]
    pub fn new(
        body: BodyId,
        frame: Frame,
        linear: Vec<Vec<f64>>,
        quadratic: Vec<Vec<f64>>,
    ) -> Self {
        Self { seat: (body, frame), linear, quadratic }
    }
}

/// A piece of a slender body, whose forces follow from the motion of the water
/// at its place. J. R. Morison and others, *Petroleum Transactions* 189, 149
/// (1950).
///
/// With the speed `u` and the acceleration `a` of the water and the velocity `v`
/// of the piece, each split into a part along the axis of the piece and one
/// across it, the force of each part is
/// `drag*(u - v)*abs(u - v) + (displaced + added)*a - added*dv/dt`. The last
/// term is a part of the inertia of the body. Unlike [`AddedMass`], it has no
/// products of velocities. The speed of the water is that of the
/// waves and the current where the piece rests; products of its speed and its
/// slope are left out, as in the linear theory of the waves.
#[derive(Debug, Clone, PartialEq)]
pub struct Morison {
    pub(crate) seat: (BodyId, Frame),
    axis: Vector,
    drag: [f64; 2],
    displaced: f64,
    added: [f64; 2],
    /// The mass that moves with it.
    pub(crate) mass: AddedMass,
}

impl Morison {
    /// A piece at a point of a body, with the direction of its axis. It has no
    /// forces yet.
    #[must_use]
    pub fn new(body: BodyId, point: Vector, axis: Vector) -> Self {
        let seat = (body, Frame::at(point));
        let own = Self {
            seat,
            axis,
            drag: [0.0; 2],
            displaced: 0.0,
            added: [0.0; 2],
            mass: AddedMass::new(&[], Vec::new()),
        };
        own.with_inertia(0.0, 0.0, 0.0)
    }

    /// Sets the drag along the axis and across it in kg/m. It is half the density
    /// times the coefficient of drag times the area that faces this direction.
    #[must_use]
    pub fn with_drag(mut self, along: f64, across: f64) -> Self {
        self.drag = [along, across];
        self
    }

    /// Sets the mass of the water that it displaces, which counts for the
    /// acceleration of the water only and not as a lift, and the masses of water that
    /// it takes along when it moves along its axis and across it, in kg. These
    /// are the first times the coefficients of added mass.
    #[must_use]
    pub fn with_inertia(mut self, displaced: f64, along: f64, across: f64) -> Self {
        (self.displaced, self.added) = (displaced, [along, across]);
        let n = unit(&self.axis).unwrap_or_default();
        let entry = |i: usize, k: usize| {
            let same = if i == k { across } else { 0.0 };
            if i < 3 && k < 3 { same + (along - across) * n[i] * n[k] } else { 0.0 }
        };
        let matrix = (0..6).map(|i| (0..6).map(|k| entry(i, k)).collect()).collect();
        self.mass = AddedMass::new(&[self.seat], matrix);
        self
    }
}

/// What the water does at a moment through one item.
pub(crate) struct Felt<'a, T> {
    pub wet: &'a Wet,
    pub loads: Loads<T>,
    /// The power that it takes from the bodies.
    pub taken: T,
    /// What appears in results: a name, whether it is a force, and the value.
    pub seen: Vec<(String, Seen, T)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    Height,
    Force,
    Moment,
    Power,
}

/// The cosine and the sine of each wave at a time, and how far the sea has
/// grown.
pub(crate) struct Swell<T> {
    turns: Vec<[T; 2]>,
    grown: T,
}

impl<T: Scalar> Swell<T> {
    pub fn new(sea: &Sea, time: &T, keep: &mut dyn FnMut(T) -> T) -> Self {
        let turn = |own: &rustscape_waves::Wave| {
            let angle = keep(T::from(own.frequency) * time.clone());
            [keep(angle.clone().cos()), keep(angle.sin())]
        };
        let turns = sea.waves.iter().map(turn).collect();
        let length = sea.soft_start;
        let grown = if length > 0.0 {
            let pace = T::from(std::f64::consts::PI / length);
            let growing = T::from(0.5) - T::from(0.5) * (pace * time.clone()).cos();
            (T::from(length) - time.clone()).if_positive(growing, T::from(1.0))
        } else {
            T::from(1.0)
        };
        Self { turns, grown: keep(grown) }
    }

    /// The sum of all waves with their parts. Its tree is shallow, so that long
    /// sums do no harm.
    pub fn sum(&self, [cosines, sines]: &Parts) -> T {
        fn total<T: Scalar>(list: &[([f64; 2], &[T; 2])]) -> T {
            match list {
                [] => T::from(0.0),
                [([a, b], [c, s])] => T::from(*a) * c.clone() + T::from(*b) * s.clone(),
                _ => {
                    let (left, right) = list.split_at(list.len() / 2);
                    total(left) + total(right)
                }
            }
        }
        let pairs = cosines.iter().zip(sines).map(|(a, b)| [*a, *b]).zip(&self.turns);
        total(&pairs.collect::<Vec<_>>()) * self.grown.clone()
    }

    fn vector(&self, parts: &[Parts; 3], keep: &mut dyn FnMut(T) -> T) -> Vector<T> {
        from_fn(|axis| keep(self.sum(&parts[axis])))
    }
}

/// A value times its size, which has no jump in its slope at zero.
fn squared<T: Scalar>(x: T) -> T {
    let square = x.clone() * x.clone();
    x.if_positive_quietly(square.clone(), -square)
}

impl Waves {
    fn push<'a, T: Scalar>(
        &self,
        (mechanism, layout, wet): (&Mechanism, &Layout, &'a Wet),
        moving: &[Option<Moving<T>>],
        (forces, swell): (&[Parts], &Swell<T>),
        keep: &mut dyn FnMut(T) -> T,
    ) -> Felt<'a, T> {
        let parts = self.sea.waves.iter().map(|own| {
            let (sine, cosine) = libm::sincos(own.phase);
            (own.amplitude * cosine, -own.amplitude * sine)
        });
        let (cosines, sines) = parts.unzip();
        let mut seen = vec![("surface".to_owned(), Seen::Height, swell.sum(&[cosines, sines]))];
        let (mut loads, mut given) = (Vec::new(), T::from(0.0));
        for ((body, frame), rows) in self.seats.iter().zip(forces.as_chunks::<6>().0) {
            let six: [T; 6] = from_fn(|k| keep(swell.sum(&rows[k])));
            let name = &mechanism.bodies[body.0].name;
            for (k, value) in six.iter().enumerate() {
                let (letter, what) = if k < 3 { ("f", Seen::Force) } else { ("t", Seen::Moment) };
                seen.push((
                    format!("{name}.{letter}{}", ["x", "y", "z"][k % 3]),
                    what,
                    value.clone(),
                ));
            }
            let [x, y, z, roll, pitch, yaw] = six;
            let (force, moment) = ([x, y, z], [roll, pitch, yaw]);
            let seat = seat_of(layout, &(*body, *frame));
            let Some(segment) = seat.segment else { continue };
            let own = carrier(moving, &seat);
            let place = own.pose.point(&constant(seat.frame.position));
            let mut load = own.load(&place, &force);
            let turning = times_transposed(&own.pose.rotation, &moment);
            load.angular = add(&load.angular, &turning);
            loads.push((segment, load));
            given = given + dot(&force, &own.at(&place)) + dot(&moment, &own.speed.angular);
        }
        seen.push(("power".to_owned(), Seen::Power, given.clone()));
        Felt { wet, loads, taken: -given, seen }
    }
}

impl Drag {
    fn act<'a, T: Scalar>(
        &self,
        (layout, wet): (&Layout, &'a Wet),
        moving: &[Option<Moving<T>>],
        current: Vector,
        keep: &mut dyn FnMut(T) -> T,
    ) -> Felt<'a, T> {
        let seat = seat_of(layout, &self.seat);
        let own = carrier(moving, &seat);
        let frame = own.pose.then(&seat.frame.lift());
        let speed = own.at(&frame.position);
        let inward = |v: &Vector<T>| times_transposed(&frame.rotation, v);
        let (shift, turn) = (inward(&speed), inward(&own.speed.angular));
        let passing = inward(&sub(&speed, &constant(current)));
        let against: Vec<T> = passing.into_iter().chain(turn.clone()).map(&mut *keep).collect();
        let squares: Vec<T> = against.iter().map(|x| keep(squared(x.clone()))).collect();
        let force: [T; 6] = from_fn(|i| {
            let part = |row: &[f64], values: &[T]| {
                let pairs = row.iter().zip(values);
                pairs.fold(T::from(0.0), |sum, (a, x)| sum + T::from(*a) * x.clone())
            };
            keep(-(part(&self.linear[i], &against) + part(&self.quadratic[i], &squares)))
        });
        let [x, y, z, roll, pitch, yaw] = force;
        let load = Spatial { angular: [roll, pitch, yaw], linear: [x, y, z] };
        let taken = -(dot(&load.linear, &shift) + dot(&load.angular, &turn));
        let loads = seat.segment.map(|own| (own, seat.frame.lift().force_outward(&load)));
        let seen = vec![("power".to_owned(), Seen::Power, taken.clone())];
        Felt { wet, loads: loads.into_iter().collect(), taken, seen }
    }
}

impl Morison {
    fn act<'a, T: Scalar>(
        &self,
        (layout, wet): (&Layout, &'a Wet),
        moving: &[Option<Moving<T>>],
        (stream, swell): (&Stream, Option<&Swell<T>>),
        keep: &mut dyn FnMut(T) -> T,
    ) -> Felt<'a, T> {
        let seat = seat_of(layout, &self.seat);
        let own = carrier(moving, &seat);
        let place = own.pose.point(&constant(seat.frame.position));
        let axis = seat.frame.direction(&unit(&self.axis).unwrap_or_default());
        let axis = times(&own.pose.rotation, &constant(axis)).map(&mut *keep);
        let speed = own.at(&place).map(&mut *keep);
        let mut force = zero();
        let mut passing = sub(&constant(stream.current), &speed);
        // A part along the axis and one across it, each with its own factor.
        let split = |v: &Vector<T>, keep: &mut dyn FnMut(T) -> T| {
            let along = scale(&axis, &keep(dot(&axis, v)));
            [along.clone(), sub(v, &along)]
        };
        if let Some(swell) = swell {
            passing = add(&passing, &swell.vector(&stream.speeds, keep));
            let change = swell.vector(&stream.changes, keep);
            for (part, added) in split(&change, keep).iter().zip(self.added) {
                force = add(&force, &scale(part, &T::from(self.displaced + added)));
            }
        }
        for (part, drag) in split(&passing.map(&mut *keep), keep).into_iter().zip(self.drag) {
            if drag == 0.0 {
                continue;
            }
            let part = part.map(&mut *keep);
            let size = (dot(&part, &part) + T::from(SLOW * SLOW)).sqrt();
            force = add(&force, &scale(&part, &keep(T::from(drag) * size)));
        }
        let force = force.map(&mut *keep);
        let mut taken = -dot(&force, &speed);
        let mut load = own.load(&place, &force);
        let more = self.added[0] - self.added[1];
        if more != 0.0 && seat.segment.is_some() {
            // An `AddedMass` has the products of velocities of a body in an ideal
            // fluid. They would turn a piece that goes along with a current. The
            // formula has the acceleration alone, so they are given back here.
            let spin = &own.speed.angular;
            let ahead = keep(T::from(more) * dot(&axis, &speed));
            let aside = keep(T::from(more) * dot(&axis, &cross(spin, &speed)));
            let back = sub(&scale(&cross(spin, &axis), &ahead), &scale(&axis, &aside));
            let back = back.map(&mut *keep);
            let turning = scale(&cross(&speed, &axis), &ahead).map(&mut *keep);
            taken = taken - dot(&back, &speed) - dot(&turning, spin);
            load = load.plus(&own.load(&place, &back));
            load.angular = add(&load.angular, &times_transposed(&own.pose.rotation, &turning));
        }
        let loads = seat.segment.map(|segment| (segment, load));
        let mut seen: Vec<_> = ["fx", "fy", "fz"]
            .into_iter()
            .zip(force)
            .map(|(name, value)| (name.to_owned(), Seen::Force, value))
            .collect();
        seen.push(("power".to_owned(), Seen::Power, taken.clone()));
        Felt { wet, loads: loads.into_iter().collect(), taken, seen }
    }
}

/// What waves, currents and drag do at a time.
#[inline(never)]
pub(crate) fn flows<'a, T: Scalar>(
    own: &'a Assembled,
    moving: &[Option<Moving<T>>],
    time: &T,
    keep: &mut dyn FnMut(T) -> T,
) -> Vec<Felt<'a, T>> {
    let (mechanism, layout) = (&own.mechanism, &own.layout);
    let swell = mechanism.sea().map(|(_, waves)| Swell::new(&waves.sea, time, keep));
    let mut found = Vec::new();
    for (wet, stream) in mechanism.waters.iter().zip(&own.streams) {
        match (&wet.water, &swell) {
            (Water::Waves(waves), Some(swell)) => {
                found.push(waves.push(
                    (mechanism, layout, wet),
                    moving,
                    (&stream.forces, swell),
                    keep,
                ));
            }
            (Water::Drag(drag), _) => {
                found.push(drag.act((layout, wet), moving, stream.current, keep));
            }
            (Water::Morison(piece), _) => {
                found.push(piece.act((layout, wet), moving, (stream, swell.as_ref()), keep));
            }
            (Water::Pressure(surface), _) => {
                let Some(pressing) = &stream.pressing else { continue };
                found.push(pressing.act((surface, layout, wet), moving, swell.as_ref(), keep));
            }
            _ => {}
        }
    }
    found
}

/// All memories, each with its axes if these do not turn with the body.
pub(crate) fn remembering(own: &Assembled) -> impl Iterator<Item = (&Wet, &Memory, &[Matrix])> {
    own.mechanism.waters.iter().zip(&own.streams).filter_map(|(wet, stream)| match &wet.water {
        Water::Memory(memory) => Some((wet, memory, &stream.kept[..])),
        _ => None,
    })
}

/// The motion of the water for each item, where its body rests. This is where
/// its buoyancy says, and otherwise where it is at the start.
pub(crate) fn streams(
    mechanism: &Mechanism,
    layout: &Layout,
    poses: &[Frame],
    hung: Vec<Option<Hung>>,
) -> Result<Vec<Stream>, Diagnostic> {
    if !HAS_ROOM {
        return Ok(Vec::new());
    }
    let resting = |segment: usize| resting(mechanism, layout, segment).unwrap_or(poses[segment]);
    let sea = mechanism.sea();
    let gravity = length(&mechanism.gravity);
    let mut surfaces = Vec::new();
    for wet in &mechanism.waters {
        let Water::Pressure(own) = &wet.water else { continue };
        let seat = seat_of(layout, &own.seat);
        let rest = seat.segment.map_or_else(Frame::identity, resting);
        let linear = sea.is_some_and(|(_, waves)| pushed(layout, waves, own.seat.0).is_some());
        let pressing = Pressing::new(
            own,
            (&seat.frame, &rest),
            (sea.map(|(_, own)| &own.sea), linear),
            gravity,
        )
        .map_err(|error| error.at(&wet.origin, "acts on this shape"))?;
        surfaces.push((&**own, pressing, rest));
    }
    let forces = sea.map_or(Vec::new(), |(_, own)| remaining(layout, own, &surfaces));
    let mut surfaces = surfaces.into_iter().map(|(_, own, _)| own);
    let mut one = |wet: &Wet| {
        let seat = match &wet.water {
            Water::Drag(own) => &own.seat,
            Water::Morison(own) => &own.seat,
            Water::Waves(_) => {
                return Ok(Stream { forces: forces.clone(), ..Stream::default() });
            }
            Water::Memory(own) => {
                let kept = own.kept((mechanism, layout), &resting);
                return Ok(Stream { kept, ..Stream::default() });
            }
            Water::Pressure(_) => {
                return Ok(Stream { pressing: surfaces.next().map(Box::new), ..Stream::default() });
            }
            _ => return Ok(Stream::default()),
        };
        let Some((sea, waves)) = sea else { return Ok(Stream::default()) };
        let seat = seat_of(layout, seat);
        let place = seat.segment.map_or_else(Frame::identity, resting).point(&seat.frame.position);
        let is_slender = matches!(wet.water, Water::Morison(_));
        // Rounding of a place at the surface or on the ground is no mistake.
        let room = 1e-9 * (1.0 + place[2].abs());
        if is_slender && (place[2] > room || place[2] < -waves.sea.depth - room) {
            let side = if place[2] > 0.0 { "above the surface at rest" } else { "in the seabed" };
            let text =
                format!("`{}` rests {side}, at the height {} m", wet.name, crate::short(place[2]));
            let help = "linear waves have no speed there; put one element in the middle of each \
                part that is under water at rest, and leave out the others";
            return Err(invalid(&text, &wet.origin)
                .at(&sea.origin, "has its surface at z = 0")
                .help(help));
        }
        Ok(waves.stream([place[0], place[1], place[2].min(0.0)]))
    };
    let hung = hung.into_iter().map(|own| own.map(Box::new));
    let all = mechanism.waters.iter().zip(hung);
    all.map(|(wet, hung)| Ok(Stream { hung, ..one(wet)? })).collect()
}

impl Mechanism {
    /// Puts the mechanism into a sea. The height of the surface at the origin is
    /// in the results as `<name>.surface`, the forces on a body as
    /// `<name>.<body>.fx` to `<name>.<body>.tz`, and the power that the waves give
    /// to the bodies as `<name>.power`.
    #[track_caller]
    pub fn waves(&mut self, name: &str, waves: Waves) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Waves(waves), origin });
    }

    /// Damps a body by its speed in the water. The power that this takes is in the
    /// results as `<name>.power`.
    #[track_caller]
    pub fn drag(&mut self, name: &str, drag: Drag) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Drag(drag), origin });
    }

    /// Adds a piece of a slender body. Its force along the axes of the ground,
    /// without that of its own acceleration, is in the results as `<name>.fx`,
    /// `<name>.fy` and `<name>.fz`, and the power that it takes from the body as
    /// `<name>.power`.
    #[track_caller]
    pub fn morison(&mut self, name: &str, piece: Morison) {
        let origin = self.here();
        self.waters.push(Wet { name: name.into(), water: Water::Morison(Box::new(piece)), origin });
    }

    /// The sea, if there is one.
    pub(crate) fn sea(&self) -> Option<(&Wet, &Waves)> {
        self.waters.iter().find_map(|own| match &own.water {
            Water::Waves(waves) => Some((own, waves)),
            _ => None,
        })
    }

    /// What is wrong with a sea.
    pub(crate) fn check_sea(&self, own: &Waves, wet: &Wet, found: &mut Vec<Diagnostic>) {
        let Wet { name, origin, .. } = wet;
        let mut wrong = |text: String| found.push(invalid(&text, origin));
        if !own.fits {
            wrong(format!(
                "the forces of `{name}` need six lists for each body, with one part for each of \
                 its {} waves",
                own.sea.waves.len()
            ));
        }
        let numbers = own
            .sea
            .waves
            .iter()
            .flat_map(|own| [own.frequency, own.amplitude, own.phase, own.direction]);
        let forces = own.forces.iter().flatten().flatten().copied();
        let finite = numbers.chain(forces).chain(own.current).all(f64::is_finite);
        if !finite || own.sea.waves.iter().any(|own| own.frequency <= 0.0) {
            wrong(format!("a wave of `{name}` has a number that no wave can have"));
        }
        let positive = |x: f64| x > 0.0 && x.is_finite();
        let Sea { depth, gravity, soft_start, .. } = own.sea;
        if !(depth > 0.0 && positive(gravity) && soft_start >= 0.0 && soft_start.is_finite()) {
            wrong(format!("the depth, the gravity or the soft start of `{name}` is impossible"));
        }
        if own
            .fading
            .is_some_and(|(depth, power)| !(positive(depth) && power >= 0.0 && power.is_finite()))
        {
            wrong(format!(
                "the current of `{name}` needs a depth above zero in which it fades, and a power \
                 that is not negative"
            ));
        }
        if !self.is_upright(&Frame::identity()) {
            wrong(format!("the surface of `{name}` is level, so gravity must be along -z"));
        }
        if let Some((first, _)) = self.sea().filter(|(first, _)| !std::ptr::eq(*first, wet)) {
            let text = format!("`{name}` is a second sea");
            let help = "put all waves and forces into one";
            found.push(invalid(&text, origin).at(&first.origin, "is the first").help(help));
        }
    }

    /// What is wrong with drag or a slender piece.
    pub(crate) fn check_drag(wet: &Wet, found: &mut Vec<Diagnostic>) {
        let text = match &wet.water {
            Water::Drag(own) => {
                let good = |m: &[Vec<f64>]| {
                    m.len() == 6
                        && m.iter().all(|row| row.len() == 6 && row.iter().all(|x| x.is_finite()))
                };
                let pushes = |m: &[Vec<f64>]| m.iter().enumerate().any(|(k, row)| row[k] < 0.0);
                if good(&own.linear) && good(&own.quadratic) {
                    let wrong = pushes(&own.linear) || pushes(&own.quadratic);
                    wrong.then_some(
                        "has a number below zero on the diagonal of a matrix, so it would push the \
                         body on; the minus in front of the matrices is there already",
                    )
                } else {
                    Some("needs two matrices with six rows of six finite numbers")
                }
            }
            Water::Morison(own) => {
                let numbers = own.drag.iter().chain(&own.added).chain([&own.displaced]);
                let good = numbers.into_iter().all(|x| *x >= 0.0 && x.is_finite());
                if unit(&own.axis).is_none() {
                    Some("needs an axis with a direction")
                } else {
                    (!good).then_some("has a drag or a mass that is not a number from zero on")
                }
            }
            _ => None,
        };
        found.extend(text.map(|text| invalid(&format!("`{}` {text}", wet.name), &wet.origin)));
    }
}
