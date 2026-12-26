//! Closed triangles. Neighbouring faces use the same points along their
//! common edge, so there are no gaps between them.

use rustscape_ir::Diagnostic;
use spade::Triangulation as _;
use spade::handles::FixedVertexHandle;
use spade::{
    ConstrainedDelaunayTriangulation, HasPosition, LineIntersectionIterator, Point2,
    PositionInTriangulation,
};

use crate::body::{Body, Loop, Region, Traced};
use crate::bridge::{Belt, Corner};
use crate::curve::TURN;
use crate::surface::Surface;
use crate::vector::{Vector, Work, distance, dot, length, scale, sub};

/// The most points inside one face.
const INNER: usize = 100_000;

/// The triangles of a solid.
pub(crate) struct Triangles {
    pub points: Vec<Vector>,
    pub all: Vec<[usize; 3]>,
    /// The face of each triangle.
    pub faces: Vec<usize>,
}

struct Site {
    at: Point2<f64>,
    node: usize,
}

impl HasPosition for Site {
    type Scalar = f64;
    fn position(&self) -> Point2<f64> {
        self.at
    }
}

type Plane = ConstrainedDelaunayTriangulation<Site>;

/// The plane of u and v in steps in which the surface turns a little.
struct Scaled<'a> {
    surface: &'a Surface,
    origin: [f64; 2],
    step: [f64; 2],
}

impl Scaled<'_> {
    fn to(&self, uv: [f64; 2]) -> [f64; 2] {
        std::array::from_fn(|k| (uv[k] - self.origin[k]) / self.step[k])
    }

    fn back(&self, at: [f64; 2]) -> [f64; 2] {
        std::array::from_fn(|k| self.origin[k] + at[k] * self.step[k])
    }

    fn point(&self, at: [f64; 2]) -> Vector {
        self.surface.point(self.back(at))
    }

    fn normal(&self, at: [f64; 2]) -> Option<Vector> {
        self.surface.normal(self.back(at))
    }
}

/// Finds steps of u and v within which lines keep near the surface.
fn scaled<'a>(surface: &'a Surface, region: &Region, deviation: f64) -> Scaled<'a> {
    let steps = || region.loops.iter().flat_map(|own| &own.steps);
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    let mut include = |uv: [f64; 2]| {
        for k in 0..2 {
            low[k] = low[k].min(uv[k]);
            high[k] = high[k].max(uv[k]);
        }
    };
    steps().for_each(|step| include(step.uv));
    let around =
        region.ends.iter().any(Option::is_some) || region.loops.iter().any(|own| own.turns[0] != 0);
    if around {
        let range = surface.range(0);
        let from = if region.loops.is_empty() {
            range.from
        } else {
            steps().next().map_or(0.0, |s| s.uv[0])
        };
        for v in region.ends.into_iter().flatten().chain(steps().next().map(|own| own.uv[1])) {
            include([from, v]);
            include([from + range.to - range.from, v]);
        }
    }
    let width: [f64; 2] = std::array::from_fn(|k| (high[k] - low[k]).max(1e-300));
    let mut step = width;
    let angle = libm::acos(TURN);
    for i in 0..5 {
        for k in 0..5 {
            let part = [0.1 + 0.2 * f64::from(i), 0.1 + 0.2 * f64::from(k)];
            let uv: [f64; 2] = std::array::from_fn(|k| low[k] + width[k] * part[k]);
            for way in 0..2 {
                let h = 0.01 * width[way];
                let beside = |by: f64| {
                    let mut to = uv;
                    to[way] += by;
                    to
                };
                let (Some(a), Some(b)) = (surface.normal(beside(-h)), surface.normal(beside(h)))
                else {
                    continue;
                };
                let turn = length(sub(b, a)) / (2.0 * h);
                if turn * width[way] < 1e-6 {
                    continue;
                }
                let (_, du, dv) = surface.eval(uv);
                let speed = length([du, dv][way]);
                step[way] =
                    step[way].min(angle / turn).min((8.0 * deviation / (turn * speed)).sqrt());
            }
        }
    }
    let step = std::array::from_fn(|k| step[k].max(width[k] / 1000.0));
    Scaled { surface, origin: low, step }
}

/// Whether a place is inside a polygon.
fn inside(polygon: &[Corner], [u, v]: [f64; 2]) -> bool {
    let mut odd = false;
    for (k, a) in polygon.iter().enumerate() {
        let (a, b) = (a.at, polygon[(k + 1) % polygon.len()].at);
        if (a[1] > v) != (b[1] > v) && u < a[0] + (v - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            odd = !odd;
        }
    }
    odd
}

struct Mesher<'a> {
    body: &'a Body,
    deviation: f64,
    work: &'a Work,
    out: Triangles,
}

impl Mesher<'_> {
    fn node(&mut self, point: Vector) -> usize {
        self.out.points.push(point);
        self.out.points.len() - 1
    }

    fn corners(plane: &Scaled, own: &Loop) -> Vec<Corner> {
        own.steps.iter().map(|step| Corner { at: plane.to(step.uv), node: step.node }).collect()
    }

    /// The polygons around a face, those of holes too, in which no way goes
    /// all around.
    fn polygons(
        &mut self,
        face: usize,
        plane: &Scaled,
        region: &Region,
    ) -> Result<Vec<Vec<Corner>>, Diagnostic> {
        let ranges = [0, 1].map(|way| plane.surface.range(way));
        let periods = [0, 1].map(|way| ranges[way].period().map(|own| own / plane.step[way]));
        let find = |turns: i32| region.loops.iter().find(|own| own.turns[0] == turns);
        let whole = region.ends.iter().any(Option::is_some) || find(1).is_some();
        let flat = region.loops.iter().filter(|own| own.turns[0] == 0 && own.steps.len() > 2);
        let flat: Vec<Vec<Corner>> = flat.map(|own| Self::corners(plane, own)).collect();
        let (outer, mut holes): (Vec<_>, Vec<_>) = if whole {
            let period = periods[0].unwrap_or(1.0);
            // At least 16, and as many as the steps of the whole turn.
            let count = (16..100_000).step_by(4).find(|n| f64::from(*n) >= period).unwrap_or(16);
            let mut ends: [Vec<Corner>; 2] = [Vec::new(), Vec::new()];
            // The lines around a ring are one line with the same points.
            let mut ring: Option<Vec<usize>> = None;
            for end in 0..2 {
                if let Some(own) = find(if end == 0 { 1 } else { -1 }) {
                    ends[end] = Self::corners(plane, own);
                    continue;
                }
                let v = region.ends[end].unwrap_or_default();
                let is_pole = plane.surface.poles[end] == Some(v);
                let uv = |k: i32| {
                    let part = f64::from(k) / f64::from(count);
                    [ranges[0].from + (ranges[0].to - ranges[0].from) * part, v]
                };
                let nodes: Vec<usize> = match &ring {
                    Some(own) if !is_pole => own.clone(),
                    _ if is_pole => {
                        let own = self.node(plane.surface.point(uv(0)));
                        vec![own; usize::try_from(count).unwrap_or(16)]
                    }
                    _ => (0..count).map(|k| self.node(plane.surface.point(uv(k)))).collect(),
                };
                let mut own: Vec<Corner> = (0..count)
                    .zip(&nodes)
                    .map(|(k, node)| Corner { at: plane.to(uv(k)), node: *node })
                    .collect();
                if !is_pole {
                    ring = Some(nodes);
                }
                if end == 1 {
                    // Backwards, beginning at the same place.
                    own[1..].reverse();
                    let first = own[0].at[0];
                    for corner in &mut own[1..] {
                        corner.at[0] = first - (period - (corner.at[0] - first));
                    }
                }
                ends[end] = own;
            }
            let mut loops: Vec<Vec<Corner>> = ends.into();
            loops.extend(flat);
            let belt = Belt { loops, period, work: self.work };
            let mut between = |[from, to]: [[f64; 2]; 2]| -> Vec<Corner> {
                let parts = libm::hypot(to[0] - from[0], to[1] - from[1]).ceil().min(200.0);
                let mut found = Vec::new();
                let mut k = 1.0;
                while k < parts {
                    let at = [0, 1].map(|way| from[way] + (to[way] - from[way]) * k / parts);
                    found.push(Corner { at, node: self.node(plane.point(at)) });
                    k += 1.0;
                }
                found
            };
            let cut = belt.cut(&mut between)?;
            let (polygon, holes) = cut.ok_or_else(|| self.tangled(face))?;
            (vec![polygon], holes)
        } else {
            let turn = |own: &Vec<Corner>| {
                let ways = (0..own.len()).map(|k| (own[k].at, own[(k + 1) % own.len()].at));
                ways.map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() > 0.0
            };
            flat.into_iter().partition(turn)
        };
        // Holes may be some periods away.
        let moves = |period: Option<f64>| match period {
            Some(own) => vec![0.0, own, -own, 2.0 * own, -2.0 * own],
            None => vec![0.0],
        };
        let mut polygons = outer;
        let count = polygons.len();
        for hole in &mut holes {
            let first = hole[0].at;
            let places = moves(periods[0])
                .into_iter()
                .flat_map(|u| moves(periods[1]).into_iter().map(move |v| [u, v]));
            let mut places = places.filter(|by| {
                let at = [first[0] + by[0], first[1] + by[1]];
                polygons[..count].iter().any(|own| inside(own, at))
            });
            // A hole that touches the edge may seem to be outside.
            let by = places.next().unwrap_or_default();
            for corner in hole.iter_mut() {
                corner.at = [corner.at[0] + by[0], corner.at[1] + by[1]];
            }
        }
        polygons.extend(holes);
        Ok(polygons)
    }

    fn tangled(&self, face: usize) -> Diagnostic {
        self.body.wrong(face, "its edges cross each other")
    }

    fn face(&mut self, face: usize, region: &Region) -> Result<(), Diagnostic> {
        let body = self.body;
        let own = &body.faces[face];
        let plane = scaled(&own.surface, region, self.deviation);
        let polygons = self.polygons(face, &plane, region)?;
        let mut cdt = Plane::new();
        let point = |[u, v]: [f64; 2]| {
            // The library refuses numbers that are almost zero.
            let clean = |x: f64| if x.abs() < 1e-30 { 0.0 } else { x };
            Point2::new(clean(u), clean(v))
        };
        // The points of all places so far.
        let mut nodes: Vec<usize> = Vec::new();
        for polygon in &polygons {
            self.work.spend(150 * polygon.len())?;
            // Neighbours one after the other would make many thin triangles that
            // all change again, so first every second, fourth and so on.
            let mut order: Vec<usize> = Vec::with_capacity(polygon.len());
            let mut stride = polygon.len().next_power_of_two();
            order.push(0);
            while stride > 1 {
                order.extend((stride / 2..polygon.len()).step_by(stride));
                stride /= 2;
            }
            let mut handles = vec![FixedVertexHandle::from_index(0); polygon.len()];
            for k in order {
                let corner = &polygon[k];
                let site = Site { at: point(corner.at), node: corner.node };
                if cdt.all_vertices_on_line() {
                    // The library sorts them all each time.
                    self.work.spend(10 * cdt.num_vertices())?;
                }
                let handle = cdt.insert(site).map_err(|_| self.tangled(face))?;
                match nodes.get(handle.index()) {
                    // Different points at one place would leave a gap.
                    Some(known) if *known != corner.node => return Err(self.tangled(face)),
                    Some(_) => {}
                    None => nodes.push(corner.node),
                }
                handles[k] = handle;
            }
            for (k, from) in handles.iter().enumerate() {
                let to = handles[(k + 1) % handles.len()];
                if *from == to || cdt.exists_constraint(*from, to) {
                    continue;
                }
                // The edges in the way are turned, at worst all of them again for
                // each pair of them.
                let crossed = LineIntersectionIterator::new_from_handles(&cdt, *from, to).count();
                self.work.spend(20 * crossed + crossed.saturating_pow(3) / 64)?;
                if cdt.try_add_constraint(*from, to).len() != 1 {
                    return Err(self.tangled(face));
                }
            }
        }
        if cdt.all_vertices_on_line() {
            return Err(body.wrong(face, "it has no area"));
        }
        let borders = cdt.num_constraints();
        self.fill(&mut cdt, &plane)?;
        if cdt.num_constraints() != borders {
            return Err(self.tangled(face));
        }
        let covered = covered(&cdt);
        for triangle in cdt.inner_faces().filter(|own| covered[own.index()]) {
            let [a, b, c] = triangle.vertices().map(|own| own.data().node);
            // At poles, two corners are the same point.
            if a != b && b != c && c != a {
                self.out.all.push(if own.turned { [a, c, b] } else { [a, b, c] });
                self.out.faces.push(face);
            }
        }
        Ok(())
    }

    /// Adds points until all triangles are near the surface.
    fn fill(&mut self, cdt: &mut Plane, plane: &Scaled) -> Result<(), Diagnostic> {
        if plane.surface.is_plane() {
            return Ok(());
        }
        let point = |own: Point2<f64>| [own.x, own.y];
        let mut high = [0.0_f64; 2];
        for own in cdt.vertices() {
            high = [high[0].max(own.position().x), high[1].max(own.position().y)];
        }
        // First an even grid, if the surface turns both ways.
        let mut wanted: Vec<[f64; 2]> = Vec::new();
        let counts = high.map(|own| own.ceil().clamp(1.0, 200.0));
        let mut i = 1.0;
        while i < counts[0] {
            let mut k = 1.0;
            while k < counts[1] {
                wanted.push([high[0] * i / counts[0], high[1] * k / counts[1]]);
                k += 1.0;
            }
            i += 1.0;
        }
        let mut inner = 0;
        for round in 0..12 {
            let covered = covered(cdt);
            self.work.spend(covered.len() * 15)?;
            if round > 0 {
                wanted.clear();
                for triangle in cdt.inner_faces().filter(|own| covered[own.index()]) {
                    self.bent(&triangle, plane, &mut wanted);
                }
            }
            self.work.spend(100 * wanted.len())?;
            // Only places inside, and none on or very near the edges.
            let margin = if round == 0 { 0.35 } else { 0.0 };
            wanted.retain(|at| match cdt.locate(Point2::new(at[0], at[1])) {
                PositionInTriangulation::OnFace(own) => {
                    let own = cdt.face(own);
                    covered[own.index()]
                        && own.adjacent_edges().iter().all(|edge| {
                            let ends = edge.positions().map(point);
                            !edge.is_constraint_edge() || apart(*at, ends) > margin
                        })
                }
                PositionInTriangulation::OnEdge(own) => {
                    let edge = cdt.directed_edge(own);
                    let beside = edge.face().index();
                    !edge.is_constraint_edge() && covered[beside]
                }
                _ => false,
            });
            if wanted.is_empty() && round > 0 {
                break;
            }
            self.work.spend(150 * wanted.len())?;
            for at in wanted.drain(..) {
                inner += 1;
                if inner > INNER {
                    let text = format!("one face needs more than {INNER} points");
                    return Err(
                        Diagnostic::error("step-limit", text).help("allow a larger deviation")
                    );
                }
                let at = Point2::new(at[0], at[1]);
                if let PositionInTriangulation::OnEdge(own) = cdt.locate(at)
                    && cdt.directed_edge(own).is_constraint_edge()
                {
                    continue;
                }
                let count = cdt.num_vertices();
                let node = self.out.points.len();
                if cdt.insert(Site { at, node }).is_ok() && cdt.num_vertices() > count {
                    self.node(plane.point(point(at)));
                }
            }
        }
        Ok(())
    }

    /// Finds places at which a triangle is far from the surface.
    fn bent(
        &self,
        triangle: &spade::handles::FaceHandle<
            '_,
            spade::handles::InnerTag,
            Site,
            (),
            spade::CdtEdge<()>,
            (),
        >,
        plane: &Scaled,
        wanted: &mut Vec<[f64; 2]>,
    ) {
        let vertices = triangle.vertices();
        let nodes = vertices.map(|own| own.data().node);
        if nodes[0] == nodes[1] || nodes[1] == nodes[2] || nodes[2] == nodes[0] {
            return;
        }
        let points = nodes.map(|node| self.out.points[node]);
        let places = vertices.map(|own| [own.position().x, own.position().y]);
        let mut any = false;
        for edge in triangle.adjacent_edges() {
            let ends = edge.positions().map(|own| [own.x, own.y]);
            if edge.is_constraint_edge() {
                continue;
            }
            let nodes = edge.vertices().map(|own| own.data().node);
            let ends_at = nodes.map(|node| self.out.points[node]);
            let middle = [0, 1].map(|k| f64::midpoint(ends[0][k], ends[1][k]));
            let size = distance(ends_at[0], ends_at[1]);
            let far = crate::body::segment(plane.point(middle), ends_at[0], ends_at[1]);
            let normals = ends.map(|own| plane.normal(own));
            let turns = match normals {
                // A little more than for edges, whose points are given.
                [Some(a), Some(b)] => dot(a, b) < TURN - 0.05,
                _ => false,
            };
            if far > self.deviation || turns && size > 0.05 * self.deviation {
                any = true;
                // The triangle on the other side finds the same place.
                if nodes[0] < nodes[1] || edge.rev().face().is_outer() {
                    wanted.push(middle);
                }
            }
        }
        if !any {
            let middle = [0, 1].map(|k| places.iter().map(|own| own[k]).sum::<f64>() / 3.0);
            let flat = std::array::from_fn(|k| points.iter().map(|own| own[k]).sum::<f64>() / 3.0);
            let normal = crate::vector::cross(sub(points[1], points[0]), sub(points[2], points[0]));
            let size = length(normal);
            let off = dot(sub(plane.point(middle), flat), scale(normal, size.recip()));
            if size > 0.0 && off.abs() > self.deviation {
                wanted.push(middle);
            }
        }
    }
}

/// The distance of a place from a way between two others.
fn apart(at: [f64; 2], [a, b]: [[f64; 2]; 2]) -> f64 {
    let flat = |own: [f64; 2]| [own[0], own[1], 0.0];
    crate::body::segment(flat(at), flat(a), flat(b))
}

/// Which triangles of the plane belong to the face: those from which every
/// way out crosses its border an odd number of times.
fn covered(cdt: &Plane) -> Vec<bool> {
    let mut found: Vec<Option<bool>> = vec![None; cdt.num_all_faces()];
    let outer = cdt.outer_face();
    found[outer.index()] = Some(false);
    let mut open = Vec::new();
    for edge in cdt.convex_hull() {
        // The edges of the hull have the outer face on their left.
        let face = edge.rev().face();
        if found[face.index()].is_none() {
            found[face.index()] = Some(edge.is_constraint_edge());
            open.push(face);
        }
    }
    while let Some(face) = open.pop() {
        let own = found[face.index()] == Some(true);
        let Some(face) = face.as_inner() else { continue };
        for edge in face.adjacent_edges() {
            let next = edge.rev().face();
            if found[next.index()].is_none() {
                found[next.index()] = Some(own != edge.is_constraint_edge());
                open.push(next);
            }
        }
    }
    found.into_iter().map(|own| own == Some(true)).collect()
}

/// Makes triangles for all faces.
pub(crate) fn triangles(
    body: &Body,
    traced: &Traced,
    deviation: f64,
    work: &Work,
) -> Result<Triangles, Diagnostic> {
    let out = Triangles { points: traced.points.clone(), all: Vec::new(), faces: Vec::new() };
    let mut mesher = Mesher { body, deviation, work, out };
    for (face, loops) in traced.loops.iter().enumerate() {
        let region = body.region(face, loops)?;
        mesher.face(face, &region)?;
    }
    Ok(mesher.out)
}
