//! The parts of solids that face each other.

use std::array::from_fn;

use super::{
    END, FEW, Hold, LINE, Line, NEWTON, TINY, TOUCHING, directed, held, larger, pick, sign, size,
    smaller,
};
use crate::contact::Shape;
use crate::math::{
    Frame, Scalar, Vector, add, constant, cross, dot, length, scale, sub, unit, zero,
};
use crate::polytope::Polytope;

#[derive(Debug, Clone)]
pub(super) enum Body {
    Flat(Box<Polytope>),
    /// Around the axis z: a cylinder, or one with half balls on its ends.
    Round {
        radius: f64,
        half: f64,
        capsule: bool,
    },
}

/// A side as it faces the other solid.
#[derive(Debug, Clone)]
pub(super) struct Side<T> {
    pub(super) ring: Vec<Vector<T>>,
    /// Along the edges, with length one.
    pub(super) edges: Vec<Vector<T>>,
    pub(super) lengths: Vec<T>,
    /// Above zero for an edge that is not there, since sides have different
    /// numbers of edges.
    pub(super) absent: Vec<T>,
    pub(super) normal: Vector<T>,
}

/// The part of a solid that faces the other one.
#[derive(Debug, Clone)]
pub(super) struct Patch<T> {
    /// Edges, or the line on which something round touches.
    pub(super) lines: Vec<([Vector<T>; 2], T)>,
    /// What bounds the part: a direction outwards, a place, and how far beyond
    /// it the boundary is.
    pub(super) bounds: Vec<(Vector<T>, Vector<T>, T)>,
    /// A plane on its surface.
    pub(super) normal: Vector<T>,
    pub(super) place: Vector<T>,
    /// Whether it has an area, and not only a line.
    pub(super) wide: bool,
    /// One if this is what faces the other solid, or zero.
    pub(super) weight: T,
}

impl<T: Scalar> Patch<T> {
    /// The same as another frame sees it.
    pub(super) fn seen_from(self, outer: &Frame<T>, hold: Hold<T>) -> Self {
        let point = |p: &Vector<T>, hold: Hold<T>| held(outer.point(p), hold);
        let turned = |v: &Vector<T>, hold: Hold<T>| held(outer.direction(v), hold);
        let lines = self
            .lines
            .iter()
            .map(|([a, b], length)| ([point(a, hold), point(b, hold)], length.clone()));
        let lines = lines.collect();
        let bounds = self
            .bounds
            .iter()
            .map(|(out, at, by)| (turned(out, hold), point(at, hold), by.clone()));
        let bounds = bounds.collect();
        Self {
            lines,
            bounds,
            normal: turned(&self.normal, hold),
            place: point(&self.place, hold),
            ..self
        }
    }

    /// How far a point is behind the surface, measured along a direction.
    pub(super) fn depth(&self, point: &Vector<T>, out: &Vector<T>) -> T {
        let steep = larger(&dot(&self.normal, out), &T::from(0.1));
        dot(&self.normal, &sub(&self.place, point)) / steep
    }
}

impl Body {
    pub(super) fn new(shape: &Shape) -> Option<(Self, f64)> {
        match shape {
            Shape::Block { size } => Some((Self::Flat(Box::new(Polytope::block(size)?)), 0.0)),
            Shape::Hull { corners } => {
                let (own, lost) = Polytope::new(corners, TOUCHING)?;
                Some((Self::Flat(Box::new(own)), lost))
            }
            Shape::Cylinder { radius, height } | Shape::Capsule { radius, height } => {
                let capsule = matches!(shape, Shape::Capsule { .. });
                Some((Self::Round { radius: *radius, half: 0.5 * height, capsule }, 0.0))
            }
            Shape::Plane | Shape::Sphere { .. } | Shape::Mesh(_) => None,
        }
    }

    /// The largest distance from the middle.
    pub(super) fn scale(&self) -> f64 {
        match self {
            Self::Flat(own) => {
                let far = own.corners.iter().map(|p| length(&sub(p, &own.middle)));
                far.fold(0.0, f64::max)
            }
            Self::Round { radius, half, .. } => radius.max(*half),
        }
    }

    pub(super) fn middle(&self) -> Vector {
        match self {
            Self::Flat(own) => own.middle,
            Self::Round { .. } => [0.0; 3],
        }
    }

    /// How far it reaches in a direction of length one.
    pub(super) fn reach<T: Scalar>(&self, way: &Vector<T>, hold: Hold<T>) -> T {
        match self {
            Self::Flat(own) => {
                if let Some(half) = own.block {
                    let [x, y, z] = from_fn(|k| hold(size(&way[k]) * T::from(half[k])));
                    return hold(x + y + z);
                }
                let mut most = T::from(f64::MIN);
                for corner in &own.corners {
                    let next = hold(dot(&constant(*corner), way));
                    most = hold(larger(&most, &next));
                }
                most
            }
            Self::Round { radius, half, capsule } => {
                let along = size(&way[2]) * T::from(*half);
                let square = way[0].clone() * way[0].clone() + way[1].clone() * way[1].clone();
                let across = if *capsule {
                    T::from(*radius)
                } else {
                    (square + T::from(TINY)).sqrt() * T::from(*radius)
                };
                hold(along + across)
            }
        }
    }

    /// The corner that is farthest in a direction.
    pub(super) fn tip<T: Scalar>(&self, way: &Vector<T>, hold: Hold<T>) -> Vector<T> {
        match self {
            Self::Flat(own) => {
                if let Some(half) = own.block {
                    return from_fn(|k| hold(sign(&way[k]) * T::from(half[k])));
                }
                let (mut most, mut found) = (T::from(f64::MIN), zero());
                for corner in &own.corners {
                    let corner = constant(*corner);
                    let next = hold(dot(&corner, way));
                    let better = hold(next.clone() - most.clone());
                    found = held(pick(&better, &corner, &found), hold);
                    most = hold(better.if_positive_quietly(next, most));
                }
                found
            }
            Self::Round { radius, half, capsule } => {
                let radius = if *capsule { 0.0 } else { *radius };
                let flat = [way[0].clone(), way[1].clone(), T::from(0.0)];
                let (out, _) = directed(&flat, hold);
                let [x, y, _] = scale(&out, &T::from(radius));
                [x, y, hold(sign(&way[2]) * T::from(*half))]
            }
        }
    }

    /// The edges near the place that is farthest in a direction, each with a
    /// point on it: those that meet in the farthest corner, and those around the
    /// side there. All directions at once if there are few.
    pub(super) fn lines<T: Scalar>(&self, way: &Vector<T>, hold: Hold<T>) -> [Vec<Line<T>>; 2] {
        match self {
            Self::Flat(own) => {
                let all = own.directions();
                if all.len() <= FEW {
                    let tip = self.tip(way, hold);
                    let all = all.into_iter().map(|own| (tip.clone(), constant(own)));
                    return [all.collect(), Vec::new()];
                }
                let side = facing(own, way, hold);
                [star(own, way, hold), side.ring.into_iter().zip(side.edges).collect()]
            }
            Self::Round { capsule, .. } => {
                let mut found = vec![(zero(), constant([0.0, 0.0, 1.0]))];
                if !capsule {
                    // The rim runs like this where it is nearest.
                    let around = [-way[1].clone(), way[0].clone(), T::from(0.0)];
                    found.push((self.tip(way, hold), directed(&around, hold).0));
                }
                [found, Vec::new()]
            }
        }
    }

    pub(super) fn block_edges<T: Scalar>(&self) -> Vec<Line<T>> {
        let Self::Flat(own) = self else { return Vec::new() };
        let edges = own.edges.iter().filter(|_| own.block.is_some());
        let line = |[a, b]: &[usize; 2]| {
            let (from, to) = (own.corners[*a], own.corners[*b]);
            let along = unit(&sub(&to, &from)).unwrap_or_default();
            (constant(from), constant(along))
        };
        edges.map(line).collect()
    }

    /// The corners of a block, which cost little to try, or nothing.
    pub(super) fn block_corners<T: Scalar>(&self) -> Vec<Vector<T>> {
        match self {
            Self::Flat(own) if own.block.is_some() => {
                own.corners.iter().map(|corner| constant(*corner)).collect()
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn is_hull(&self) -> bool {
        matches!(self, Self::Flat(own) if own.block.is_none())
    }

    /// The radius and half the length of a solid with a rim.
    pub(super) fn rim(&self) -> Option<[f64; 2]> {
        match self {
            Self::Round { radius, half, capsule: false } => Some([*radius, *half]),
            _ => None,
        }
    }

    /// The normal of the flat side that faces a direction best, if there is any.
    pub(super) fn flat_side<T: Scalar>(&self, way: &Vector<T>, hold: Hold<T>) -> Option<Vector<T>> {
        match self {
            Self::Flat(own) => Some(match own.block {
                Some(half) => block_side(&half, way, hold).normal,
                None => facing(own, way, hold).normal,
            }),
            Self::Round { capsule: true, .. } => None,
            Self::Round { .. } => Some([T::from(0.0), T::from(0.0), hold(sign(&way[2]))]),
        }
    }

    /// The parts that can face the other solid, which is in a direction.
    pub(super) fn patches<T: Scalar>(&self, way: &Vector<T>, hold: Hold<T>) -> Vec<Patch<T>> {
        match self {
            Self::Flat(own) => {
                let side = match own.block {
                    Some(half) => block_side(&half, way, hold),
                    None => facing(own, way, hold),
                };
                vec![side.patch(way, T::from(1.0), hold)]
            }
            Self::Round { radius, half, capsule } => {
                let flat = [way[0].clone(), way[1].clone(), T::from(0.0)];
                let (out, square) = directed(&flat, hold);
                let lies = hold(square - T::from(0.5));
                if *capsule {
                    return vec![rounded_line([*radius, *half], way, &out, &lies, hold)];
                }
                let yes = hold(lies.if_positive_quietly(T::from(1.0), T::from(0.0)));
                let no = hold(T::from(1.0) - yes.clone());
                let end = end_side([*radius, *half], way, hold);
                vec![line([*radius, *half], way, &out, yes, hold), end.patch(way, no, hold)]
            }
        }
    }
}

impl<T: Scalar> Side<T> {
    pub(super) fn patch(self, way: &Vector<T>, weight: T, hold: Hold<T>) -> Patch<T> {
        let count = self.ring.len();
        let next = |k: usize| self.ring[(k + 1) % count].clone();
        let lines = (0..count)
            .map(|k| ([self.ring[k].clone(), next(k)], self.lengths[k].clone()))
            .collect();
        let bounds = (0..count).map(|k| {
            let out = held(cross(&self.edges[k], way), hold);
            (out, self.ring[k].clone(), self.absent[k].clone())
        });
        let bounds = bounds.collect();
        let place = self.ring[0].clone();
        Patch { lines, bounds, normal: self.normal, place, wide: true, weight }
    }
}

/// The side of a block that faces a direction.
pub(super) fn block_side<T: Scalar>(half: &Vector, way: &Vector<T>, hold: Hold<T>) -> Side<T> {
    let own = from_fn::<_, 3, _>(|k| hold(size(&way[k])));
    let x_first =
        hold(smaller(&(own[0].clone() - own[1].clone()), &(own[0].clone() - own[2].clone())));
    let y_next = hold(own[1].clone() - own[2].clone());
    let mut choose = |list: [f64; 3], hold: Hold<T>| {
        let [x, y, z] = list.map(T::from);
        hold(x_first.clone().if_positive_quietly(x, y_next.clone().if_positive_quietly(y, z)))
    };
    let unit = |shift: usize, choose: &mut dyn FnMut([f64; 3], Hold<T>) -> T, hold: Hold<T>| {
        from_fn(|k| {
            let list = from_fn(|axis| if (axis + shift) % 3 == k { 1.0 } else { 0.0 });
            choose(list, hold)
        })
    };
    let axes: [Vector<T>; 3] = from_fn(|shift| unit(shift, &mut choose, hold));
    let sizes: Vector<T> = from_fn(|shift| choose(from_fn(|k| half[(k + shift) % 3]), hold));
    let facing = hold(sign(&dot(&axes[0], way)));
    let normal = held(scale(&axes[0], &facing), hold);
    // Turned over with the side, so that the order stays anticlockwise.
    let u = held(scale(&axes[1], &facing), hold);
    let v = axes[2].clone();
    let centre = held(scale(&normal, &sizes[0]), hold);
    let (along, up) = (held(scale(&u, &sizes[1]), hold), held(scale(&v, &sizes[2]), hold));
    let mut corner = |a: f64, b: f64| {
        let shift = add(&scale(&along, &T::from(a)), &scale(&up, &T::from(b)));
        held(add(&centre, &shift), hold)
    };
    let ring = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
    let back = |v: &Vector<T>| v.clone().map(|x| -x);
    let edges = vec![u.clone(), v.clone(), back(&u), back(&v)];
    let [long, wide] = [&sizes[1], &sizes[2]].map(|x| hold(T::from(2.0) * x.clone()));
    let lengths = vec![long.clone(), wide.clone(), long, wide];
    Side { ring, edges, lengths, absent: vec![T::from(0.0); 4], normal }
}

/// The edges that meet in the corner that is farthest in a direction.
pub(super) fn star<T: Scalar>(own: &Polytope, way: &Vector<T>, hold: Hold<T>) -> Vec<Line<T>> {
    let neighbours: Vec<Vec<Vector>> = (0..own.corners.len())
        .map(|k| {
            let other = own.edges.iter().filter_map(|[a, b]| match k {
                k if k == *a => Some(*b),
                k if k == *b => Some(*a),
                _ => None,
            });
            let along = |j: usize| unit(&sub(&own.corners[j], &own.corners[k]));
            other.filter_map(along).collect()
        })
        .collect();
    let most = neighbours.iter().map(Vec::len).max().unwrap_or(0);
    let mut best = T::from(f64::MIN);
    let (mut place, mut found) = (zero(), vec![zero(); most]);
    for (corner, edges) in own.corners.iter().zip(&neighbours) {
        let corner = constant(*corner);
        let height = hold(dot(&corner, way));
        let better = hold(height.clone() - best.clone());
        best = hold(better.clone().if_positive_quietly(height, best));
        place = held(pick(&better, &corner, &place), hold);
        for (k, old) in found.iter_mut().enumerate() {
            let new = constant(edges.get(k).copied().unwrap_or_default());
            *old = held(pick(&better, &new, old), hold);
        }
    }
    found.into_iter().map(|along| (place.clone(), along)).collect()
}

/// The largest two of at least two numbers.
pub(super) fn two_largest<T: Scalar>(list: &mut dyn Iterator<Item = &T>, hold: Hold<T>) -> [T; 2] {
    let mut most = [(); 2].map(|()| list.next().cloned().unwrap_or_else(|| T::from(0.0)));
    most = [hold(larger(&most[0], &most[1])), hold(smaller(&most[0], &most[1]))];
    for next in list {
        let rest = hold(smaller(&most[0], next));
        most = [hold(larger(&most[0], next)), hold(larger(&most[1], &rest))];
    }
    most
}

/// The side of a solid that faces a direction and has its farthest two corners,
/// since an edge between them may be what touches.
pub(super) fn facing<T: Scalar>(own: &Polytope, way: &Vector<T>, hold: Hold<T>) -> Side<T> {
    let most = own.sides.iter().map(|side| side.ring.len()).max().unwrap_or(0);
    let heights: Vec<T> =
        own.corners.iter().map(|corner| hold(dot(&constant(*corner), way))).collect();
    let highest = two_largest(&mut heights.iter(), hold);
    let span = own.corners.iter().map(|p| length(&sub(p, &own.middle)));
    let steep = 100.0 / span.fold(0.0, f64::max);
    // For each side its numbers in one list, so that they are chosen together.
    let numbers = |side: &crate::polytope::Side| {
        let mut list = side.normal.to_vec();
        for k in 0..most {
            let count = side.ring.len();
            let (from, to) = (own.corners[side.ring[k.min(count - 1)]], side.ring[(k + 1) % count]);
            let way = sub(&own.corners[to], &from);
            let is_there = k < count;
            let along = unit(&way).filter(|_| is_there).unwrap_or_default();
            list.extend(from);
            list.extend(along);
            list.push(if is_there { length(&way) } else { 0.0 });
            list.push(if is_there { 0.0 } else { 1.0 });
        }
        list
    };
    let mut best = T::from(f64::MIN);
    let mut chosen: Vec<T> = vec![T::from(0.0); 3 + 8 * most];
    for side in &own.sides {
        let top = two_largest(&mut side.ring.iter().map(|corner| &heights[*corner]), hold);
        let missing = highest[0].clone() - top[0].clone() + highest[1].clone() - top[1].clone();
        let missing = missing * T::from(steep);
        let score = hold(dot(&constant(side.normal), way) - missing);
        let better = hold(score.clone() - best.clone());
        best = hold(better.clone().if_positive_quietly(score, best));
        for (old, new) in chosen.iter_mut().zip(numbers(side)) {
            *old = hold(better.clone().if_positive_quietly(T::from(new), old.clone()));
        }
    }
    let at = |k: usize| from_fn(|i| chosen[k + i].clone());
    let each = || (0..most).map(|k| 3 + 8 * k);
    let mut ring: Vec<Vector<T>> = each().map(at).collect();
    // The last edge returns to the first corner. One that is missing stays there.
    for k in 1..most {
        let absent = chosen[3 + 8 * k + 7].clone();
        ring[k] = held(pick(&absent, &ring[0], &ring[k]), hold);
    }
    Side {
        ring,
        edges: each().map(|k| at(k + 3)).collect(),
        lengths: each().map(|k| chosen[k + 6].clone()).collect(),
        absent: each().map(|k| chosen[k + 7].clone()).collect(),
        normal: at(0),
    }
}

/// The end of a cylinder as a polygon with a corner where it is lowest.
pub(super) fn end_side<T: Scalar>(
    [radius, half]: [f64; 2],
    way: &Vector<T>,
    hold: Hold<T>,
) -> Side<T> {
    let up = hold(sign(&way[2]));
    // Which way a level end is turned does not matter much.
    let lowest = [way[0].clone() + T::from(1e-4), way[1].clone(), T::from(0.0)];
    let ([x, y, _], _) = directed(&lowest, hold);
    let step = std::f64::consts::TAU / crate::float(END);
    let mut turned = |angle: f64, size: f64, z: T| {
        // Anticlockwise as seen from outside.
        let (sin, cos) = (T::from(size * angle.sin()) * up.clone(), T::from(size * angle.cos()));
        let sin = hold(sin);
        [
            hold(x.clone() * cos.clone() - y.clone() * sin.clone()),
            hold(y.clone() * cos + x.clone() * sin),
            z,
        ]
    };
    let top = up.clone() * T::from(half);
    let angles = (0..END).map(|k| step * crate::float(k));
    let ring = angles.clone().map(|angle| turned(angle, radius, top.clone())).collect();
    let quarter = std::f64::consts::FRAC_PI_2;
    let edges = angles.map(|a| turned(a + 0.5 * step + quarter, 1.0, T::from(0.0))).collect();
    let length = 2.0 * radius * (0.5 * step).sin();
    Side {
        ring,
        edges,
        lengths: vec![T::from(length); END],
        absent: vec![T::from(0.0); END],
        normal: [T::from(0.0), T::from(0.0), up],
    }
}

/// What bounds a lying line: its ends and a small width.
pub(super) fn line_bounds<T: Scalar>(
    [radius, half]: [f64; 2],
    way: &Vector<T>,
    out: &Vector<T>,
    hold: Hold<T>,
) -> Vec<(Vector<T>, Vector<T>, T)> {
    let axis = constant([0.0, 0.0, 1.0]);
    // Seen along the direction of the contact.
    let along = held(sub(&axis, &scale(way, &way[2])), hold);
    let across = held(cross(&axis, out), hold);
    let back = |v: &Vector<T>| v.clone().map(|x| -x);
    let end = |side: f64| add(&scale(&axis, &T::from(side * half)), &scale(out, &T::from(radius)));
    let width = T::from(LINE * radius);
    vec![
        (along.clone(), held(end(1.0), hold), T::from(0.0)),
        (back(&along), held(end(-1.0), hold), T::from(0.0)),
        (across.clone(), held(end(0.0), hold), width.clone()),
        (back(&across), held(end(0.0), hold), width),
    ]
}

/// The line on which a cylinder lies.
pub(super) fn line<T: Scalar>(
    [radius, half]: [f64; 2],
    way: &Vector<T>,
    out: &Vector<T>,
    weight: T,
    hold: Hold<T>,
) -> Patch<T> {
    let bounds = line_bounds([radius, half], way, out, hold);
    let ends = [bounds[1].1.clone(), bounds[0].1.clone()];
    let place = bounds[2].1.clone();
    let lines = vec![(ends, T::from(2.0 * half))];
    Patch { lines, bounds, normal: out.clone(), place, wide: false, weight }
}

/// The same for a capsule, which can also stand on an end.
pub(super) fn rounded_line<T: Scalar>(
    [radius, half]: [f64; 2],
    way: &Vector<T>,
    out: &Vector<T>,
    is_lying: &T,
    hold: Hold<T>,
) -> Patch<T> {
    let shift = held(scale(way, &T::from(radius)), hold);
    let mut end = |z: T| {
        let own = [T::from(0.0), T::from(0.0), z];
        held(add(&own, &shift), hold)
    };
    let ends = [end(T::from(-half)), end(T::from(half))];
    let top = end(sign(&way[2]) * T::from(half));
    let lying = line_bounds([radius, half], way, out, hold);
    let side = [T::from(1.0), T::from(0.0), T::from(0.0)];
    let (u, _) = directed(&sub(&side, &scale(way, &way[0])), hold);
    let v = held(cross(way, &u), hold);
    let back = |v: &Vector<T>| v.clone().map(|x| -x);
    let standing = [u.clone(), back(&u), v.clone(), back(&v)];
    let width = T::from(LINE * radius);
    let bounds = lying.into_iter().zip(standing).map(|((out, place, by), other)| {
        (
            held(pick(is_lying, &out, &other), hold),
            held(pick(is_lying, &place, &top), hold),
            hold(is_lying.clone().if_positive_quietly(by, width.clone())),
        )
    });
    let bounds: Vec<_> = bounds.collect();
    let place = bounds[2].1.clone();
    let normal = held(pick(is_lying, out, way), hold);
    let lines = vec![(ends, T::from(2.0 * half))];
    Patch { lines, bounds, normal, place, wide: false, weight: T::from(1.0) }
}

/// The ends of the piece of a line that is within some bounds, and the weight
/// of the piece.
pub(super) fn clipped<T: Scalar>(
    ([from, to], length): &([Vector<T>; 2], T),
    bounds: &[(Vector<T>, Vector<T>, T)],
    blend: f64,
    hold: Hold<T>,
) -> ([Vector<T>; 2], T) {
    let number = |x: f64| T::from(x);
    let (mut first, mut last) = (number(0.0), number(1.0));
    for (out, place, by) in bounds {
        let [start, end] = [from, to].map(|p| hold(dot(out, &sub(p, place)) - by.clone()));
        let fall = hold(start.clone() - end.clone());
        let middle = hold((start + end) * number(0.5));
        // The part of the line that is outside, and whether it is at the
        // beginning. A line along the boundary loses a part at each end, so
        // that nothing jumps when it turns a little.
        let steep = larger(&size(&fall), &number(blend));
        let outside = hold(larger(&(number(0.5) + middle / steep), &number(0.0)));
        let side = number(0.5) + fall * number(0.5 / blend);
        let side = hold(larger(&smaller(&side, &number(1.0)), &number(0.0)));
        let entering = hold(outside.clone() * side.clone());
        let leaving = hold(number(1.0) - outside * (number(1.0) - side));
        first = hold(larger(&first, &entering));
        last = hold(smaller(&last, &leaving));
    }
    let span = hold(last.clone() - first.clone());
    let first = hold(smaller(&first, &number(1.0)));
    let last = hold(larger(&last, &number(0.0)));
    let (inside, missing) =
        (hold(larger(&span, &number(0.0))), hold(smaller(&span, &number(0.0)) * number(1e4)));
    // A piece that has just vanished keeps a trace of weight. It carries the
    // force if nothing else does, such as where a rounded end meets an edge.
    let trace = number(1e-4) / (number(1.0) + missing.clone() * missing);
    let weight = hold(length.clone() * (inside.clone() + trace));
    let middle = hold((first + last) * number(0.5));
    let along = held(sub(to, from), hold);
    let mut at = |side: f64| {
        let part = hold(middle.clone() + inside.clone() * number(0.5 * side));
        held(add(from, &scale(&along, &part)), hold)
    };
    ([at(-1.0), at(1.0)], weight)
}

/// The direction at right angles to a line in which it is nearest to the rim at
/// an end of a cylinder, or deepest within it, away from the cylinder.
///
/// Seen along the line, the rim is an ellipse and the line is a point. With
/// half axes `a > b`, the nearest place of the ellipse to the point `(x, y)` is
/// at `(a cos f, b sin f)` with `cos f = a x / (c + t)` and `sin f = b y / t`,
/// where `c = a^2 - b^2`. The number `t` for which the sum of their squares is
/// one is the root of a function that is almost a straight line, so that a few
/// steps of Newton's method are exact, however flat the ellipse is.
pub(super) fn beside_rim<T: Scalar>(
    [radius, half]: [f64; 2],
    end: f64,
    (place, along): &Line<T>,
    hold: Hold<T>,
) -> Vector<T> {
    let axis: Vector<T> = constant([0.0, 0.0, 1.0]);
    let (level, _) = directed(&cross(&axis, along), hold);
    // Leans to the side of the end.
    let (steep, _) = directed(&scale(&sub(&axis, &scale(along, &along[2])), &T::from(end)), hold);
    let from = sub(place, &constant([0.0, 0.0, end * half]));
    let (x, y) = (hold(dot(&from, &level)), hold(dot(&from, &steep)));
    // Lengths in radii. A place in the plane of the rim, or a rim seen from its
    // side, is moved by what does not matter.
    let part = T::from(1.0 / radius);
    let least = T::from(1e-9);
    let (x, deep) = (hold(x * part.clone()), hold(y * part));
    let y = hold(larger(&size(&deep), &least));
    let flat = hold(larger(&size(&along[2]), &least));
    let rest = hold(T::from(1.0) - flat.clone() * flat.clone());
    // For a place on the inner side of the rim, the way out is on the other
    // side than the nearest place.
    let turn = sign(&deep);
    let far = hold(size(&x));
    let high = hold(flat * y.clone());
    let squares = [&far, &high].map(|x| hold(x.clone() * x.clone()));
    let most = hold(turn.clone().if_positive_quietly(T::from(1e9), rest.clone() * T::from(0.999)));
    let first = turn.clone().if_positive_quietly(far - rest.clone(), high.clone());
    let mut t = hold(smaller(&larger(&first, &high), &most));
    for _ in 0..NEWTON {
        let wide = hold(T::from(1.0) / (rest.clone() + turn.clone() * t.clone()));
        let tall = hold(T::from(1.0) / t.clone());
        let one = hold(squares[0].clone() * wide.clone() * wide.clone());
        let two = hold(squares[1].clone() * tall.clone() * tall.clone());
        let square = hold(one.clone() + two.clone());
        let slope = hold(one * wide * turn.clone() + two * tall);
        let error = square.clone() * (square.sqrt() - T::from(1.0));
        let next = t.clone() + error / larger(&slope, &T::from(1e-12));
        t = hold(smaller(&larger(&next, &high), &most));
    }
    let across = hold(x / (rest + turn * t.clone()));
    let up = hold(y / t);
    directed(&add(&scale(&level, &across), &scale(&steep, &up)), hold).0
}
