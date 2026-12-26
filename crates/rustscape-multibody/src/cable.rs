//! Belts, ropes and cables that run over pulleys.

use crate::layout::{Layout, Seat};
use crate::loops::{Condition, Measure};
use crate::math::{
    Frame, Scalar, Spatial, Vector, add, constant, cross, dot, length, scale, sub,
    times_transposed, unit,
};
use crate::mechanism::{BodyId, JointId};

/// A cable of fixed length that is always taut.
///
/// It has no mass and does not rub at the pulleys, so that its tension is the
/// same everywhere. A pulley whose inertia matters needs its own cables on both
/// sides, each wound on it.
///
/// ```
/// use rustscape_multibody::{BodyId, Cable};
///
/// // From one body over a pulley on the ground to another one.
/// # let (a, b) = (BodyId::GROUND, BodyId::GROUND);
/// let cable = Cable::from(a, [0.0; 3])
///     .over(BodyId::GROUND, [0.1, 0.0, 2.0], 0.1)
///     .to(b, [0.0; 3])
///     .in_plane([0.0, 1.0, 0.0]);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Cable {
    pub(crate) supports: Vec<Support>,
    pub(crate) normal: Option<Vector>,
    pub(crate) length: Option<f64>,
    pub(crate) drums: Vec<(usize, f64)>,
}

/// Something that the cable touches: an end, a ring or a pulley.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Support {
    pub body: usize,
    pub centre: Vector,
    /// Above zero if the cable runs anticlockwise about the normal.
    pub radius: f64,
}

impl Cable {
    /// Begins at a point of a body.
    #[must_use]
    pub fn from(body: BodyId, point: Vector) -> Self {
        let cable = Self { supports: Vec::new(), normal: None, length: None, drums: Vec::new() };
        cable.to(body, point)
    }

    /// Goes on to a point of a body: the other end, or a small smooth ring.
    #[must_use]
    pub fn to(self, body: BodyId, point: Vector) -> Self {
        self.over(body, point, 0.0)
    }

    /// Goes on over a pulley on a body. The radius is above zero if the cable
    /// runs anticlockwise about the normal of [`in_plane`](Self::in_plane), and
    /// below zero if it runs clockwise. It touches the pulley over less than a
    /// whole turn.
    #[must_use]
    pub fn over(mut self, body: BodyId, centre: Vector, radius: f64) -> Self {
        self.supports.push(Support { body: body.0, centre, radius });
        self
    }

    /// The direction at right angles to all pulleys, along the axes of the
    /// ground. The pulleys must stay in one plane.
    #[must_use]
    pub fn in_plane(mut self, normal: Vector) -> Self {
        self.normal = Some(normal);
        self
    }

    /// The length between the ends. Without it, the cable is as long as it has
    /// to be where the joints are asked to start.
    #[must_use]
    pub fn of_length(mut self, length: f64) -> Self {
        self.length = Some(length);
        self
    }

    /// Winds an end on a drum: when the joint turns by an angle in rad, the
    /// cable gets shorter by `radius` times that. It leaves the drum at the
    /// point where the cable begins or ends.
    #[must_use]
    pub fn wound_on(mut self, joint: JointId, radius: f64) -> Self {
        self.drums.push((joint.0, radius));
        self
    }

    /// What is wrong with its numbers.
    pub(crate) fn problem(&self) -> Option<&'static str> {
        let own = &self.supports;
        let finite = |v: &Vector| v.iter().all(|x| x.is_finite());
        let round = own.iter().any(|support| support.radius != 0.0);
        if own.len() < 2 {
            return Some("needs two ends");
        }
        if own.iter().any(|support| !finite(&support.centre) || !support.radius.is_finite()) {
            return Some("has a point or radius that is not finite");
        }
        if own[0].radius != 0.0 || own[own.len() - 1].radius != 0.0 {
            return Some("must begin and end at points");
        }
        if round && self.normal.is_none_or(|normal| unit(&normal).is_none()) {
            return Some("needs the direction at right angles to its pulleys");
        }
        if self.length.is_some_and(|length| !(length > 0.0 && length.is_finite())) {
            return Some("needs a length above zero");
        }
        self.drums.iter().any(|(_, radius)| !radius.is_finite()).then_some("has a bad drum")
    }

    /// The longest way that its numbers describe.
    pub(crate) fn extent(&self) -> f64 {
        let own = self.supports.iter().map(|own| length(&own.centre));
        own.fold(self.length.unwrap_or(0.0), f64::max)
    }
}

/// A cable in terms of segments.
#[derive(Debug, Clone)]
pub(crate) struct Path {
    seats: Vec<(Seat, Vec<usize>, f64)>,
    normal: Option<Vector>,
    /// The square of the distance between neighbours on one segment, which is
    /// always the same. An end may be on the rim of its pulley.
    fixed: Vec<Option<f64>>,
    pub length: f64,
    /// Position, velocity and radius of drums.
    drums: Vec<(usize, usize, f64)>,
}

impl Path {
    /// Without a length, takes the one that it has at some positions.
    pub fn new(cable: &Cable, layout: &Layout, frames: &[Frame], positions: &[f64]) -> Self {
        let seats = cable.supports.iter().map(|own| {
            let Seat { segment, frame } = layout.seats[own.body];
            let seat = Seat { segment, frame: frame.then(&Frame::at(own.centre)) };
            (seat, layout.path(segment), own.radius)
        });
        let round = cable.supports.iter().any(|own| own.radius != 0.0);
        let drums = cable.drums.iter().map(|(joint, radius)| {
            let segment = &layout.segments[layout.joints[*joint].start];
            (segment.position, segment.velocity, *radius)
        });
        let mut path = Self {
            seats: seats.collect(),
            normal: cable.normal.filter(|_| round).and_then(|normal| unit(&normal)),
            fixed: Vec::new(),
            length: 0.0,
            drums: drums.collect(),
        };
        let places: Vec<Vector> = path.poses(frames).iter().map(|pose| pose.position).collect();
        path.fixed = (1..places.len())
            .map(|k| {
                let one = path.seats[k - 1].0.segment == path.seats[k].0.segment;
                let way = path.flat(&sub(&places[k], &places[k - 1]));
                one.then(|| dot(&way, &way))
            })
            .collect();
        path.length = cable.length.unwrap_or_else(|| -path.condition(frames, positions).gap);
        path
    }

    /// Whether it cannot run between its supports: an end is inside a pulley, or
    /// it changes sides between two pulleys that overlap.
    pub fn is_crowded(&self) -> bool {
        let apart = |(k, fixed): (usize, &Option<f64>)| {
            let step = self.seats[k + 1].2 - self.seats[k].2;
            // An end may be on the rim.
            fixed.is_none_or(|square| square >= step * step * (1.0 - 1e-9))
        };
        // Supports that move have no length here if they start like this.
        self.length.is_nan() || !self.fixed.iter().enumerate().all(apart)
    }

    /// How high the centres are along the normal of their plane.
    pub fn heights<T: Scalar>(&self, frames: &[Frame<T>]) -> Vec<T> {
        let Some(normal) = self.normal.map(constant::<T>) else { return Vec::new() };
        self.poses(frames).into_iter().map(|pose| dot(&normal, &pose.position)).collect()
    }

    /// How far the centres are from lying in one plane.
    pub fn unevenness(&self, frames: &[Frame]) -> f64 {
        let heights = self.heights(frames);
        if heights.is_empty() {
            return 0.0;
        }
        let heights = heights.into_iter();
        let (low, high) = heights
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| (low.min(x), high.max(x)));
        high - low
    }

    /// Where the supports are, seen from the ground.
    fn poses<T: Scalar>(&self, frames: &[Frame<T>]) -> Vec<Frame<T>> {
        let pose = |(seat, path, _): &(Seat, Vec<usize>, f64)| {
            let last = path.iter().fold(None, |outer: Option<Frame<T>>, segment| {
                let own = &frames[*segment];
                Some(outer.map_or_else(|| own.clone(), |outer| outer.then(own)))
            });
            last.map_or_else(|| seat.frame.lift(), |last| last.then(&seat.frame.lift()))
        };
        self.seats.iter().map(pose).collect()
    }

    /// What a vector has in the plane of the pulleys.
    fn flat<T: Scalar>(&self, way: &Vector<T>) -> Vector<T> {
        self.normal
            .map(constant::<T>)
            .map_or_else(|| way.clone(), |normal| sub(way, &scale(&normal, &dot(way, &normal))))
    }

    /// Length and direction of the straight part after a support.
    fn span<T: Scalar>(&self, places: [&Vector<T>; 2], index: usize) -> (T, Vector<T>) {
        let radii = [self.seats[index].2, self.seats[index + 1].2];
        let way = self.flat(&sub(places[1], places[0]));
        let fixed = self.fixed[index];
        let square = fixed.map_or_else(|| dot(&way, &way), T::from);
        let Some(normal) = self.normal.map(constant::<T>) else {
            let size = fixed.map_or_else(|| square.sqrt(), |own| T::from(own.sqrt()));
            return (size.clone(), way.map(|x| x / size.clone()));
        };
        let step = radii[1] - radii[0];
        let size = fixed.map_or_else(
            || (square.clone() - T::from(step * step)).sqrt(),
            |own| T::from((own - step * step).max(0.0).sqrt()),
        );
        // The common tangent of two circles.
        let turned = scale(&cross(&way, &normal), &T::from(step));
        let direction = add(&scale(&way, &size), &turned);
        (size, direction.map(|x| x / square.clone()))
    }

    pub fn condition<T: Scalar>(&self, frames: &[Frame<T>], positions: &[T]) -> Condition<T> {
        let poses = self.poses(frames);
        let mut left = T::from(self.length);
        let mut efforts = Vec::new();
        for (position, velocity, radius) in &self.drums {
            left = left - T::from(*radius) * positions[*position].clone();
            efforts.push((*velocity, -radius));
        }
        let mut spans = Vec::new();
        for k in 1..poses.len() {
            let (size, way) = self.span([&poses[k - 1].position, &poses[k].position], k - 1);
            left = left - size;
            spans.push(way);
        }
        let mut forces = Vec::new();
        for (k, (seat, _, radius)) in self.seats.iter().enumerate() {
            let before = k.checked_sub(1).map(|k| &spans[k]);
            let after = spans.get(k);
            if let (Some(before), Some(after), Some(normal), true) =
                (before, after, self.normal, *radius != 0.0)
            {
                let sine = dot(&constant(normal), &cross(before, after));
                let sine = T::from(-radius.signum()) * sine;
                // From nothing to a whole turn, without a jump at a half one.
                let angle = sine.atan2(-dot(before, after)) + T::from(std::f64::consts::PI);
                left = left - T::from(radius.abs()) * angle;
            }
            let Some(segment) = seat.segment else { continue };
            // The forces beside a pulley meet in its centre.
            let mut force = constant([0.0; 3]);
            if let Some(after) = after {
                force = add(&force, after);
            }
            if let Some(before) = before {
                force = sub(&force, before);
            }
            let force = times_transposed(&poses[k].rotation, &force);
            let own = Spatial { linear: force, ..Spatial::zero() };
            forces.push((segment, seat.frame.lift().force_outward(&own)));
        }
        Condition { measure: Measure::Tension, gap: left, forces, efforts }
    }
}
