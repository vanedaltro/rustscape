//! How two convex solids touch, with one method for all pairs.
//!
//! 1. The direction in which the solids overlap least is the best one of a
//!    list: the normals of all sides, and directions at right angles to an edge
//!    of each solid. Along any direction, solids that are apart have a gap or
//!    overlap by less than they could, so a direction that is missing in the
//!    list makes the contact early, never late. For solids with many edges,
//!    only edges near the present direction are tried, a few times over.
//! 2. Seen along this direction, a side of one solid covers a part of a side of
//!    the other. The outline of this part consists of pieces of edges. Their
//!    ends carry the force, each according to its depth and the length of its
//!    piece. A piece that vanishes has no weight, so that the force does not
//!    jump when a corner slides over an edge.
//!
//! Everything is computed in the frame of the first solid, with choices that do
//! not stop a simulation, since both sides of a choice have the same force.

mod search;
mod sides;

use std::array::from_fn;

use self::search::Search;
use self::sides::{Body, Patch, clipped};

use crate::contact::{Contact, Shape};
use crate::math::{
    Frame, Scalar, Spatial, Vector, add, constant, cross, dot, scale, sub, times, transposed, zero,
};
use crate::polytope::Polytope;

/// The most corners of a hull that touches anything but a plane.
pub(crate) const TOUCHING: usize = 32;

/// How far to look beside the best direction for a better one.
const BEYOND: f64 = 0.25;

/// The same for a second attempt.
const NEARBY: f64 = 0.06;

/// The most directions of edges that are all tried.
const FEW: usize = 6;

/// Steps of Newton's method for the direction of a rim.
const NEWTON: usize = 4;

/// How far to tilt from the axis of a cylinder at first.
const TILT: f64 = 0.02;

/// Corners of the outline of a round end.
const END: usize = 8;

/// Half the width of the line on which something round touches, as a part of its
/// radius. It is wider than the line moves when a direction is steadied.
const LINE: f64 = 0.03;

/// Sides that are tilted by less than the first angle in rad count as level,
/// and by more than the second one as tilted.
const LEVEL: (f64, f64) = (0.003, 0.01);

/// Added to squares so that roots have a slope everywhere.
const TINY: f64 = 1e-24;

/// Below this square of the sine of their angle, two edges are parallel.
const PARALLEL: f64 = 1e-12;

/// An edge along a boundary is blended over it within this part of the size of
/// the smaller solid.
const BLEND: f64 = 1e-3;

/// Makes an intermediate result cheap to use many times.
pub(crate) type Hold<'a, T> = &'a mut dyn FnMut(T) -> T;

/// Two solids of which none is a plane or a ball.
#[derive(Debug, Clone)]
pub(crate) struct Pair {
    bodies: [Body; 2],
    shapes: [Shape; 2],
    /// How far corners that were left out are outside of the rest, in m.
    pub lost: [f64; 2],
    /// The width in m over which edges are blended.
    blend: f64,
}

/// What happens in a contact, along the axes of the first solid.
#[derive(Debug, Clone)]
pub(crate) struct Act<T> {
    /// The distance, negative where the solids overlap.
    pub gap: T,
    /// The sum of the normal forces.
    pub push: T,
    /// Friction on the second solid.
    pub rub: Vector<T>,
    /// Force on the second solid, with the moment about the origin.
    pub load: Spatial<T>,
}

fn larger<T: Scalar>(a: &T, b: &T) -> T {
    (a.clone() - b.clone()).if_positive_quietly(a.clone(), b.clone())
}

fn smaller<T: Scalar>(a: &T, b: &T) -> T {
    (a.clone() - b.clone()).if_positive_quietly(b.clone(), a.clone())
}

fn size<T: Scalar>(a: &T) -> T {
    a.clone().if_positive_quietly(a.clone(), -a.clone())
}

fn sign<T: Scalar>(a: &T) -> T {
    a.clone().if_positive_quietly(T::from(1.0), T::from(-1.0))
}

fn pick<T: Scalar>(test: &T, yes: &Vector<T>, no: &Vector<T>) -> Vector<T> {
    from_fn(|k| test.clone().if_positive_quietly(yes[k].clone(), no[k].clone()))
}

fn held<T: Scalar>(v: Vector<T>, hold: Hold<T>) -> Vector<T> {
    v.map(hold)
}

/// A vector of length one, and the square that it had.
fn directed<T: Scalar>(v: &Vector<T>, hold: Hold<T>) -> (Vector<T>, T) {
    let v = held(v.clone(), hold);
    let square = hold(dot(&v, &v));
    let factor = hold(T::from(1.0) / (square.clone() + T::from(TINY)).sqrt());
    (held(scale(&v, &factor), hold), square)
}

/// The nearest place of a solid with flat sides: how far a point is outside,
/// and the direction away from the solid.
pub(crate) fn nearest<T: Scalar>(
    own: &Polytope,
    point: &Vector<T>,
    hold: Hold<T>,
) -> (T, Vector<T>) {
    let (mut height, mut normal) = (T::from(f64::MIN), zero());
    // Whether the foot on the highest side is beside it.
    let mut beside = T::from(0.0);
    for side in &own.sides {
        let above = hold(dot(&constant(side.normal), point) - T::from(side.offset));
        let mut out = T::from(f64::MIN);
        for (k, from) in side.ring.iter().enumerate() {
            let from = own.corners[*from];
            let along = sub(&own.corners[side.ring[(k + 1) % side.ring.len()]], &from);
            let across = cross(&along, &side.normal);
            let own = hold(dot(&constant(across), point) - T::from(dot(&across, &from)));
            out = hold(larger(&out, &own));
        }
        let better = hold(above.clone() - height.clone());
        normal = held(pick(&better, &constant(side.normal), &normal), hold);
        beside = hold(better.clone().if_positive_quietly(out, beside));
        height = hold(better.if_positive_quietly(above, height));
    }
    let (mut square, mut way) = (T::from(f64::MAX), zero());
    for [a, b] in &own.edges {
        let (from, along) = (own.corners[*a], sub(&own.corners[*b], &own.corners[*a]));
        let seen = held(sub(point, &constant(from)), hold);
        let part = hold(dot(&seen, &constant(scale(&along, &dot(&along, &along).recip()))));
        let part = hold(smaller(&larger(&part, &T::from(0.0)), &T::from(1.0)));
        let rest = held(sub(&seen, &scale(&constant(along), &part)), hold);
        let own = hold(dot(&rest, &rest));
        let better = hold(square.clone() - own.clone());
        way = held(pick(&better, &rest, &way), hold);
        square = hold(better.if_positive_quietly(own, square));
    }
    let (away, _) = directed(&way, hold);
    let distance = hold((square + T::from(TINY)).sqrt());
    let is_edge = hold(smaller(&height, &beside));
    (
        is_edge.clone().if_positive_quietly(distance, height),
        held(pick(&is_edge, &away, &normal), hold),
    )
}

/// Zero for the square of a small angle, and one for that of a larger one.
fn tilted<T: Scalar>(square: &T) -> T {
    let [low, high] = [LEVEL.0 * LEVEL.0, LEVEL.1 * LEVEL.1];
    let part = (square.clone() - T::from(low)) * T::from(1.0 / (high - low));
    let part = smaller(&larger(&part, &T::from(0.0)), &T::from(1.0));
    part.clone() * part.clone() * (T::from(3.0) - T::from(2.0) * part)
}

/// A direction that becomes another one if both are close to each other, unless
/// `free` is one.
fn drawn<T: Scalar>(way: &Vector<T>, to: &Vector<T>, free: Option<T>, hold: Hold<T>) -> Vector<T> {
    let shift = held(sub(way, to), hold);
    let mut own = hold(tilted(&dot(&shift, &shift)));
    if let Some(free) = free {
        own = hold(larger(&own, &free));
    }
    directed(&add(to, &scale(&shift, &own)), hold).0
}

/// A direction from the first to the second solid, seen from both, and how far
/// they are apart along it.
#[derive(Debug, Clone)]
struct Way<T> {
    a: Vector<T>,
    b: Vector<T>,
    gap: T,
}

/// A point and a direction.
type Line<T> = (Vector<T>, Vector<T>);

impl<T: Scalar> Act<T> {
    /// Without forces while the solids are apart. This is the one moment at
    /// which the solver has to stop.
    pub fn when_touching(self, hold: Hold<T>) -> Self {
        let touch = -self.gap.clone();
        let mut only = |x: T| hold(touch.clone().if_positive(x, T::from(0.0)));
        Self {
            push: only(self.push),
            rub: self.rub.map(&mut only),
            load: Spatial {
                angular: self.load.angular.map(&mut only),
                linear: self.load.linear.map(&mut only),
            },
            gap: self.gap,
        }
    }
}

impl Pair {
    /// Two shapes, if both are solids with an inside and none is a ball.
    pub fn new(a: &Shape, b: &Shape) -> Option<Self> {
        let ((first, one), (second, two)) = (Body::new(a)?, Body::new(b)?);
        let blend = BLEND * first.scale().min(second.scale());
        let shapes = [a.clone(), b.clone()];
        Some(Self { bodies: [first, second], shapes, lost: [one, two], blend })
    }

    /// From the middle of the first solid to that of the second.
    fn apart<T: Scalar>(&self, seen: &Frame<T>) -> Vector<T> {
        let [first, second] = &self.bodies;
        sub(&seen.point(&constant(second.middle())), &constant(first.middle()))
    }

    /// The direction in which they overlap least, with the gap along it.
    fn way<T: Scalar>(&self, seen: &Frame<T>, hold: Hold<T>) -> Option<Way<T>> {
        let apart = held(self.apart(seen), hold);
        let back = transposed(&seen.rotation);
        let mut search = Search { pair: self, seen, back, apart, best: None };
        search.begin(hold);
        // All directions of blocks are tried in one round.
        let simple = |own: &Body| match own {
            Body::Flat(own) => own.directions().len() <= FEW,
            Body::Round { .. } => false,
        };
        if self.bodies.iter().all(simple) {
            search.refine(None, hold);
            return search.best;
        }
        // The best direction near one of them is not always the best of all, so
        // that others are tried from other places. Two hulls have the most.
        search.refine(None, hold);
        let hulls = self.bodies.iter().filter(|own| own.is_hull()).count();
        let flat = self.bodies.iter().all(|own| matches!(own, Body::Flat(_)));
        let other = search.beyond(BEYOND, hold);
        search.refine(Some(other), hold);
        if flat {
            let middle = directed(&search.apart.clone(), hold).0;
            search.refine(Some(middle), hold);
        }
        search.refine(None, hold);
        if hulls == 2 {
            let other = search.beyond(NEARBY, hold);
            search.refine(Some(other), hold);
            search.refine(None, hold);
        }
        search.climb(hold);
        search.best
    }

    /// The forces between them. `seen` is the second solid as the first one
    /// sees it, and `speed` its motion relative to the first one, measured at
    /// the origin of the first one.
    pub fn act<T: Scalar>(
        &self,
        seen: &Frame<T>,
        speed: &Spatial<T>,
        contact: &Contact,
        hold: Hold<T>,
    ) -> Act<T> {
        let none = || T::from(0.0);
        let Some(Way { a, b, gap }) = self.way(seen, hold) else {
            let load = Spatial::zero();
            return Act { gap: none(), push: none(), rub: zero(), load };
        };
        let tips = self.rims(seen, (&a, &b), hold);
        let a = self.steadied(seen, &a, &b, hold);
        let b = held(times(&transposed(&seen.rotation), &a), hold);
        // No place is deeper than the solids overlap.
        let most = hold(-gap.clone());
        let mut points = self.points(seen, (&a, &b), &most, hold);
        points.extend(tips.into_iter().map(|(place, weight)| (place, most.clone(), weight)));
        // The solids push each other with the force of the largest depth, which
        // the places share. A small patch that is level pushes as much as a
        // large one, so that nothing jumps when the patch changes.
        let mut sum = T::from(TINY * TINY);
        for (_, depth, weight) in &points {
            sum = hold(sum + depth.clone() * depth.clone() * weight.clone());
        }
        let whole = hold(T::from(contact.stiffness) * most);
        let (mut push, mut rub, mut load) = (none(), zero(), Spatial::zero());
        for (place, depth, weight) in points {
            let share = hold(depth.clone() * depth * weight / sum.clone());
            let speed = held(speed.velocity_at(&place), hold);
            let opening = hold(dot(&a, &speed));
            let braked = T::from(1.0) - T::from(contact.braking) * opening.clone();
            let force = whole.clone() * share * larger(&braked, &none());
            let force = hold(force);
            let mut own = scale(&a, &force);
            if contact.static_friction > 0.0 {
                let sliding = held(sub(&speed, &scale(&a, &opening)), hold);
                let factor = hold(contact.rub(&force, &sliding));
                let own_rub = held(scale(&sliding, &factor), hold);
                rub = held(add(&rub, &own_rub), hold);
                own = add(&own, &own_rub);
            }
            push = hold(push + force);
            let own = Spatial::pull(&place, held(own, hold));
            let Spatial { angular, linear } = load.plus(&own);
            load = Spatial { angular: held(angular, hold), linear: held(linear, hold) };
        }
        Act { push, rub, load, gap }
    }

    /// Places on the rims of cylinders that are farthest in the direction of the
    /// contact, with small weights. A rim that crosses an edge touches it in one
    /// point, where the least error of the direction decides whether sides
    /// overlap. The weights vanish for a cylinder that lies or stands.
    fn rims<T: Scalar>(
        &self,
        seen: &Frame<T>,
        (a, b): (&Vector<T>, &Vector<T>),
        hold: Hold<T>,
    ) -> Vec<(Vector<T>, T)> {
        let back = b.clone().map(|x| -x);
        let [first, second] = &self.bodies;
        let ends = add(&first.tip(a, hold), &seen.point(&second.tip(&back, hold)));
        // Solids that overlap push each other in any case, even if rounding
        // puts all places beside each other.
        let last = held(scale(&ends, &T::from(0.5)), hold);
        let mut found = vec![(last, T::from(1e-6 * self.blend))];
        for (body, way, is_second) in [(&self.bodies[0], a, false), (&self.bodies[1], &back, true)]
        {
            let Some([radius, _]) = body.rim() else { continue };
            let tip = body.tip(way, hold);
            let place = if is_second { held(seen.point(&tip), hold) } else { tip };
            let steep = way[2].clone() * way[2].clone();
            let weight = steep.clone() * (T::from(1.0) - steep) * T::from(4e-4 * radius);
            found.push((place, hold(weight)));
        }
        found
    }

    /// Where two sides lie flat on each other, many directions are almost as
    /// good as the best one, which changes with every little tilt. Friction is
    /// so steep that it would feel that. The normal of the first side takes
    /// their place until the tilt is larger, or that of the second one, or the
    /// shortest way between axes that are parallel.
    fn steadied<T: Scalar>(
        &self,
        seen: &Frame<T>,
        a: &Vector<T>,
        b: &Vector<T>,
        hold: Hold<T>,
    ) -> Vector<T> {
        let back = b.clone().map(|x| -x);
        let [first, second] = &self.bodies;
        let mut way = a.clone();
        if let (Body::Round { .. }, Body::Round { .. }) = (first, second) {
            let axis = [0, 1, 2].map(|k| seen.rotation[k][2].clone());
            let across = [axis[0].clone(), axis[1].clone(), T::from(0.0)];
            let crossed = hold(tilted(&dot(&across, &across)));
            let [x, y, _] = seen.position.clone();
            let (out, _) = directed(&[x, y, T::from(0.0)], hold);
            way = drawn(&way, &out, Some(crossed), hold);
        }
        if let Some(normal) = second.flat_side(&back, hold) {
            let normal = seen.direction(&normal).map(|x| -x);
            way = drawn(&way, &normal, None, hold);
        }
        if let Some(normal) = first.flat_side(a, hold) {
            way = drawn(&way, &normal, None, hold);
        }
        way
    }

    /// Places that can carry a force, with their depths and weights.
    fn points<T: Scalar>(
        &self,
        seen: &Frame<T>,
        (a, b): (&Vector<T>, &Vector<T>),
        most: &T,
        hold: Hold<T>,
    ) -> Vec<(Vector<T>, T, T)> {
        let back = b.clone().map(|x| -x);
        let away = a.clone().map(|x| -x);
        let first = self.bodies[0].patches(a, hold);
        let second: Vec<Patch<T>> = self.bodies[1].patches(&back, hold);
        let second: Vec<Patch<T>> =
            second.into_iter().map(|own| own.seen_from(seen, hold)).collect();
        let mut found = Vec::new();
        for one in &first {
            for two in &second {
                let both = hold(one.weight.clone() * two.weight.clone());
                for (own, other, out) in [(one, two, &away), (two, one, a)] {
                    // The outline of an area does not matter to a line on it.
                    if own.wide && !other.wide {
                        continue;
                    }
                    for line in &own.lines {
                        let (ends, weight) = clipped(line, &other.bounds, self.blend, hold);
                        let weight = hold(weight * both.clone());
                        for end in ends {
                            let depth = hold(other.depth(&end, out));
                            let depth = hold(larger(&smaller(&depth, most), &T::from(0.0)));
                            found.push((end, depth, weight.clone()));
                        }
                    }
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests;
