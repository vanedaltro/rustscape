//! Surfaces of faces: where a point of two parameters is, and which
//! parameters a point has.

use std::f64::consts::{FRAC_PI_2, PI};

use crate::curve::Curve;
use crate::spline::Net;
use crate::vector::{
    Axes, Count, Range, Vector, add, cross, distance, dot, length, real, scale, sub, unit,
};

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Plane(Axes),
    Cylinder {
        axes: Axes,
        radius: f64,
    },
    /// `radius` at the origin, which grows by `growth` for each metre along z.
    Cone {
        axes: Axes,
        radius: f64,
        growth: f64,
    },
    Sphere {
        axes: Axes,
        radius: f64,
    },
    /// `major` is negative for the inner part of one that cuts itself.
    Torus {
        axes: Axes,
        major: f64,
        minor: f64,
    },
    /// A curve that moves along a unit vector.
    Extrusion {
        curve: Curve,
        along: Vector,
    },
    /// A curve that turns about z.
    Revolution {
        axes: Axes,
        curve: Curve,
    },
    Net(Box<Net>),
}

/// A surface with the parameters u and v. At a pole, which is a certain v, all
/// u are one point. If only one of the two is periodic, it is u.
#[derive(Debug, Clone)]
pub(crate) struct Surface {
    pub kind: Kind,
    /// Whether u is the second parameter of the description, and v the first.
    /// The product of the derivatives then points to the other side.
    pub swapped: bool,
    /// The ranges in the order of the description.
    ranges: [Range; 2],
    /// The lowest and the highest v, where all of u is one point.
    pub poles: [Option<f64>; 2],
    /// The distance at which two points count as one.
    near: f64,
    /// How often all of it was searched for a point, because a guess did not
    /// lead there.
    searched: Count,
    /// How often this found nothing better.
    vain: Count,
}

/// How many searches of a whole surface may find nothing better than the guess
/// before there are no more. The edges of such a face are beside it.
const VAIN: u32 = 30;

/// The most places at which a net is compared with a cylinder.
const FITTED: usize = 4000;

/// The ends of a revolved curve on the axis, seen from a point beside it.
fn ends(
    curve: &Curve,
    axes: &Axes,
    beside: Option<Vector>,
    near: f64,
) -> (Range, [Option<f64>; 2]) {
    let range = curve.range();
    let far = |t: f64| {
        let [x, y, _] = axes.local(curve.eval(t).0);
        libm::hypot(x, y)
    };
    let start = if let Some(point) = beside {
        radial(curve, axes, point, None, range)
    } else {
        let (low, high) = (range.from.max(-1.0), range.to.min(1.0));
        let (low, high) = if range.to.is_finite() { (range.from, range.to) } else { (low, high) };
        let samples = (0..=64).map(|k| low + (high - low) * f64::from(k) / 64.0);
        samples.fold(low, |best, t| if far(t) > far(best) { t } else { best })
    };
    let [x, y, _] = axes.local(curve.eval(start).0);
    let side = |t: f64| {
        let [a, b, _] = axes.local(curve.eval(t).0);
        a * x + b * y
    };
    if side(start) <= 0.0 {
        return (range, [None; 2]);
    }
    // Steps away from the start until the curve is on the other side.
    let step = match curve {
        Curve::Spline(own) => (range.to - range.from) / (16.0 * real(own.breaks().len())),
        Curve::Ellipse { .. } => PI / 24.0,
        // Doubled below, because these have no end.
        _ => 1e-3 * (1.0 + start.abs()),
    };
    let find = |sign: f64| -> Option<f64> {
        let (mut from, mut width) = (start, step);
        for _ in 0..5000 {
            let mut to = from + sign * width;
            if !range.closed {
                to = to.clamp(range.from, range.to);
            } else if sign * (to - start) > range.to - range.from {
                return None;
            }
            if !to.is_finite() || to.abs() > 1e15 {
                return None;
            }
            if side(to) <= 0.0 {
                let (mut inside, mut outside) = (from, to);
                for _ in 0..200 {
                    let middle = f64::midpoint(inside, outside);
                    if side(middle) > 0.0 { inside = middle } else { outside = middle }
                }
                return (far(inside) <= 10.0 * near).then_some(inside);
            }
            if !range.closed && (to == range.from || to == range.to) {
                return (far(to) <= near).then_some(to);
            }
            if !matches!(curve, Curve::Spline(_) | Curve::Ellipse { .. }) {
                width *= 2.0;
            }
            from = to;
        }
        None
    };
    let poles = [find(-1.0), find(1.0)];
    let limits = match poles {
        [None, None] => range,
        [low, high] => {
            Range { from: low.unwrap_or(range.from), to: high.unwrap_or(range.to), closed: false }
        }
    };
    (limits, poles)
}

/// The parameter of a curve whose distance from an axis and height are those
/// of a point.
fn radial(curve: &Curve, axes: &Axes, point: Vector, guess: Option<f64>, limits: Range) -> f64 {
    let [x, y, z] = axes.local(point);
    curve.nearest_mapped([libm::hypot(x, y), z, 0.0], guess, limits, |point, slope| {
        let [x, y, z] = axes.local(point);
        let far = libm::hypot(x, y);
        let change = if far > 0.0 {
            (x * dot(slope, axes.x) + y * dot(slope, axes.y)) / far
        } else {
            libm::hypot(dot(slope, axes.x), dot(slope, axes.y))
        };
        ([far, z, 0.0], [change, dot(slope, axes.z), 0.0])
    })
}

impl Surface {
    /// `edges` are points around the face, which decide how a sphere is
    /// turned and which side of a cone is meant.
    pub fn new(mut kind: Kind, edges: &[Vector], near: f64) -> Self {
        let mut poles = [None; 2];
        let mut swapped = false;
        let ranges = match &mut kind {
            Kind::Plane(_) => [Range::ALL; 2],
            Kind::Cylinder { .. } => [Range::TURN, Range::ALL],
            Kind::Cone { axes, radius, growth } => {
                let radii = edges.iter().map(|point| *radius + axes.local(*point)[2] * *growth);
                if radii.sum::<f64>() < 0.0 {
                    let turned = Axes::new(axes.origin, Some(scale(axes.z, -1.0)), Some(axes.x));
                    (*axes, *radius) = (turned, -*radius);
                }
                let apex = -*radius / *growth;
                poles[usize::from(*growth < 0.0)] = Some(apex);
                let inside =
                    if *growth > 0.0 { (apex, f64::INFINITY) } else { (f64::NEG_INFINITY, apex) };
                [Range::TURN, Range { from: inside.0, to: inside.1, closed: false }]
            }
            Kind::Sphere { axes, .. } => {
                *axes = away(axes, edges);
                poles = [Some(-FRAC_PI_2), Some(FRAC_PI_2)];
                [Range::TURN, Range { from: -FRAC_PI_2, to: FRAC_PI_2, closed: false }]
            }
            Kind::Torus { major, minor, .. } => {
                if *major > *minor {
                    [Range::TURN; 2]
                } else {
                    let end = libm::acos((-*major / *minor).clamp(-1.0, 1.0));
                    poles = [Some(-end), Some(end)];
                    [Range::TURN, Range { from: -end, to: end, closed: false }]
                }
            }
            Kind::Extrusion { curve, .. } => [curve.range(), Range::ALL],
            Kind::Revolution { axes, curve } => {
                let far = |point: &Vector| {
                    let [x, y, _] = axes.local(*point);
                    libm::hypot(x, y)
                };
                let beside = edges.iter().copied().max_by(|a, b| far(a).total_cmp(&far(b)));
                let (limits, found) = ends(curve, axes, beside, near);
                poles = found;
                [Range::TURN, limits]
            }
            Kind::Net(net) => {
                let single = net.points_at.map(|[low, high]| low || high);
                let closed = net.ranges.map(|own| own.closed);
                swapped = if single[0] == single[1] { closed[1] && !closed[0] } else { single[0] };
                let way = usize::from(!swapped);
                let Range { from, to, .. } = net.ranges[way];
                let [low, high] = net.points_at[way];
                poles = [low.then_some(from), high.then_some(to)];
                net.ranges
            }
        };
        let (searched, vain) = (Count::default(), Count::default());
        Self { kind, swapped, ranges, poles, near, searched, vain }
    }

    /// How many steps of work it takes to find the parameters of a point.
    pub fn cost(&self) -> usize {
        match &self.kind {
            Kind::Net(net) => 2 * net.cost(),
            Kind::Extrusion { .. } | Kind::Revolution { .. } => 40,
            _ => 4,
        }
    }

    /// The steps that searches over all of it took so far.
    pub fn searches(&self) -> usize {
        let each = match &self.kind {
            Kind::Extrusion { curve, .. } | Kind::Revolution { curve, .. } => {
                6 * curve.breaks(self.ranges[0].from, self.ranges[0].to).len()
            }
            // A grid of up to 81 by 81 places, and the way from 80 of them.
            _ => 9000,
        };
        self.searched.get() as usize * each
    }

    /// The same with u and v exchanged.
    pub fn exchanged(&self) -> Self {
        Self { swapped: !self.swapped, poles: [None; 2], ..self.clone() }
    }

    pub fn range(&self, way: usize) -> Range {
        self.ranges[way ^ usize::from(self.swapped)]
    }

    fn natural(&self, [u, v]: [f64; 2]) -> [f64; 2] {
        if self.swapped { [v, u] } else { [u, v] }
    }

    /// The point and its derivatives with respect to u and v.
    pub fn eval(&self, uv: [f64; 2]) -> (Vector, Vector, Vector) {
        let (point, a, b) = self.kind.eval(self.natural(uv));
        if self.swapped { (point, b, a) } else { (point, a, b) }
    }

    pub fn point(&self, uv: [f64; 2]) -> Vector {
        self.eval(uv).0
    }

    /// The unit vector to the side where u and v turn anticlockwise, or none
    /// at a pole.
    pub fn normal(&self, uv: [f64; 2]) -> Option<Vector> {
        let (_, u, v) = self.eval(uv);
        let own = cross(u, v);
        let longest = length(u).max(length(v));
        (length(own) > 1e-9 * (longest * longest)).then(|| unit(own))?
    }

    /// The same, at a pole the mean of the directions around it. That of a ball
    /// is exact, and at the tip of a cone it goes along the axis.
    pub fn facing(&self, uv: [f64; 2]) -> Option<Vector> {
        if let Some(own) = self.normal(uv) {
            return Some(own);
        }
        let (around, across) = (self.range(0), self.range(1));
        let inside = across.inside(uv[1] + 1e-3);
        let v = if inside == uv[1] { across.inside(uv[1] - 1e-3) } else { inside };
        let parts = (0..8).filter_map(|k| {
            let u = around.from + (around.to - around.from) * f64::from(k) / 8.0;
            self.normal([u, v])
        });
        unit(parts.fold([0.0; 3], add))
    }

    /// The parameters of the point on the surface that is nearest to a point.
    pub fn project(&self, point: Vector, guess: Option<[f64; 2]>) -> [f64; 2] {
        let guess = guess.map(|own| self.natural(own));
        let turn = |x: f64, y: f64| if x == 0.0 && y == 0.0 { 0.0 } else { libm::atan2(y, x) };
        let found = match &self.kind {
            Kind::Plane(axes) => {
                let [x, y, _] = axes.local(point);
                [x, y]
            }
            Kind::Cylinder { axes, .. } => {
                let [x, y, z] = axes.local(point);
                [turn(x, y), z]
            }
            Kind::Cone { axes, radius, growth } => {
                let [x, y, z] = axes.local(point);
                // The foot on the line of the cone.
                let far = libm::hypot(x, y) - radius;
                [turn(x, y), self.ranges[1].inside((z + far * growth) / (1.0 + growth * growth))]
            }
            Kind::Sphere { axes, .. } => {
                let [x, y, z] = axes.local(point);
                [turn(x, y), libm::atan2(z, libm::hypot(x, y))]
            }
            Kind::Torus { axes, major, .. } => {
                let [x, y, z] = axes.local(point);
                [turn(x, y), self.ranges[1].inside(turn(libm::hypot(x, y) - major, z))]
            }
            Kind::Extrusion { curve, along } => {
                let flat = |v: Vector| sub(v, scale(*along, dot(v, *along)));
                let map = |point, slope| (flat(point), flat(slope));
                let find = |guess| curve.nearest_mapped(flat(point), guess, self.ranges[0], map);
                let gap = |u: f64| distance(flat(curve.eval(u).0), flat(point));
                let u = self.guessed(guess.map(|own| own[0]), &find, &gap);
                [u, dot(sub(point, curve.eval(u).0), *along)]
            }
            Kind::Revolution { axes, curve } => {
                let find = |guess| radial(curve, axes, point, guess, self.ranges[1]);
                let flat = |point: Vector| {
                    let [x, y, z] = axes.local(point);
                    [libm::hypot(x, y), z, 0.0]
                };
                let gap = |v: f64| distance(flat(curve.eval(v).0), flat(point));
                let v = self.guessed(guess.map(|own| own[1]), &find, &gap);
                let [from, to] = [curve.eval(v).0, point].map(|own| {
                    let [x, y, _] = axes.local(own);
                    turn(x, y)
                });
                [to - from, v]
            }
            Kind::Net(net) => self.search(net, point, guess),
        };
        self.natural(found)
    }

    /// The parameter of a swept curve from a guess, and from all of the curve if
    /// that does not reach.
    fn guessed(
        &self,
        guess: Option<f64>,
        find: &dyn Fn(Option<f64>) -> f64,
        gap: &dyn Fn(f64) -> f64,
    ) -> f64 {
        let Some(guess) = guess else { return find(None) };
        let own = find(Some(guess));
        if gap(own) <= 10.0 * self.near || self.vain.get() > VAIN {
            return own;
        }
        self.searched.add();
        let other = find(None);
        if gap(other) < 0.5 * gap(own) {
            return other;
        }
        self.vain.add();
        own
    }

    /// Searches a net from a guess, and all of it if that does not reach.
    fn search(&self, net: &Net, point: Vector, guess: Option<[f64; 2]>) -> [f64; 2] {
        let gap = |uv: [f64; 2]| distance(net.eval(uv).0, point);
        let own = guess.map(|own| refined(net, point, own));
        if let Some(own) = own
            && (gap(own) <= 10.0 * self.near || self.vain.get() > VAIN)
        {
            return own;
        }
        self.searched.add();
        let samples = [0, 1].map(|way| {
            let breaks = net.breaks(way);
            // Enough for a single polynomial that winds a lot.
            let parts = u32::try_from(48_usize.div_ceil(breaks.len() - 1)).map_or(2, |k| k.max(2));
            let each = breaks.windows(2).flat_map(|pair| {
                let step = (pair[1] - pair[0]) / f64::from(parts);
                (0..parts).map(move |k| pair[0] + step * f64::from(k))
            });
            let all: Vec<f64> = each.chain(breaks.last().copied()).collect();
            let skip = all.len().div_ceil(80);
            // From a pole, no step leads to another u.
            let own = way ^ usize::from(self.swapped);
            let poles = if own == 1 { self.poles } else { [None; 2] };
            let all = all.into_iter().step_by(skip).filter(|t| !poles.contains(&Some(*t)));
            all.collect::<Vec<f64>>()
        });
        let far: Vec<Vec<f64>> =
            samples[0].iter().map(|u| samples[1].iter().map(|v| gap([*u, *v])).collect()).collect();
        // The nearest places are often beside each other, and lead to the same
        // point. So first come those that are nearer than all around them, and
        // then their neighbours, because there may be a crest between them.
        let mut found: Vec<(f64, usize, usize)> = Vec::new();
        for (i, row) in far.iter().enumerate() {
            for (j, own) in row.iter().enumerate() {
                let mut around = far.iter().take(i + 2).skip(i.saturating_sub(1));
                let nearest = around.all(|row| {
                    row.iter().take(j + 2).skip(j.saturating_sub(1)).all(|other| own <= other)
                });
                if nearest {
                    found.push((*own, i, j));
                }
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(16);
        let (found, samples) = (&found, &samples);
        let beside = |[di, dj]: [usize; 2]| {
            found.iter().filter_map(move |(_, i, j)| {
                let u = samples[0].get((i + di).checked_sub(1)?)?;
                let v = samples[1].get((j + dj).checked_sub(1)?)?;
                Some([*u, *v])
            })
        };
        let mut best = own;
        for start in [[1, 1], [0, 1], [2, 1], [1, 0], [1, 2]].into_iter().flat_map(beside) {
            let other = refined(net, point, start);
            if best.is_none_or(|best| gap(other) < gap(best)) {
                best = Some(other);
            }
            if gap(other) <= self.near {
                break;
            }
        }
        let best = best.unwrap_or_default();
        if own.is_some_and(|own| gap(best) >= 0.5 * gap(own)) {
            self.vain.add();
        }
        best
    }

    /// Where the smooth pieces of a line along u or v meet, with both ends.
    pub fn breaks(&self, way: usize, from: f64, to: f64) -> Vec<f64> {
        let way = way ^ usize::from(self.swapped);
        let angles = || {
            let parts = ((to - from).abs() / (PI / 4.0)).ceil().clamp(1.0, 64.0);
            let mut found = vec![from];
            let mut k = 1.0;
            while k < parts {
                found.push(from + (to - from) * k / parts);
                k += 1.0;
            }
            found.push(to);
            found
        };
        match (&self.kind, way) {
            (Kind::Plane(_), _)
            | (Kind::Cylinder { .. } | Kind::Cone { .. } | Kind::Extrusion { .. }, 1) => {
                vec![from, to]
            }
            (Kind::Extrusion { curve, .. }, _) | (Kind::Revolution { curve, .. }, 1) => match curve
            {
                Curve::Spline(_) => curve.breaks(from, to),
                Curve::Line { .. } => vec![from, to],
                _ => angles(),
            },
            (Kind::Net(net), _) => {
                let period = net.ranges[way].period().unwrap_or(0.0);
                let (low, high) = (from.min(to), from.max(to));
                let mut found = vec![from, to];
                for turn in [-2.0, -1.0, 0.0, 1.0, 2.0] {
                    if turn == 0.0 || period > 0.0 {
                        let inner = net.breaks(way).into_iter().map(|t| t + turn * period);
                        found.extend(inner.filter(|t| *t > low && *t < high));
                    }
                }
                found.sort_by(f64::total_cmp);
                found.dedup();
                found
            }
            _ => angles(),
        }
    }

    /// Whether a point is within a distance of the lower or upper pole.
    pub fn pole(&self, point: Vector, near: f64) -> Option<usize> {
        let at = |v: f64| self.point([self.range(0).inside(0.0), v]);
        (0..2).find(|k| self.poles[*k].is_some_and(|v| distance(at(v), point) <= near))
    }

    /// The axis of a surface that has one, and its radius if it is a cylinder.
    pub fn axis(&self) -> Option<(Vector, Vector, Option<f64>)> {
        match &self.kind {
            Kind::Cylinder { axes, radius } => Some((axes.origin, axes.z, Some(*radius))),
            Kind::Cone { axes, .. } | Kind::Torus { axes, .. } => Some((axes.origin, axes.z, None)),
            Kind::Revolution { axes, curve } => {
                let radius = match curve {
                    Curve::Line { origin, along } if dot(axes.z, *along).abs() > 1.0 - 1e-12 => {
                        let [x, y, _] = axes.local(*origin);
                        Some(libm::hypot(x, y))
                    }
                    _ => None,
                };
                Some((axes.origin, axes.z, radius))
            }
            Kind::Extrusion { curve: Curve::Ellipse { axes, radii: [a, b] }, along }
                if a == b && dot(axes.z, *along).abs() > 1.0 - 1e-12 =>
            {
                Some((axes.origin, *along, Some(*a)))
            }
            Kind::Net(_) => self.fitted(),
            _ => None,
        }
    }

    /// The axis and radius of a cylinder that is written as a net. Many
    /// programs write all surfaces like that.
    fn fitted(&self) -> Option<(Vector, Vector, Option<f64>)> {
        let grid = [0, 1].map(|way| {
            let range = self.range(way);
            let breaks = self.breaks(way, range.from, range.to);
            let inside = breaks.windows(2).flat_map(|own| {
                [0.0, 0.25, 0.5, 0.75].map(|part| own[0] + (own[1] - own[0]) * part)
            });
            inside.chain([range.to]).collect::<Vec<f64>>()
        });
        if grid[0].len() * grid[1].len() > FITTED {
            return None;
        }
        let sample = |i: usize, k: usize| {
            let uv = [grid[0][i], grid[1][k]];
            Some((self.point(uv), self.normal(uv)?))
        };
        // Two places that look in directions as different as possible.
        let first = sample(0, 0)?;
        let mut second = first;
        let turned = |own: &(Vector, Vector)| length(cross(first.1, own.1));
        for i in 0..=8 {
            for k in 0..=8 {
                let own = sample(i * (grid[0].len() - 1) / 8, k * (grid[1].len() - 1) / 8)?;
                if turned(&own) > turned(&second) {
                    second = own;
                }
            }
        }
        if turned(&second) < 0.1 {
            return None;
        }
        let along = unit(cross(first.1, second.1))?;
        let apart = sub(first.0, second.0);
        let looks = sub(first.1, second.1);
        let radius = dot(apart, looks) / dot(looks, looks);
        let origin = sub(first.0, scale(first.1, radius));
        let near = 1e-6 * radius.abs();
        for i in 0..grid[0].len() {
            for k in 0..grid[1].len() {
                let way = sub(sample(i, k)?.0, origin);
                let off = length(sub(way, scale(along, dot(way, along))));
                let wrong = (off - radius.abs()).abs();
                if wrong > near || wrong.is_nan() {
                    return None;
                }
            }
        }
        (near > 0.0).then_some((origin, along, Some(radius.abs())))
    }

    /// Whether u is the angle around an axis.
    pub fn is_round(&self) -> bool {
        !matches!(self.kind, Kind::Plane(_) | Kind::Extrusion { .. } | Kind::Net(_))
    }

    pub fn is_plane(&self) -> bool {
        matches!(self.kind, Kind::Plane(_))
    }
}

/// Axes for a sphere whose poles are far from all points.
fn away(axes: &Axes, points: &[Vector]) -> Axes {
    // The axes, the diagonals of the sides and those of a cube.
    const WAYS: [[f64; 3]; 13] = [
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [0.0, 1.0, 1.0],
        [0.0, 1.0, -1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, -1.0],
        [1.0, 1.0, 1.0],
        [1.0, 1.0, -1.0],
        [1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
    ];

    if points.is_empty() {
        return *axes;
    }
    let directions: Vec<Vector> =
        points.iter().filter_map(|p| unit(sub(*p, axes.origin))).collect();
    let mut best = (f64::INFINITY, axes.z);
    for own in WAYS {
        let Some(way) = unit(axes.direction(own)) else { continue };
        let worst = directions.iter().map(|own| dot(*own, way).abs()).fold(0.0, f64::max);
        if worst < best.0 - 1e-9 {
            best = (worst, way);
        }
    }
    let x = if best.1 == axes.z { axes.x } else { axes.z };
    Axes::new(axes.origin, Some(best.1), Some(x))
}

/// Steps of Gauss and Newton towards the nearest point.
fn refined(net: &Net, target: Vector, start: [f64; 2]) -> [f64; 2] {
    let mut uv = start;
    let mut own = distance(net.eval(uv).0, target);
    for _ in 0..30 {
        let (point, du, dv) = net.eval(uv);
        let rest = sub(target, point);
        let (aa, ab, bb) = (dot(du, du), dot(du, dv), dot(dv, dv));
        let (ra, rb) = (dot(du, rest), dot(dv, rest));
        let det = aa * bb - ab * ab;
        let mut step = if det > 1e-12 * aa * bb {
            [(bb * ra - ab * rb) / det, (aa * rb - ab * ra) / det]
        } else {
            [if aa > 0.0 { ra / aa } else { 0.0 }, if bb > 0.0 { rb / bb } else { 0.0 }]
        };
        // At an end of the range, only the other parameter can still change.
        for (k, rest) in [(0, (rb, bb)), (1, (ra, aa))] {
            let stays = uv[k] == net.ranges[k].inside(uv[k] + 1e-3 * step[k]);
            if stays && !net.ranges[k].closed && step[k] != 0.0 && rest.1 > 0.0 {
                step[k] = 0.0;
                step[1 - k] = rest.0 / rest.1;
                break;
            }
        }
        let mut found = None;
        for _ in 0..12 {
            let to: [f64; 2] = std::array::from_fn(|k| net.ranges[k].inside(uv[k] + step[k]));
            let far = distance(net.eval(to).0, target);
            if far < own {
                found = Some((far, to));
                break;
            }
            step = step.map(|x| x / 2.0);
        }
        let Some((far, to)) = found else { break };
        let still = own - far <= 1e-15 * (1.0 + own);
        (own, uv) = (far, to);
        if still {
            break;
        }
    }
    uv
}

impl Kind {
    #[allow(clippy::many_single_char_names)]
    fn eval(&self, [a, b]: [f64; 2]) -> (Vector, Vector, Vector) {
        let ring = |axes: &Axes, far: f64, change: [f64; 2], height: f64| {
            let (sin, cos) = libm::sincos(a);
            (
                axes.point([far * cos, far * sin, height]),
                axes.direction([-far * sin, far * cos, 0.0]),
                axes.direction([change[0] * cos, change[0] * sin, change[1]]),
            )
        };
        match self {
            Self::Plane(axes) => (axes.point([a, b, 0.0]), axes.x, axes.y),
            Self::Cylinder { axes, radius } => ring(axes, *radius, [0.0, 1.0], b),
            Self::Cone { axes, radius, growth } => {
                ring(axes, radius + b * growth, [*growth, 1.0], b)
            }
            Self::Sphere { axes, radius } => {
                let (sin, cos) = libm::sincos(b);
                ring(axes, radius * cos, [-radius * sin, radius * cos], radius * sin)
            }
            Self::Torus { axes, major, minor } => {
                let (sin, cos) = libm::sincos(b);
                ring(axes, major + minor * cos, [-minor * sin, minor * cos], minor * sin)
            }
            Self::Extrusion { curve, along } => {
                let (point, slope) = curve.eval(a);
                (add(point, scale(*along, b)), slope, *along)
            }
            Self::Revolution { axes, curve } => {
                let (point, slope) = curve.eval(b);
                let (sin, cos) = libm::sincos(a);
                let turned = |v: Vector| {
                    let [x, y, z] = [dot(v, axes.x), dot(v, axes.y), dot(v, axes.z)];
                    axes.direction([x * cos - y * sin, x * sin + y * cos, z])
                };
                let from = turned(sub(point, axes.origin));
                (add(axes.origin, from), cross(axes.z, from), turned(slope))
            }
            Self::Net(net) => net.eval([a, b]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spline::{Knots, Spline, weighted};

    fn axes() -> Axes {
        Axes::new([0.1, 0.2, -0.3], Some([1.0, 2.0, 2.0]), Some([1.0, 0.0, 0.0]))
    }

    /// Every surface gives back the parameters of its points, and its
    /// derivatives are those of its points.
    #[test]
    fn points_and_parameters_agree() {
        let own = axes();
        let circle = |origin: Vector| Curve::Ellipse {
            axes: Axes::new(origin, Some(own.y), Some(own.x)),
            radii: [0.2, 0.2],
        };
        let kinds = [
            Kind::Plane(own),
            Kind::Cylinder { axes: own, radius: 0.3 },
            Kind::Cone { axes: own, radius: 2.0, growth: 0.4 },
            Kind::Cone { axes: own, radius: 2.0, growth: -0.4 },
            Kind::Sphere { axes: own, radius: 0.7 },
            Kind::Torus { axes: own, major: 0.7, minor: 0.2 },
            Kind::Torus { axes: own, major: 0.2, minor: 0.7 },
            Kind::Extrusion { curve: circle(own.origin), along: own.y },
            Kind::Revolution { axes: own, curve: circle(own.point([0.5, 0.0, 0.1])) },
        ];
        for kind in kinds {
            let place = kind.eval([0.4, 0.3]).0;
            let surface = Surface::new(kind, &[place], 1e-9);
            for uv in [[0.4, 0.3], [2.0, -0.6], [-1.0, 0.9]] {
                let (point, du, dv) = surface.eval(uv);
                let found = surface.project(point, None);
                assert!(
                    distance(surface.point(found), point) < 1e-12,
                    "{surface:?} {uv:?} {found:?}"
                );
                let h = 1e-6;
                let slope = |to: [f64; 2], from: [f64; 2]| {
                    scale(sub(surface.point(to), surface.point(from)), 0.5 / h)
                };
                let [u, v] = uv;
                assert!(distance(du, slope([u + h, v], [u - h, v])) < 1e-8, "{surface:?}");
                assert!(distance(dv, slope([u, v + h], [u, v - h])) < 1e-8, "{surface:?}");
            }
            for v in surface.poles.into_iter().flatten() {
                assert!(length(surface.eval([0.3, v]).1) < 1e-12, "{surface:?}");
            }
        }
    }

    #[test]
    fn revolved_curves_end_at_the_axis() {
        let own = axes();
        let line = Curve::Line {
            origin: own.point([1.0, 0.0, 0.0]),
            along: own.direction([-0.6, 0.0, 0.8]),
        };
        let cone = Surface::new(
            Kind::Revolution { axes: own, curve: line },
            &[own.point([0.5, 0.0, 0.0])],
            1e-9,
        );
        assert_eq!(cone.poles[0], None);
        assert!((cone.poles[1].unwrap() - 1.0 / 0.6).abs() < 1e-9);
        let circle = Curve::Ellipse {
            axes: Axes::new(own.origin, Some(own.y), Some(own.x)),
            radii: [0.2; 2],
        };
        let ball = Surface::new(Kind::Revolution { axes: own, curve: circle }, &[], 1e-9);
        let [low, high] = ball.poles.map(Option::unwrap);
        assert!((high - low - PI).abs() < 1e-7, "{low} {high}");
        assert!(!ball.range(1).closed);
    }

    /// A guess far away, as between two points of a coarse line, still leads to
    /// the right place of a curve that winds.
    #[test]
    fn a_wrong_guess_does_not_matter() {
        let heights = [0.0, 0.4, -0.3, 0.5, -0.4, 0.3, 0.0];
        let points = heights.iter().enumerate();
        let points: Vec<Vector> = points.map(|(k, y)| [0.1 * real(k), 1.0 + y, 0.0]).collect();
        let row = |z: f64| points.iter().map(move |p| weighted([p[0], p[1], z], 1.0));
        let curve = || {
            let knots = Knots::even(3, 7, true).unwrap();
            Curve::Spline(Box::new(Spline::new(knots, row(0.0).collect(), 1e-9).unwrap()))
        };
        let knots = [Knots::even(3, 7, true).unwrap(), Knots::even(1, 2, true).unwrap()];
        let pairs = row(0.0).zip(row(1.0)).flat_map(|(a, b)| [a, b]);
        let net = Net::new(knots, pairs.collect(), 1e-9).unwrap();
        let axes = Axes::new([0.0; 3], Some([1.0, 0.0, 0.0]), None);
        let extruded = Kind::Extrusion { curve: curve(), along: [0.0, 0.0, 1.0] };
        let kinds = [
            (extruded, 0),
            (Kind::Revolution { axes, curve: curve() }, 1),
            (Kind::Net(Box::new(net)), 0),
        ];
        for (kind, way) in kinds {
            let surface = Surface::new(kind, &[[0.0, 1.0, 0.0]], 1e-9);
            for k in 0..=20 {
                let mut uv = [0.5; 2];
                uv[way] = 0.2 * f64::from(k);
                let point = surface.point(uv);
                for guess in [0.0, 2.0, 4.0] {
                    let mut from = uv;
                    from[way] = guess;
                    let found = surface.project(point, Some(from));
                    let far = distance(surface.point(found), point);
                    assert!(far < 1e-7, "{uv:?} from {guess}: {far}");
                }
            }
        }
    }

    /// A quarter of a cylinder as many programs write it, and one that bulges.
    #[test]
    fn a_net_can_be_a_cylinder() {
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for bulge in [0.0, 1e-3] {
            let mut points = Vec::new();
            for ([x, y], weight) in [([2.0, 0.0], 1.0), ([2.0, 2.0], half), ([0.0, 2.0], 1.0)] {
                for (z, more) in [(0.0, 0.0), (1.5, bulge), (3.0, 0.0)] {
                    points.push(weighted([5.0 + x + more, y, z], weight));
                }
            }
            let knots = [Knots::even(2, 3, true).unwrap(), Knots::even(2, 3, true).unwrap()];
            let net = Net::new(knots, points, 1e-9).unwrap();
            let surface = Surface::new(Kind::Net(Box::new(net)), &[], 1e-9);
            let Some((origin, along, radius)) = surface.axis() else {
                assert!(bulge > 0.0);
                continue;
            };
            assert!(bulge < 1e-9);
            assert!((radius.unwrap() - 2.0).abs() < 1e-12);
            assert!((along[2].abs() - 1.0).abs() < 1e-12);
            assert!((origin[0] - 5.0).abs() + origin[1].abs() < 1e-12, "{origin:?}");
        }
    }

    /// Nets whose points lie on their ends, and whose lower end is one point.
    #[test]
    fn a_net_is_searched_beside_its_poles() {
        let count = 9_u32;
        let mut points = Vec::new();
        for k in 0..count {
            let angle = 0.7 * f64::from(k);
            for v in 0..4_u32 {
                let far = f64::from(v) / 3.0;
                let (sin, cos) = angle.sin_cos();
                points.push(weighted([far * cos, far * sin, 0.3 * far * far], 1.0));
            }
        }
        let knots = [Knots::even(3, 9, true).unwrap(), Knots::even(3, 4, true).unwrap()];
        let net = Net::new(knots, points, 1e-9).unwrap();
        let surface = Surface::new(Kind::Net(Box::new(net)), &[], 1e-9);
        assert!(surface.poles.iter().any(Option::is_some));
        let ends = [0, 1].map(|way| surface.range(way));
        for k in 0..=24 {
            for part in [0.02, 0.3, 0.7, 1.0] {
                let across = if surface.poles[0].is_some() { part } else { 1.0 - part };
                let uv = [f64::from(k) / 24.0, across];
                let uv: [f64; 2] = std::array::from_fn(|way| {
                    ends[way].from + (ends[way].to - ends[way].from) * uv[way]
                });
                let point = surface.point(uv);
                for guess in [None, Some([ends[0].from, uv[1]]), Some([ends[0].to, ends[1].from])] {
                    let far = distance(surface.point(surface.project(point, guess)), point);
                    assert!(far < 1e-7, "{uv:?} from {guess:?}: {far}");
                }
            }
        }
    }

    /// The point nearest to one beside a slanted net is on its border, but not
    /// where u and v alone would lead.
    #[test]
    fn a_search_goes_along_the_border() {
        let corners = [[0.0, 0.0], [1.0, 1.0], [1.0, 0.0], [2.0, 1.0]];
        let points = corners.iter().map(|[x, y]| weighted([*x, *y, 0.0], 1.0)).collect();
        let knots = [Knots::even(1, 2, true).unwrap(), Knots::even(1, 2, true).unwrap()];
        let net = Net::new(knots, points, 1e-9).unwrap();
        let [u, v] = refined(&net, [2.0, 0.2, 0.0], [0.5, 0.5]);
        assert!((u - 1.0).abs() < 1e-9 && (v - 0.6).abs() < 1e-7, "{u} {v}");
    }

    /// Chebyshev polynomials go up and down as often as their degree allows.
    #[test]
    fn a_net_of_one_piece_is_searched_finely() {
        for degree in [5_u32, 7, 13] {
            let mut points = Vec::new();
            let mut height = -1.0;
            for k in 0..=degree {
                let k = f64::from(k);
                points.extend([0.0, 1.0].map(|z| weighted([0.1 * k, height, z], 1.0)));
                height *= -(2.0 * (f64::from(degree) - k) - 1.0) / (2.0 * k + 1.0);
            }
            let degree = degree as usize;
            let knots = [Knots::even(degree, degree + 1, true), Knots::even(1, 2, true)];
            let net = Net::new(knots.map(Result::unwrap), points, 1e-9).unwrap();
            let surface = Surface::new(Kind::Net(Box::new(net)), &[], 1e-9);
            for k in 0..=100 {
                let point = surface.point([0.01 * f64::from(k), 0.5]);
                let far = distance(surface.point(surface.project(point, None)), point);
                assert!(far < 1e-6, "{degree}, {k}: {far}");
            }
        }
    }
}
