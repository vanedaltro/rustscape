//! Shapes that touch each other, and the forces between them.

use std::array::from_fn;
use std::cmp::Ordering;

use crate::Mesh;
use crate::convex::{Hold, Pair, TOUCHING, nearest};
use crate::math::{
    Frame, Scalar, Vector, add, column, constant, cross, dot, scale, sub, times_transposed,
};
use crate::polytope::Polytope;

/// The most corners of a [`Shape::Hull`].
const CORNERS: usize = 1000;

/// Added to the square of a distance so that its root has a slope everywhere.
const TINY: f64 = 1e-24;

/// Tilt in rad below which the point where the end of a standing cylinder
/// touches a plane moves from the rim to the centre. If it jumped from one side
/// to the other, the cylinder would rattle faster than any solver can follow.
const FLAT: f64 = 2e-2;

/// A simple shape, with lengths in m.
///
/// All pairs can touch each other, except two planes.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Everything below the plane through the origin whose normal is the axis z.
    Plane,
    /// A ball around the origin.
    Sphere {
        /// Its radius.
        radius: f64,
    },
    /// A cylinder along z around the origin with half balls on its ends.
    Capsule {
        /// Its radius.
        radius: f64,
        /// The length of the cylinder without the ends.
        height: f64,
    },
    /// A block around the origin.
    Block {
        /// The lengths of its edges.
        size: Vector,
    },
    /// A cylinder along z around the origin, such as a wheel. On a plane, it
    /// touches with the lowest point of the rim at each end, or nearer to the
    /// axis if it stands on this end and tilts by less than 0.02 rad.
    Cylinder {
        /// Its radius.
        radius: f64,
        /// Its length.
        height: f64,
    },
    /// The convex hull of points. If it touches anything but a plane, the
    /// points must not lie in one plane, and only 32 corners count, or 1000 for
    /// a ball. A warning says how much the others stood out.
    Hull {
        /// Points that include all corners.
        corners: Vec<Vector>,
    },
    /// Triangles from a file. Pictures show them as they are; in a contact, the
    /// convex hull of 32 of their corners counts, so that hollows are filled.
    /// A warning says how much the others stood out.
    Mesh(Mesh),
}

impl Shape {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Plane => "plane",
            Self::Sphere { .. } => "sphere",
            Self::Capsule { .. } => "capsule",
            Self::Block { .. } => "block",
            Self::Cylinder { .. } => "cylinder",
            Self::Hull { .. } => "hull",
            Self::Mesh(_) => "mesh",
        }
    }

    pub(crate) fn problem(&self) -> Option<String> {
        let sizes: Vec<f64> = match self {
            // A mesh was checked when it was made.
            Self::Plane | Self::Mesh(_) => Vec::new(),
            Self::Sphere { radius } => vec![*radius],
            Self::Capsule { radius, height } | Self::Cylinder { radius, height } => {
                vec![*radius, *height]
            }
            Self::Block { size } => size.to_vec(),
            Self::Hull { corners } => {
                if corners.is_empty() || corners.len() > CORNERS {
                    return Some(format!("a hull needs between 1 and {CORNERS} corners"));
                }
                let finite = corners.iter().flatten().all(|x| x.is_finite());
                return (!finite).then(|| "a corner of a hull is not finite".into());
            }
        };
        let good = sizes.iter().all(|size| *size > 0.0 && size.is_finite());
        (!good).then(|| format!("the sizes of a {} must be positive", self.name()))
    }

    /// The smallest extent along one of its axes, if it ends anywhere.
    pub(crate) fn thinnest(&self) -> Option<f64> {
        let box_of = |corners: &[Vector]| {
            let extent = |axis: usize| {
                let own = corners.iter().map(|corner| corner[axis]);
                let ends = own.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
                    (low.min(x), high.max(x))
                });
                ends.1 - ends.0
            };
            extent(0).min(extent(1)).min(extent(2))
        };
        Some(match self {
            Self::Plane => return None,
            Self::Sphere { radius } | Self::Capsule { radius, .. } => 2.0 * radius,
            Self::Cylinder { radius, height } => height.min(2.0 * radius),
            Self::Block { size } => size[0].min(size[1]).min(size[2]),
            Self::Hull { corners } => box_of(corners),
            Self::Mesh(mesh) => box_of(mesh.corners()),
        })
    }

    /// An order of shapes that depends on nothing but themselves.
    fn compare(&self, other: &Self) -> Ordering {
        let numbers = |own: &Self| match own {
            Self::Plane => Vec::new(),
            Self::Sphere { radius } => vec![*radius],
            Self::Capsule { radius, height } | Self::Cylinder { radius, height } => {
                vec![*radius, *height]
            }
            Self::Block { size } => size.to_vec(),
            Self::Hull { corners } => corners.as_flattened().to_vec(),
            Self::Mesh(mesh) => mesh.corners().as_flattened().to_vec(),
        };
        let (own, others) = (numbers(self), numbers(other));
        let first = own.iter().zip(&others).map(|(a, b)| a.total_cmp(b)).find(|x| x.is_ne());
        let sizes = own.len().cmp(&others.len());
        self.name().cmp(other.name()).then(sizes).then(first.unwrap_or(Ordering::Equal))
    }

    /// The corners of a shape with flat faces.
    fn corners(&self) -> Option<Vec<Vector>> {
        match self {
            Self::Hull { corners } => {
                let mut own: Vec<Vector> = Vec::new();
                for corner in corners {
                    if !own.contains(corner) {
                        own.push(*corner);
                    }
                }
                Some(own)
            }
            Self::Block { size } => {
                let side = |k: usize, bit: usize| if k >> bit & 1 == 1 { 0.5 } else { -0.5 };
                let corner = |k: usize| std::array::from_fn(|axis| side(k, axis) * size[axis]);
                Some((0..8).map(corner).collect())
            }
            _ => None,
        }
    }
}

/// How two bodies push and rub each other where they touch.
///
/// The bodies are slightly compliant. With the depth `s` by which they overlap
/// at a point, the normal force is `stiffness * s * (1 + braking * ds/dt)`, but
/// never pulls (K. H. Hunt and F. R. E. Crossley, J. Appl. Mech. 42, 440
/// (1975)). Friction is this force times a coefficient against the direction of
/// sliding. It rises with the speed up to about `creep`, so a body that seems
/// to stick moves with a part of this speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contact {
    /// Stiffness in N/m.
    pub stiffness: f64,
    /// How much an impact is braked, in s/m. An impact that begins with the
    /// speed `v` hardly rebounds if this is much larger than `1/v`.
    pub braking: f64,
    /// Coefficient of friction of bodies that slide.
    pub friction: f64,
    /// Coefficient of friction of bodies that stick, which is not smaller. It
    /// is left at ten to a hundred times `creep`.
    pub static_friction: f64,
    /// Speed in m/s that separates sticking from sliding.
    pub creep: f64,
}

impl Default for Contact {
    /// Stiffness 1e6 N/m, braking 100 s/m, both coefficients 0.8 and a creep
    /// of 1e-5 m/s.
    fn default() -> Self {
        Self { stiffness: 1e6, braking: 100.0, friction: 0.8, static_friction: 0.8, creep: 1e-5 }
    }
}

impl Contact {
    /// The usual contact with another coefficient of friction.
    #[must_use]
    pub fn with_friction(friction: f64) -> Self {
        Self { friction, static_friction: friction, ..Self::default() }
    }

    /// No friction.
    #[must_use]
    pub fn smooth() -> Self {
        Self::with_friction(0.0)
    }

    pub(crate) fn problem(&self) -> Option<&'static str> {
        let Self { stiffness, braking, friction, static_friction, creep } = *self;
        let positive = |x: f64| x > 0.0 && x.is_finite();
        let not_negative = |x: f64| x >= 0.0 && x.is_finite();
        if !(positive(stiffness) && positive(creep)) {
            return Some("stiffness and creep must be positive");
        }
        if !(not_negative(braking) && not_negative(friction) && static_friction.is_finite()) {
            return Some("braking and friction must not be negative");
        }
        (static_friction < friction)
            .then_some("the static coefficient of friction is below that of sliding")
    }

    /// The normal force for a gap and the speed at which it grows.
    pub(crate) fn push<T: Scalar>(&self, gap: &T, opening: &T) -> T {
        push(self.stiffness, self.braking, gap, opening)
    }

    /// The factor of the velocity of sliding in the force of friction.
    pub(crate) fn rub<T: Scalar>(&self, push: &T, sliding: &Vector<T>) -> T {
        let square = dot(sliding, sliding);
        let size = (square.clone() + T::from(self.creep * self.creep)).sqrt();
        let mut coefficient = T::from(self.friction);
        if self.static_friction > self.friction {
            let fast = square * T::from((30.0 * self.creep).powi(-2)) + T::from(1.0);
            coefficient = coefficient + T::from(self.static_friction - self.friction) / fast;
        }
        -(coefficient * push.clone() / size)
    }
}

/// The force of a stiff spring that acts only while a gap is negative.
pub(crate) fn push<T: Scalar>(stiffness: f64, braking: f64, gap: &T, opening: &T) -> T {
    let depth = -gap.clone();
    let factor = T::from(1.0) - T::from(braking) * opening.clone();
    let force = T::from(stiffness) * depth.clone() * factor.max(T::from(0.0));
    depth.if_positive(force, T::from(0.0))
}

/// Where two shapes are closest.
#[derive(Debug, Clone)]
pub(crate) struct Meeting<T> {
    /// Their distance, negative if they overlap.
    pub gap: T,
    /// The direction from the first to the second shape.
    pub normal: Vector<T>,
    pub place: Vector<T>,
}

impl<T: Scalar> Meeting<T> {
    fn reversed(self) -> Self {
        Self { normal: self.normal.map(|x| -x), ..self }
    }
}

/// What is known about two shapes before a run.
#[derive(Debug, Clone)]
pub(crate) enum Way {
    /// They touch at a fixed number of points, each with its own formula.
    Points(Box<[Shape; 2]>, usize),
    /// A ball touches a hull. The second number says whether the hull is first.
    Ball(Box<Polytope>, f64, bool),
    /// Both are solids with sides, edges or round surfaces. Whether the second
    /// one of the contact comes first in the pair.
    Pair(Box<Pair>, bool),
}

impl Way {
    /// How two shapes touch, and how far corners that do not count stand out.
    /// `None` for shapes that cannot touch: two planes, or a hull without an
    /// inside that touches anything but a plane.
    pub fn of(a: &Shape, b: &Shape) -> Option<(Self, f64)> {
        if let (Shape::Mesh(mesh), _) | (_, Shape::Mesh(mesh)) = (a, b) {
            let (hull, lost) = mesh.hull(TOUCHING)?;
            let is_first = matches!(a, Shape::Mesh(_));
            let (own, other) = if is_first { Self::of(&hull, b) } else { Self::of(a, &hull) }?;
            return Some((own, lost.max(other)));
        }
        let hull = |corners: &[Vector]| Some(Box::new(Polytope::new(corners, CORNERS)?.0));
        match (a, b) {
            (Shape::Hull { corners }, Shape::Sphere { radius }) => {
                Some((Self::Ball(hull(corners)?, *radius, true), 0.0))
            }
            (Shape::Sphere { radius }, Shape::Hull { corners }) => {
                Some((Self::Ball(hull(corners)?, *radius, false), 0.0))
            }
            _ => {
                let ground = Frame::identity();
                let found = meetings(a, &ground, b, &Frame::at([0.1, 0.2, 5.0]));
                if let Some(list) = found {
                    return Some((Self::Points([a.clone(), b.clone()].into(), list.len()), 0.0));
                }
                let own = Pair::new(a, b)?;
                let lost = own.lost[0].max(own.lost[1]);
                Some((Self::Pair(Box::new(own), false), lost))
            }
        }
    }

    /// The same, with the solids in an order that does not depend on which one
    /// was named first, so that the forces do not either. `later` decides
    /// between equal shapes.
    pub fn in_order(a: &Shape, b: &Shape, later: bool) -> Option<(Self, f64)> {
        let order = a.compare(b);
        if (order.is_gt() || order.is_eq() && later)
            && let Some((Self::Pair(own, _), lost)) = Self::of(b, a)
        {
            return Some((Self::Pair(own, true), lost));
        }
        Self::of(a, b)
    }

    /// How many points have results of their own.
    pub fn count(&self) -> usize {
        if let Self::Points(_, count) = self { *count } else { 1 }
    }
}

/// A ball next to a hull.
pub(crate) fn near_hull<T: Scalar>(
    (own, radius, first): (&Polytope, f64, bool),
    [hull, ball]: [&Frame<T>; 2],
    hold: Hold<T>,
) -> Meeting<T> {
    let seen = times_transposed(&hull.rotation, &sub(&ball.position, &hull.position));
    let seen = seen.map(&mut *hold);
    let (distance, normal) = nearest(own, &seen, hold);
    let normal = hull.direction(&normal).map(&mut *hold);
    let place = sub(&ball.position, &scale(&normal, &T::from(radius)));
    let found = Meeting { gap: distance - T::from(radius), normal, place };
    if first { found } else { found.reversed() }
}

/// The points where two shapes touch or are about to.
pub(crate) fn meetings<T: Scalar>(
    a: &Shape,
    at: &Frame<T>,
    b: &Shape,
    bt: &Frame<T>,
) -> Option<Vec<Meeting<T>>> {
    let reversed = |found: Option<Vec<Meeting<T>>>| {
        found.map(|list| list.into_iter().map(Meeting::reversed).collect())
    };
    match (a, b) {
        (Shape::Plane, _) => on_plane(at, b, bt),
        (_, Shape::Plane) => reversed(on_plane(bt, a, at)),
        (_, Shape::Sphere { radius }) => Some(vec![near_ball(a, at, &bt.position, *radius)?]),
        (Shape::Sphere { radius }, _) => {
            reversed(near_ball(b, bt, &at.position, *radius).map(|own| vec![own]))
        }
        _ => None,
    }
}

fn on_plane<T: Scalar>(
    plane: &Frame<T>,
    shape: &Shape,
    frame: &Frame<T>,
) -> Option<Vec<Meeting<T>>> {
    let normal = column(&plane.rotation, 2);
    let meeting = |place: Vector<T>, radius: f64| {
        let height = dot(&normal, &sub(&place, &plane.position));
        let lowest = sub(&place, &scale(&normal, &T::from(radius)));
        Meeting { gap: height - T::from(radius), normal: normal.clone(), place: lowest }
    };
    let axis = column(&frame.rotation, 2);
    let along = |by: f64| add(&frame.position, &scale(&axis, &T::from(by)));
    Some(match shape {
        Shape::Plane | Shape::Mesh(_) => return None,
        Shape::Sphere { radius } => vec![meeting(frame.position.clone(), *radius)],
        Shape::Capsule { radius, height } => {
            [0.5, -0.5].map(|end| meeting(along(end * height), *radius)).to_vec()
        }
        Shape::Block { .. } | Shape::Hull { .. } => {
            let corners = shape.corners()?.into_iter();
            corners.map(|corner| meeting(frame.point(&constant(corner)), 0.0)).collect()
        }
        Shape::Cylinder { radius, height } => {
            // From the axis straight down along the end.
            let tilt = dot(&normal, &axis);
            let up = sub(&normal, &scale(&axis, &tilt));
            let square = dot(&up, &up);
            // Both parts have the same value and slope where they meet.
            let near = T::from(FLAT / 2.0) + square.clone() * T::from(0.5 / FLAT);
            let far = (square.clone() + T::from(TINY)).sqrt();
            let size = (square - T::from(FLAT * FLAT)).if_positive(far, near);
            let down = scale(&up, &(T::from(-radius) / size));
            let rim = |end: f64| meeting(add(&along(end * height), &down), 0.0);
            [0.5, -0.5].map(rim).to_vec()
        }
    })
}

/// A ball next to a shape: the closest point of the shape decides.
pub(crate) fn near_ball<T: Scalar>(
    shape: &Shape,
    frame: &Frame<T>,
    centre: &Vector<T>,
    ball: f64,
) -> Option<Meeting<T>> {
    let seen = times_transposed(&frame.rotation, &sub(centre, &frame.position));
    let [x, y, z] = seen.clone();
    let within = |x: T, half: f64| x.max(T::from(-half)).min(T::from(half));
    // The closest point of the shape or of its core, and what covers the core.
    let (closest, cover) = match shape {
        Shape::Plane | Shape::Hull { .. } | Shape::Mesh(_) => return None,
        Shape::Sphere { radius } => (constant([0.0; 3]), *radius),
        Shape::Capsule { radius, height } => {
            ([T::from(0.0), T::from(0.0), within(z, 0.5 * height)], *radius)
        }
        Shape::Block { size } => {
            ([within(x, 0.5 * size[0]), within(y, 0.5 * size[1]), within(z, 0.5 * size[2])], 0.0)
        }
        Shape::Cylinder { radius, height } => {
            let from_axis = x.clone() * x.clone() + y.clone() * y.clone() + T::from(TINY);
            let factor = (T::from(*radius) / from_axis.sqrt()).min(T::from(1.0));
            ([x * factor.clone(), y * factor, within(z, 0.5 * height)], 0.0)
        }
    };
    let way = sub(&seen, &closest);
    let mut distance = (dot(&way, &way) + T::from(TINY)).sqrt();
    let mut normal = scale(&way, &(T::from(1.0) / distance.clone()));
    if let Some(Facing { gap, out, edge }) = facing(shape, &seen) {
        distance = edge.clone().if_positive(distance, gap);
        let mut out = out.into_iter();
        normal = normal.map(|own| {
            let out = out.next().unwrap_or_else(|| T::from(0.0));
            edge.clone().if_positive(own, out)
        });
    }
    let normal = frame.direction(&normal);
    let place = sub(centre, &scale(&normal, &T::from(ball)));
    Some(Meeting { gap: distance - T::from(cover + ball), normal, place })
}

/// How a place is related to the sides of a block or a cylinder.
struct Facing<T> {
    /// The distance from the nearest side, negative inside of the shape.
    gap: T,
    /// The direction away from this side.
    out: Vector<T>,
    /// Positive if the place is beyond two sides, so that the edge between them
    /// is closest. The distance from a point is a formula for that case only:
    /// it has no direction on a side and the wrong one inside.
    edge: T,
}

fn facing<T: Scalar>(shape: &Shape, seen: &Vector<T>) -> Option<Facing<T>> {
    let [x, y, z] = seen.clone();
    let number = |value: f64| T::from(value);
    let sign = |x: &T| x.clone().if_positive(number(1.0), number(-1.0));
    let beyond = |x: &T, half: f64| x.clone().max(-x.clone()) - number(half);
    // The side that is less far inside counts.
    let both = |one: Facing<T>, two: Facing<T>| {
        let more = one.gap.clone() - two.gap.clone();
        let out = from_fn(|k| more.clone().if_positive(one.out[k].clone(), two.out[k].clone()));
        let edge = one.gap.clone().min(two.gap.clone()).max(one.edge).max(two.edge);
        Facing { gap: one.gap.max(two.gap), out, edge }
    };
    let side = |gap: T, out: Vector<T>| Facing { gap, out, edge: number(-1.0) };
    let flat = |axis: usize, x: &T, size: f64| {
        let out = from_fn(|k| if k == axis { sign(x) } else { number(0.0) });
        side(beyond(x, 0.5 * size), out)
    };
    match shape {
        Shape::Block { size } => {
            Some(both(both(flat(0, &x, size[0]), flat(1, &y, size[1])), flat(2, &z, size[2])))
        }
        Shape::Cylinder { radius, height } => {
            let square = x.clone() * x.clone() + y.clone() * y.clone();
            let from_axis = (square.clone() + number(TINY)).sqrt();
            // On the axis, every direction leads out.
            let clear = square - number(TINY);
            let out = [
                clear.clone().if_positive(x / from_axis.clone(), number(1.0)),
                clear.if_positive(y / from_axis.clone(), number(0.0)),
                number(0.0),
            ];
            let round = side(from_axis - number(*radius), out);
            Some(both(round, flat(2, &z, *height)))
        }
        _ => None,
    }
}

/// The velocity of a place that takes part in a motion about an origin.
pub(crate) fn moving_with<T: Scalar>(
    origin: &Vector<T>,
    (angular, linear): (&Vector<T>, &Vector<T>),
    place: &Vector<T>,
) -> Vector<T> {
    add(linear, &cross(angular, &sub(place, origin)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::length;

    fn near(a: &[f64], b: &[f64]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?} and {b:?}");
    }

    fn only(a: &Shape, at: &Frame, b: &Shape, bt: &Frame) -> Meeting<f64> {
        let mut found = meetings(a, at, b, bt).unwrap();
        assert_eq!(found.len(), 1);
        found.remove(0)
    }

    #[test]
    fn balls_touch_other_shapes() {
        let ball = Shape::Sphere { radius: 0.5 };
        let at = |x: f64, y: f64, z: f64| Frame::at([x, y, z]);
        // 3-4-5 triangle between two centres.
        let other =
            only(&Shape::Sphere { radius: 1.0 }, &at(0.0, 0.0, 0.0), &ball, &at(3.0, 0.0, 4.0));
        near(&[other.gap], &[3.5]);
        near(&other.normal, &[0.6, 0.0, 0.8]);
        near(&other.place, &[2.7, 0.0, 3.6]);
        // The corner of a block and its face.
        let block = Shape::Block { size: [2.0, 4.0, 6.0] };
        let corner = only(&block, &at(0.0, 0.0, 0.0), &ball, &at(2.0, 4.0, 5.0));
        near(&[corner.gap], &[2.5]);
        near(&corner.normal, &[1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]);
        let face = only(&block, &at(0.0, 0.0, 0.0), &ball, &at(0.5, -2.4, 1.0));
        near(&[face.gap], &[-0.1]);
        near(&face.normal, &[0.0, -1.0, 0.0]);
        // The side of a turned capsule, its end, and the rim of a cylinder.
        let lying = Frame::identity().turned([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_2);
        let capsule = Shape::Capsule { radius: 0.2, height: 2.0 };
        near(&[only(&capsule, &lying, &ball, &at(0.7, 0.0, 1.0)).gap], &[0.3]);
        near(&[only(&capsule, &lying, &ball, &at(4.0, 0.0, 4.0)).gap], &[5.0 - 0.7]);
        let cylinder = Shape::Cylinder { radius: 1.0, height: 2.0 };
        let rim = only(&cylinder, &at(0.0, 0.0, 0.0), &ball, &at(4.0, 0.0, 5.0));
        near(&[rim.gap], &[4.5]);
        near(&rim.normal, &[0.6, 0.0, 0.8]);
        // The other order gives the opposite direction at the same place.
        let back = only(&ball, &at(4.0, 0.0, 5.0), &cylinder, &at(0.0, 0.0, 0.0));
        near(&back.normal, &[-0.6, 0.0, -0.8]);
        near(&back.place, &rim.place);
    }

    #[test]
    fn shapes_stand_on_planes() {
        // A slope of 30 degrees through the origin.
        let slope = Frame::identity().turned([0.0, 1.0, 0.0], std::f64::consts::FRAC_PI_6);
        let resting = slope.moved([0.3, 0.1, 0.5]);
        let ball = only(&Shape::Plane, &slope, &Shape::Sphere { radius: 0.5 }, &resting);
        near(&[ball.gap], &[0.0]);
        near(&ball.normal, &[0.5, 0.0, 0.75_f64.sqrt()]);
        near(&ball.place, &slope.point(&[0.3, 0.1, 0.0]));
        let block = Shape::Block { size: [0.2, 0.4, 1.0] };
        let gaps: Vec<f64> = meetings(&Shape::Plane, &slope, &block, &resting)
            .unwrap()
            .iter()
            .map(|m| m.gap)
            .collect();
        near(&gaps, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
        // A wheel with its axis along the slope.
        let wheel = Shape::Cylinder { radius: 0.5, height: 0.2 };
        let upright = resting.turned([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2);
        let found = meetings(&Shape::Plane, &slope, &wheel, &upright).unwrap();
        for (end, own) in [0.1, -0.1].into_iter().zip(&found) {
            near(&[own.gap], &[0.0]);
            near(&own.place, &slope.point(&[0.3, 0.1 - end, 0.0]));
        }
        // Standing on its end, tilted by 0.1 rad.
        let tilted = Frame::at([0.0, 0.0, 1.0]).turned([0.0, 1.0, 0.0], 0.1);
        let found = meetings(&Shape::Plane, &Frame::identity(), &wheel, &tilted).unwrap();
        let (sin, cos) = 0.1_f64.sin_cos();
        near(&[found[1].gap], &[1.0 - 0.1 * cos - 0.5 * sin]);
        near(&[found[1].place[0]], &[-0.1 * sin + 0.5 * cos]);
    }

    #[test]
    fn unsupported_pairs_are_known() {
        let count = |a: &Shape, b: &Shape| Way::of(a, b).map(|(own, _)| own.count());
        let hull = Shape::Hull { corners: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0; 3]] };
        assert_eq!(count(&Shape::Plane, &hull), Some(2));
        // It has no inside.
        assert_eq!(count(&hull, &Shape::Sphere { radius: 1.0 }), None);
        assert_eq!(count(&Shape::Plane, &Shape::Plane), None);
        let block = Shape::Block { size: [1.0; 3] };
        assert_eq!(count(&block, &hull), None);
        assert_eq!(count(&block, &block), Some(1));
        assert!(Shape::Hull { corners: Vec::new() }.problem().is_some());
        assert!(Shape::Sphere { radius: f64::NAN }.problem().is_some());
    }

    #[test]
    fn forces_push_and_rub() {
        let contact = Contact { stiffness: 100.0, braking: 2.0, ..Contact::with_friction(0.5) };
        near(&[contact.push(&0.1, &0.0)], &[0.0]);
        near(&[contact.push(&-0.1, &0.0)], &[10.0]);
        // Closing at 0.25 m/s, and flying apart.
        near(&[contact.push(&-0.1, &-0.25)], &[15.0]);
        near(&[contact.push(&-0.1, &0.7)], &[0.0]);
        let sliding = [3.0, 0.0, -4.0];
        let force = scale(&sliding, &contact.rub(&10.0, &sliding));
        near(&force, &[-3.0, 0.0, 4.0]);
        assert!((length(&force) - 5.0).abs() < 1e-9);
        let sticky = Contact { static_friction: 0.9, ..contact };
        let slow = [30.0 * contact.creep, 0.0, 0.0];
        // Halfway between both coefficients, less what the creep takes.
        let force = scale(&slow, &sticky.rub(&10.0, &slow));
        assert!((force[0] + 7.0 / (1.0 + 1.0 / 900.0_f64).sqrt()).abs() < 1e-9);
        assert!(sticky.problem().is_none());
        assert!(Contact { static_friction: 0.1, ..contact }.problem().is_some());
    }
}
