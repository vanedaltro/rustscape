//! The direction in which two solids overlap least.

use std::array::from_fn;

use super::sides::{Body, beside_rim};
use super::{
    BEYOND, Hold, Line, NEWTON, PARALLEL, Pair, TILT, TINY, Way, directed, held, larger, nearest,
    pick, sign, size, smaller,
};
use crate::contact::near_ball;
use crate::math::{
    Frame, Matrix, Scalar, Vector, add, constant, cross, dot, scale, sub, times, zero,
};

/// The search for the direction in which two solids overlap least.
pub(super) struct Search<'p, 'f, T> {
    pub(super) pair: &'p Pair,
    /// The second solid as the first one sees it, and the other way round.
    pub(super) seen: &'f Frame<T>,
    pub(super) back: Matrix<T>,
    /// From the middle of the first solid to that of the second.
    pub(super) apart: Vector<T>,
    pub(super) best: Option<Way<T>>,
}

impl<T: Scalar> Search<'_, '_, T> {
    /// Takes a direction if it is better. `real` is above zero if it exists.
    pub(super) fn take(&mut self, a: Vector<T>, b: Vector<T>, real: Option<T>, hold: Hold<T>) {
        let [first, second] = &self.pair.bodies;
        let back = b.clone().map(|x| -x);
        let reach = first.reach(&a, hold) + second.reach(&back, hold);
        let gap = hold(dot(&a, &self.seen.position) - reach);
        let new = Way { a, b, gap };
        let Some(old) = self.best.take() else {
            self.best = Some(new);
            return;
        };
        let mut better = hold(new.gap.clone() - old.gap.clone());
        if let Some(real) = real {
            better = hold(smaller(&better, &real));
        }
        self.best = Some(Way {
            a: held(pick(&better, &new.a, &old.a), hold),
            b: held(pick(&better, &new.b, &old.b), hold),
            gap: hold(better.if_positive_quietly(new.gap, old.gap)),
        });
    }

    /// A direction as the first solid sees it, or the opposite one.
    pub(super) fn along(&mut self, a: &Vector<T>, real: Option<T>, hold: Hold<T>) {
        let side = hold(sign(&dot(a, &self.apart)));
        let a = held(scale(a, &side), hold);
        let b = held(times(&self.back, &a), hold);
        self.take(a, b, real, hold);
    }

    /// The same, as the second solid sees it.
    pub(super) fn along_second(&mut self, b: &Vector<T>, real: Option<T>, hold: Hold<T>) {
        let a = held(self.seen.direction(b), hold);
        let side = hold(sign(&dot(&a, &self.apart)));
        let (a, b) = (held(scale(&a, &side), hold), held(scale(b, &side), hold));
        self.take(a, b, real, hold);
    }

    /// Normals of sides, and directions between places that are known at once.
    pub(super) fn begin(&mut self, hold: Hold<T>) {
        for which in [0, 1] {
            match &self.pair.bodies[which] {
                Body::Flat(own) if own.block.is_some() => {
                    for axis in 0..3 {
                        let own = constant(from_fn(|k| if k == axis { 1.0 } else { 0.0 }));
                        if which == 0 {
                            self.along(&own, None, hold);
                        } else {
                            self.along_second(&own, None, hold);
                        }
                    }
                }
                Body::Flat(own) => {
                    for side in &own.sides {
                        if which == 0 {
                            let a = constant(side.normal);
                            let b = held(times(&self.back, &a), hold);
                            self.take(a, b, None, hold);
                        } else {
                            let b = constant(side.normal.map(|x| -x));
                            let a = held(self.seen.direction(&b), hold);
                            self.take(a, b, None, hold);
                        }
                    }
                }
                Body::Round { half, capsule, .. } => {
                    let axis = constant([0.0, 0.0, 1.0]);
                    if which == 0 {
                        self.along(&axis, None, hold);
                    } else {
                        self.along_second(&axis, None, hold);
                    }
                    let other = constant(self.pair.bodies[1 - which].middle());
                    self.beside(which, &other, hold);
                    if *capsule {
                        for side in [-1.0, 1.0] {
                            self.at_end(which, side * half, hold);
                        }
                    }
                    self.at_edges(which, *half, hold);
                }
            }
        }
    }

    /// A place of one solid as the other one, with this number, sees it.
    pub(super) fn place_seen_by(&self, which: usize, place: &Vector<T>) -> Vector<T> {
        if which == 0 {
            self.seen.point(place)
        } else {
            times(&self.back, &sub(place, &self.seen.position))
        }
    }

    /// From the axis of a round solid straight to a place of the other one.
    pub(super) fn beside(&mut self, which: usize, place: &Vector<T>, hold: Hold<T>) {
        let [x, y, _] = held(self.place_seen_by(which, place), hold);
        let (out, square) = directed(&[x, y, T::from(0.0)], hold);
        let real = Some(hold(square - T::from(PARALLEL)));
        if which == 0 {
            self.along(&out, real, hold);
        } else {
            self.along_second(&out, real, hold);
        }
    }

    /// From the ball at an end of a capsule to the nearest place of the other
    /// solid.
    pub(super) fn at_end(&mut self, which: usize, height: f64, hold: Hold<T>) {
        let end = constant([0.0, 0.0, height]);
        let other = 1 - which;
        let place = held(self.place_seen_by(other, &end), hold);
        let away = match &self.pair.bodies[other] {
            Body::Flat(own) if own.block.is_none() => nearest(own, &place, hold).1,
            _ => {
                let ground = Frame::identity();
                let found = near_ball(&self.pair.shapes[other], &ground, &place, 0.0);
                found.map_or_else(|| constant([0.0, 0.0, 1.0]), |own| held(own.normal, hold))
            }
        };
        // There is none if the end is on the axis of another capsule.
        let real = Some(hold(dot(&away, &away) - T::from(0.5)));
        if other == 0 {
            self.along(&away, real, hold);
        } else {
            self.along_second(&away, real, hold);
        }
    }

    /// From the axis of a capsule straight to the nearest place on an edge of a
    /// hull. With those from its ends, this is the best direction as long as
    /// the axis is outside of the hull. All edges are looked at, since those near
    /// another good direction can be the wrong ones.
    fn at_edges(&mut self, which: usize, half: f64, hold: Hold<T>) {
        let Body::Flat(own) = &self.pair.bodies[1 - which] else { return };
        if own.block.is_some() {
            return;
        }
        let seen = |corner: &Vector| self.place_seen_by(which, &constant(*corner));
        let corners: Vec<Vector<T>> =
            own.corners.iter().map(|corner| held(seen(corner), hold)).collect();
        let (mut square, mut way) = (T::from(f64::MAX), zero());
        for [from, to] in &own.edges {
            let (from, along) = (&corners[*from], sub(&corners[*to], &corners[*from]));
            let [x, y, _] = held(along.clone(), hold);
            let bent = hold(x.clone() * x.clone() + y.clone() * y.clone() + T::from(TINY));
            let part = hold(-(from[0].clone() * x + from[1].clone() * y) / bent);
            let part = hold(smaller(&larger(&part, &T::from(0.0)), &T::from(1.0)));
            let [x, y, z] = held(add(from, &scale(&along, &part)), hold);
            let distance = hold(x.clone() * x.clone() + y.clone() * y.clone());
            // Beyond the axis, an end is nearer.
            let beside = T::from(half) - size(&z);
            let better = hold(smaller(&(square.clone() - distance.clone()), &beside));
            way = held(pick(&better, &[x, y, T::from(0.0)], &way), hold);
            square = hold(better.if_positive_quietly(distance, square));
        }
        let (out, square) = directed(&way, hold);
        let real = Some(hold(square - T::from(PARALLEL)));
        if which == 0 {
            self.along(&out, real, hold);
        } else {
            self.along_second(&out, real, hold);
        }
    }

    /// Directions at right angles to edges near the best direction.
    pub(super) fn refine(&mut self, from: Option<Vector<T>>, hold: Hold<T>) {
        let Some(best) = self.best.clone() else { return };
        let a = from.unwrap_or(best.a);
        let b = held(times(&self.back, &a), hold);
        let back = b.map(|x| -x);
        let bodies = &self.pair.bodies;
        let own = bodies[0].lines(&a, hold);
        let other = bodies[1].lines(&back, hold);
        let turned = |list: &Vec<Line<T>>, hold: Hold<T>| -> Vec<Vector<T>> {
            list.iter().map(|(_, along)| held(self.seen.direction(along), hold)).collect()
        };
        let second = [turned(&other[0], hold), turned(&other[1], hold)];
        for (one, two) in [(0, 0), (0, 1), (1, 0)] {
            for (_, along) in &own[one] {
                for across in &second[two] {
                    self.across(along, across, hold);
                }
            }
        }
        for (which, lines) in [(0, &other), (1, &own)] {
            let Some(rim) = bodies[which].rim() else { continue };
            // It costs little to try all edges of a block.
            let all = bodies[1 - which].block_edges();
            let lines = lines.iter().flatten().filter(|_| all.is_empty()).chain(&all);
            for (line, end) in lines.flat_map(|line| [(line, 1.0), (line, -1.0)]) {
                let place = held(self.place_seen_by(which, &line.0), hold);
                let along = held(self.turn_seen_by(which, &line.1), hold);
                let real = hold(T::from(1.0 - PARALLEL) - along[2].clone() * along[2].clone());
                let way = beside_rim(rim, end, &(place, along), hold);
                if which == 0 {
                    self.along(&way, Some(real), hold);
                } else {
                    self.along_second(&way, Some(real), hold);
                }
            }
        }
        if let (Some(one), Some(two)) = (bodies[0].rim(), bodies[1].rim()) {
            for ends in [[1.0, 1.0], [1.0, -1.0], [-1.0, 1.0], [-1.0, -1.0]] {
                self.two_rims([one, two], ends, hold);
            }
        }
        for (which, way, lines) in [(0, &back, &other), (1, &a, &own)] {
            if matches!(bodies[which], Body::Round { .. }) {
                let tip = bodies[1 - which].tip(way, hold);
                self.beside(which, &tip, hold);
                for corner in
                    lines[1].iter().map(|line| &line.0).chain(&bodies[1 - which].block_corners())
                {
                    self.beside(which, corner, hold);
                }
            }
        }
    }

    /// A direction turned towards the way from the farthest place of the first
    /// solid to that of the second one, in which the gap grows at first.
    pub(super) fn beyond(&self, by: f64, hold: Hold<T>) -> Vector<T> {
        let Some(Way { a, b, .. }) = &self.best else { return zero() };
        let [first, second] = &self.pair.bodies;
        let (from, back) = (first.tip(a, hold), b.clone().map(|x| -x));
        let to = held(self.seen.point(&second.tip(&back, hold)), hold);
        let (way, _) = directed(&sub(&to, &from), hold);
        directed(&add(a, &scale(&way, &T::from(by))), hold).0
    }

    /// Climbs from the axis of each of two cylinders to where their rims touch.
    /// Near an axis, the lowest place of the own rim turns quickly, so that the
    /// first tilt is towards the lowest place of the other one.
    pub(super) fn climb(&mut self, hold: Hold<T>) {
        let bodies = &self.pair.bodies;
        if bodies.iter().any(|own| own.rim().is_none()) {
            return;
        }
        for which in [0, 1] {
            let other = held(self.place_seen_by(which, &zero()), hold);
            let up = hold(sign(&other[2]));
            let axis = [T::from(0.0), T::from(0.0), up];
            let outside = held(self.turn_from(which, &axis), hold);
            let back = outside.map(|x| -x);
            let back = if which == 0 { times(&self.back, &back) } else { back };
            let tip = bodies[1 - which].tip(&held(back, hold), hold);
            let [x, y, _] = held(self.place_seen_by(which, &tip), hold);
            let (out, _) = directed(&[x, y, T::from(0.0)], hold);
            let way = directed(&add(&axis, &scale(&out, &T::from(TILT))), hold).0;
            let way = self.turn_from(which, &way);
            let side = if which == 0 { 1.0 } else { -1.0 };
            let mut way = held(way.map(|x| x * T::from(side)), hold);
            for _ in 0..NEWTON {
                way = self.settle(way, hold);
            }
        }
        for _ in 0..2 {
            let Some(best) = &self.best else { return };
            self.settle(best.a.clone(), hold);
        }
    }

    /// Improves a direction in which two rims touch. The gap along a direction
    /// has the slope and the curvature of the two circles, so that this is
    /// Newton's method for its largest value on the sphere of directions.
    pub(super) fn settle(&mut self, way: Vector<T>, hold: Hold<T>) -> Vector<T> {
        let (Some([first, _]), Some([second, _])) =
            (self.pair.bodies[0].rim(), self.pair.bodies[1].rim())
        else {
            return way;
        };
        let back = held(times(&self.back, &way), hold);
        let tip = self.pair.bodies[1].tip(&back.clone().map(|x| -x), hold);
        let between = held(sub(&self.seen.point(&tip), &self.pair.bodies[0].tip(&way, hold)), hold);
        let gap = hold(dot(&way, &between));
        let up = constant([0.0, 0.0, 1.0]);
        // Along the rims, and how much they are bent there.
        let bent = |radius: f64, square: T, hold: Hold<T>| {
            hold(T::from(radius) / (square + T::from(PARALLEL)).sqrt())
        };
        let (side, square) = directed(&cross(&up, &way), hold);
        let one = bent(first, square, hold);
        let (along, square) = directed(&cross(&self.seen.direction(&up), &way), hold);
        let two = bent(second, square, hold);
        let rise = held(cross(&way, &side), hold);
        let (cos, sin) = (hold(dot(&along, &side)), hold(dot(&along, &rise)));
        let (x, y) = (hold(dot(&between, &side)), hold(dot(&between, &rise)));
        let xx = hold(one + two.clone() * cos.clone() * cos.clone() + gap.clone());
        let xy = hold(two.clone() * cos * sin.clone());
        let yy = hold(two * sin.clone() * sin + gap);
        let whole = hold(xx.clone() * yy.clone() - xy.clone() * xy.clone());
        let part = hold(T::from(1.0) / larger(&whole, &T::from(PARALLEL)));
        let du = hold((yy * x.clone() - xy.clone() * y.clone()) * part.clone());
        let dv = hold((xx * y - xy * x) * part);
        // Far from the best direction, a step can be too long.
        let long = hold((du.clone() * du.clone() + dv.clone() * dv.clone() + T::from(TINY)).sqrt());
        let limit = hold(smaller(&T::from(1.0), &(T::from(BEYOND) / long)));
        let step = held(scale(&add(&scale(&side, &du), &scale(&rise, &dv)), &limit), hold);
        let (next, _) = directed(&add(&way, &step), hold);
        self.along(&next, Some(whole), hold);
        next
    }

    pub(super) fn across(&mut self, one: &Vector<T>, two: &Vector<T>, hold: Hold<T>) {
        let (normal, square) = directed(&cross(one, two), hold);
        let real = hold(square - T::from(PARALLEL));
        self.along(&normal, Some(real), hold);
    }

    /// A direction of the other solid as the one with this number sees it.
    pub(super) fn turn_seen_by(&self, which: usize, way: &Vector<T>) -> Vector<T> {
        if which == 0 { self.seen.direction(way) } else { times(&self.back, way) }
    }

    /// A direction of the solid with this number as the first one sees it.
    pub(super) fn turn_from(&self, which: usize, way: &Vector<T>) -> Vector<T> {
        if which == 0 { way.clone() } else { self.seen.direction(way) }
    }

    /// Where the rims of two cylinders cross, which is on the line in which the
    /// planes of their ends meet.
    pub(super) fn two_rims(&mut self, [one, two]: [[f64; 2]; 2], ends: [f64; 2], hold: Hold<T>) {
        let up = constant([0.0, 0.0, 1.0]);
        let axis = held(self.seen.direction(&up), hold);
        let heights = [ends[0] * one[1], ends[1] * two[1]].map(T::from);
        // The line has the point nearest to the axis of the first cylinder.
        let (along, _) = directed(&cross(&up, &axis), hold);
        let inwards = held(cross(&along, &up), hold);
        let centre = add(&self.seen.position, &scale(&axis, &heights[1]));
        let level = [T::from(0.0), T::from(0.0), heights[0].clone()];
        let rise = hold(dot(&axis, &sub(&centre, &level)));
        let slope = hold(dot(&axis, &inwards));
        let far = hold(rise * slope.clone() / (slope.clone() * slope + T::from(1e-12)));
        let half = T::from(one[0] * one[0]) - far.clone() * far.clone();
        let half = hold((larger(&half, &T::from(0.0)) + T::from(TINY)).sqrt());
        for side in [-1.0, 1.0] {
            let place =
                add(&scale(&inwards, &far), &scale(&along, &(half.clone() * T::from(side))));
            let place = held(add(&place, &level), hold);
            let first = cross(&up, &place);
            let second = cross(&axis, &sub(&place, &self.seen.position));
            let [first, second] = [first, second].map(|own| directed(&own, hold).0);
            self.across(&first, &second, hold);
        }
    }
}
