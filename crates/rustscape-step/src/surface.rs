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
    /// How often all of a net was searched for a point far from it.
    searched: Count,
}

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
        Self { kind, swapped, ranges, poles, near, searched: Count::default() }
    }

    /// How many steps of work it takes to find the parameters of a point.
    pub fn cost(&self) -> usize {
        match &self.kind {
            Kind::Net(net) => 2 * net.cost(),
            Kind::Extrusion { .. } | Kind::Revolution { .. } => 40,
            _ => 4,
        }
    }

    /// The steps that searches over all of a net took so far.
    pub fn searches(&self) -> usize {
        self.searched.get() as usize * 6400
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
        (length(own) > 1e-9 * length(u).max(length(v)).powi(2)).then(|| unit(own))?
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
                let guess = guess.map(|own| own[0]);
                let map = |point, slope| (flat(point), flat(slope));
                let u = curve.nearest_mapped(flat(point), guess, self.ranges[0], map);
                [u, dot(sub(point, curve.eval(u).0), *along)]
            }
            Kind::Revolution { axes, curve } => {
                let v = radial(curve, axes, point, guess.map(|own| own[1]), self.ranges[1]);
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

    /// Searches a net from a guess, and all of it if that does not reach.
    fn search(&self, net: &Net, point: Vector, guess: Option<[f64; 2]>) -> [f64; 2] {
        let gap = |uv: [f64; 2]| distance(net.eval(uv).0, point);
        let own = guess.map(|own| refined(net, point, own));
        if let Some(own) = own
            && (gap(own) <= 10.0 * self.near || self.searched.get() > 30)
        {
            return own;
        }
        self.searched.add();
        let samples = [0, 1].map(|way| {
            let breaks = net.breaks(way);
            let parts = if breaks.len() > 12 { 2 } else { 4 };
            let each = breaks.windows(2).flat_map(|pair| {
                let step = (pair[1] - pair[0]) / f64::from(parts);
                (0..parts).map(move |k| pair[0] + step * f64::from(k))
            });
            let all: Vec<f64> = each.chain(breaks.last().copied()).collect();
            let skip = all.len().div_ceil(80);
            all.into_iter().step_by(skip).collect::<Vec<f64>>()
        });
        let mut found: Vec<(f64, [f64; 2])> = Vec::new();
        for u in &samples[0] {
            for v in &samples[1] {
                found.push((gap([*u, *v]), [*u, *v]));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        let tries = found.iter().take(4).map(|(_, start)| refined(net, point, *start));
        let best = tries.chain(own).min_by(|a, b| gap(*a).total_cmp(&gap(*b)));
        best.unwrap_or_default()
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

    /// Whether a point is at the lower or upper pole.
    pub fn pole(&self, point: Vector) -> Option<usize> {
        let at = |v: f64| self.point([self.range(0).inside(0.0), v]);
        (0..2).find(|k| self.poles[*k].is_some_and(|v| distance(at(v), point) <= self.near))
    }

    /// The axis of a surface that has one, and its radius if it is a cylinder.
    pub fn axis(&self) -> Option<(Vector, Vector, Option<f64>)> {
        match &self.kind {
            Kind::Cylinder { axes, radius } => Some((axes.origin, axes.z, Some(*radius))),
            Kind::Cone { axes, .. } | Kind::Torus { axes, .. } | Kind::Revolution { axes, .. } => {
                Some((axes.origin, axes.z, None))
            }
            Kind::Extrusion { curve: Curve::Ellipse { axes, radii: [a, b] }, along }
                if a == b && dot(axes.z, *along).abs() > 1.0 - 1e-12 =>
            {
                Some((axes.origin, *along, Some(*a)))
            }
            _ => None,
        }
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
}
