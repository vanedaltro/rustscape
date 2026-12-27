//! Volume, centre and inertia of solids by integrals over their faces.
//!
//! The theorem of Gauss turns integrals over the solid into ones over its
//! faces, and that of Green turns those into integrals along the edges in the
//! plane of the two parameters of a face. Both use the exact surfaces and
//! curves, so no result depends on triangles.
//!
//! In real files, edges are not exactly on both of their faces. A narrow strip
//! from each surface to the edge closes the solid, so that a gap does not
//! count with its distance from the origin.

use std::array::from_fn;

use rustscape_ir::Diagnostic;

use crate::body::{Body, Loop, Region, Traced};
use crate::surface::Surface;
use crate::vector::{Vector, Work, add, between, cross, distance, dot, length, scale, sub};

/// What is integrated: the volume in three ways, three first and six second
/// moments, the vector of the area, the area and its first moments.
const COUNT: usize = 19;
type Sums = [f64; COUNT];

/// How exact the volume of a face shall be, relative to the cube around the
/// solid.
const EXACT: f64 = 1e-10;

/// Places and weights for the exact integral of polynomials up to degree 9.
const GAUSS: [(f64, f64); 5] = [
    (0.046_910_077_030_668, 0.118_463_442_528_094_54),
    (0.230_765_344_947_158_45, 0.239_314_335_249_683_24),
    (0.5, 0.284_444_444_444_444_45),
    (0.769_234_655_052_841_6, 0.239_314_335_249_683_24),
    (0.953_089_922_969_332, 0.118_463_442_528_094_54),
];

/// The results for one face.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Side {
    sums: Sums,
    /// The length of its edges times their distance from the surface, and
    /// the length.
    off: [f64; 2],
    /// How much the volume may be wrong because of this face, relative to the
    /// cube around the solid.
    pub error: f64,
    /// The area in m^2.
    pub area: f64,
    /// The centre of the area.
    pub centre: Vector,
}

/// Volume, centre and inertia of a solid with density one.
#[derive(Debug, Clone)]
pub(crate) struct Sum {
    pub volume: f64,
    pub centre: Vector,
    pub inertia: [[f64; 3]; 3],
    /// How much of the volume may be wrong.
    pub error: f64,
    /// The face to which most of the error belongs.
    pub worst: usize,
    /// Whether the faces do not fit together, which counts more than that.
    pub apart: bool,
    pub sides: Vec<Side>,
}

/// One place on the way along the edge of a face.
struct Spot {
    uv: [f64; 2],
    /// The change of u along the way.
    change: f64,
    strip: Option<Strip>,
}

/// From the surface to an edge that is beside it.
struct Strip {
    foot: Vector,
    edge: Vector,
    /// The changes of both along the way.
    slopes: [Vector; 2],
}

struct Integral<'a> {
    surface: &'a Surface,
    body: &'a Body,
    /// The line from which areas are measured.
    base: f64,
    work: &'a Work,
}

fn collect(sum: &mut Sums, own: &Sums, by: f64) {
    for (sum, own) in sum.iter_mut().zip(own) {
        *sum += own * by;
    }
}

impl Integral<'_> {
    /// What each part of the surface adds, for lengths of one size of the
    /// solid and from its middle.
    fn density(&self, uv: [f64; 2]) -> Sums {
        let (point, du, dv) = self.surface.eval(uv);
        self.flux(point, cross(du, dv))
    }

    /// The same for a point and the vector of its area.
    #[allow(clippy::many_single_char_names)]
    fn flux(&self, point: Vector, area: Vector) -> Sums {
        let size = self.body.size.recip();
        let p = scale(sub(point, self.body.middle), size);
        let n = scale(area, size * size);
        let area = length(n);
        let [x, y, z] = p;
        [
            x * n[0],
            y * n[1],
            z * n[2],
            x * x * n[0] / 2.0,
            y * y * n[1] / 2.0,
            z * z * n[2] / 2.0,
            x * x * x * n[0] / 3.0,
            y * y * y * n[1] / 3.0,
            z * z * z * n[2] / 3.0,
            x * x * y * n[0] / 2.0,
            y * y * z * n[1] / 2.0,
            z * z * x * n[2] / 2.0,
            n[0],
            n[1],
            n[2],
            area,
            area * x,
            area * y,
            area * z,
        ]
    }

    /// The integral over v from the base to a point. Steps are halved
    /// `fine` times.
    fn column(&self, [u, v]: [f64; 2], fine: u32) -> Result<Sums, Diagnostic> {
        let mut sums = [0.0; COUNT];
        if v == self.base {
            return Ok(sums);
        }
        let sign = if v > self.base { 1.0 } else { -1.0 };
        let breaks = self.surface.breaks(1, self.base.min(v), self.base.max(v));
        let parts = 1_u32 << fine.min(6);
        let each = 5 * self.surface.cost().div_ceil(8);
        self.work.spend((breaks.len() - 1) * each * parts as usize)?;
        for pair in breaks.windows(2) {
            let step = (pair[1] - pair[0]) / f64::from(parts);
            for k in 0..parts {
                for (at, weight) in GAUSS {
                    let own = self.density([u, pair[0] + step * (f64::from(k) + at)]);
                    collect(&mut sums, &own, sign * weight * step);
                }
            }
        }
        Ok(sums)
    }

    /// The strip at one place, which goes on outside of the face.
    fn strip(&self, own: &Strip) -> Sums {
        let mut sums = [0.0; COUNT];
        let out = sub(own.edge, own.foot);
        for (at, weight) in GAUSS {
            let along = between(own.slopes[0], own.slopes[1], at);
            let point = between(own.foot, own.edge, at);
            collect(&mut sums, &self.flux(point, cross(out, along)), weight);
        }
        // It is no part of the face.
        sums[15..].fill(0.0);
        sums
    }

    /// The integral along a way that `way` gives for numbers from 0 to 1.
    /// Parts that are not exact enough are halved, with finer steps of v too.
    fn along(&self, way: &dyn Fn(f64) -> Spot, side: &mut Side) -> Result<(), Diagnostic> {
        let part = |from: f64, to: f64, fine: u32| -> Result<Sums, Diagnostic> {
            let mut sums = [0.0; COUNT];
            self.work.spend(5 * self.surface.cost())?;
            for (at, weight) in GAUSS {
                let Spot { uv, change, strip } = way(from + (to - from) * at);
                let weight = weight * (to - from);
                if change != 0.0 {
                    collect(&mut sums, &self.column(uv, fine)?, -change * weight);
                }
                if let Some(strip) = strip {
                    collect(&mut sums, &self.strip(&strip), weight);
                }
            }
            Ok(sums)
        };
        let mut open = vec![(0.0, 1.0, part(0.0, 1.0, 0)?, 0)];
        while let Some((from, to, whole, depth)) = open.pop() {
            let middle = f64::midpoint(from, to);
            let first = part(from, middle, depth + 1)?;
            let second = part(middle, to, depth + 1)?;
            let mut both = first;
            collect(&mut both, &second, 1.0);
            let error = (0..12).map(|k| (both[k] - whole[k]).abs()).fold(0.0, f64::max);
            if error <= EXACT || depth >= 12 {
                collect(&mut side.sums, &both, 1.0);
                // Halved steps are far better than the difference tells.
                side.error += error / 16.0;
            } else {
                open.push((middle, to, second, depth + 1));
                open.push((from, middle, first, depth + 1));
            }
        }
        Ok(())
    }

    /// The part of one loop, counted for a face on its left.
    fn around(&self, own: &Loop, side: &mut Side) -> Result<(), Diagnostic> {
        let surface = self.surface;
        let periods = [0, 1].map(|way| surface.range(way).period());
        for (k, step) in own.steps.iter().enumerate() {
            let last = k + 1 == own.steps.len();
            let mut next = own.steps[(k + 1) % own.steps.len()].uv;
            if last {
                next = from_fn(|k| next[k] + f64::from(own.turns[k]) * periods[k].unwrap_or(0.0));
            }
            let Some((edge, from, to)) = step.along else {
                let width = next[0] - step.uv[0];
                let way = |t: f64| {
                    let uv = [step.uv[0] + width * t, step.uv[1]];
                    Spot { uv, change: width, strip: None }
                };
                self.along(&way, side)?;
                continue;
            };
            let curve = &self.body.edges[edge].curve;
            let small = 1e-12 * self.body.size;
            let way = |t: f64| {
                let (point, slope) = curve.eval(from + (to - from) * t);
                let slope = scale(slope, to - from);
                let guess: [f64; 2] = from_fn(|k| step.uv[k] + (next[k] - step.uv[k]) * t);
                let mut uv = surface.project(point, Some(guess));
                for k in 0..2 {
                    if let Some(period) = periods[k] {
                        uv[k] = crate::vector::lifted(uv[k], guess[k], period);
                    }
                }
                let (foot, du, dv) = surface.eval(uv);
                let (aa, ab, bb) = (dot(du, du), dot(du, dv), dot(dv, dv));
                let det = aa * bb - ab * ab;
                let (ra, rb) = (dot(du, slope), dot(dv, slope));
                let changes = if det > 1e-14 * aa * bb {
                    [(bb * ra - ab * rb) / det, (aa * rb - ab * ra) / det]
                } else {
                    from_fn(|k| next[k] - step.uv[k])
                };
                let strip = (distance(foot, point) > small).then(|| {
                    let on = add(scale(du, changes[0]), scale(dv, changes[1]));
                    Strip { foot, edge: point, slopes: [on, slope] }
                });
                Spot { uv, change: changes[0], strip }
            };
            self.along(&way, side)?;
            // How far the edge is from the surface, for the error.
            for t in [0.0, 0.5] {
                let Spot { strip, .. } = way(t);
                let far = strip.map_or(0.0, |own| distance(own.foot, own.edge));
                let long = distance(curve.eval(from).0, curve.eval(to).0) / 2.0;
                side.off[0] += far * long;
                side.off[1] += long;
            }
        }
        Ok(())
    }

    /// The part of a line all around at one v, counted forwards.
    fn line(&self, v: f64, sign: f64, side: &mut Side) -> Result<(), Diagnostic> {
        let range = self.surface.range(0);
        for pair in self.surface.breaks(0, range.from, range.to).windows(2) {
            let width = pair[1] - pair[0];
            let way = |t: f64| {
                let at = if sign > 0.0 { t } else { 1.0 - t };
                Spot { uv: [pair[0] + width * at, v], change: sign * width, strip: None }
            };
            self.along(&way, side)?;
        }
        Ok(())
    }
}

fn side(body: &Body, face: usize, region: &Region, work: &Work) -> Result<Side, Diagnostic> {
    let own = &body.faces[face];
    let surface = &own.surface;
    let steps = || region.loops.iter().flat_map(|own| &own.steps);
    // At a pole, everything below it vanishes and needs no other care.
    let pole = |end: usize| {
        let v = region.ends[end].or(surface.poles[end])?;
        (region.ends[end].is_some() || steps().any(|step| step.uv[1] == v)).then_some(v)
    };
    let lowest = || steps().map(|step| step.uv[1]).fold(f64::INFINITY, f64::min);
    let base = pole(0).or_else(|| pole(1)).unwrap_or_else(lowest);
    let integral = Integral { surface, body, base, work };
    let mut side =
        Side { sums: [0.0; COUNT], off: [0.0; 2], error: 0.0, area: 0.0, centre: [0.0; 3] };
    for own in &region.loops {
        integral.around(own, &mut side)?;
    }
    for (end, sign) in [(0, 1.0), (1, -1.0)] {
        if let Some(v) = region.ends[end].filter(|v| *v != base) {
            integral.line(v, sign, &mut side)?;
        }
    }
    // If edges are beside the surface, it may be as far from its right place.
    if side.off[1] > 0.0 {
        side.error += side.off[0] / side.off[1] / body.size * side.sums[15];
    }
    side.area = side.sums[15] * body.size * body.size;
    side.centre = from_fn(|k| body.middle[k] + side.sums[16 + k] / side.sums[15] * body.size);
    if own.turned {
        for sum in &mut side.sums[..15] {
            *sum = -*sum;
        }
    }
    Ok(side)
}

/// Integrates over all faces.
pub(crate) fn measure(body: &Body, traced: &Traced, work: &Work) -> Result<Sum, Diagnostic> {
    let mut sides = Vec::with_capacity(body.faces.len());
    for (face, loops) in traced.loops.iter().enumerate() {
        let region = body.region(face, loops)?;
        sides.push(side(body, face, &region, work)?);
    }
    Ok(together(body, sides))
}

/// The volume that one shell encloses, negative for one that is a hole.
pub(crate) fn shell_volume(body: &Body, sum: &Sum, shell: usize) -> f64 {
    let own = body.faces.iter().zip(&sum.sides).filter(|(face, _)| face.shell == shell);
    own.map(|(_, side)| side.sums[0] + side.sums[1] + side.sums[2]).sum::<f64>() / 3.0
}

/// Counts the faces of a shell the other way round.
pub(crate) fn turn(body: &mut Body, sum: &mut Sum, shell: usize) {
    body.turn(shell);
    for (face, side) in body.faces.iter().zip(&mut sum.sides) {
        if face.shell == shell {
            for own in &mut side.sums[..15] {
                *own = -*own;
            }
        }
    }
    *sum = together(body, std::mem::take(&mut sum.sides));
}

fn together(body: &Body, sides: Vec<Side>) -> Sum {
    let mut all = [0.0; COUNT];
    for side in &sides {
        collect(&mut all, &side.sums, 1.0);
    }
    let volume = (all[0] + all[1] + all[2]) / 3.0;
    // For a closed surface, all three ways give the same volume, and the
    // vectors of the areas add up to nothing.
    let spread = (0..3).map(|k| (all[k] - volume).abs()).fold(0.0, f64::max);
    let open = length([all[12], all[13], all[14]]) / 6.0;
    let faces: f64 = sides.iter().map(|side| side.error).sum();
    let worst = (0..sides.len()).max_by(|a, b| sides[*a].error.total_cmp(&sides[*b].error));
    let size = body.size;
    // Written out, because `powi` calls the system on Windows unless the
    // compiler optimises, and its last digit is another one.
    let square = size * size;
    let centre: Vector = from_fn(|k| all[3 + k] / volume);
    let squares: Vector = from_fn(|k| all[6 + k] - volume * centre[k] * centre[k]);
    let products = from_fn(|k| all[9 + k] - volume * centre[k] * centre[(k + 1) % 3]);
    let [xy, yz, zx]: Vector = products;
    let trace: f64 = squares.iter().sum();
    let own = [
        [trace - squares[0], -xy, -zx],
        [-xy, trace - squares[1], -yz],
        [-zx, -yz, trace - squares[2]],
    ];
    Sum {
        volume: volume * (square * size),
        centre: from_fn(|k| body.middle[k] + centre[k] * size),
        inertia: own.map(|row| row.map(|x| x * (square * square * size))),
        error: (faces + spread + open) / volume.abs(),
        worst: worst.unwrap_or(0),
        apart: spread + open > faces,
        sides,
    }
}
