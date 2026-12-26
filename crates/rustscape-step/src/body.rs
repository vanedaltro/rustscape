//! The faces, edges and corners of one solid, and how each face lies in the
//! plane of its two parameters.

use std::collections::HashMap;

use rustscape_ir::Diagnostic;

use crate::curve::Curve;
use crate::surface::{Kind, Surface};
use crate::vector::{Range, Vector, Work, between, distance, lifted, real, unit};

/// How far from a pole the direction from it is certain, in distances at which
/// two points count as one.
const CLEAR: f64 = 100.0;

/// Part of a curve between two corners.
#[derive(Debug, Clone)]
pub(crate) struct Edge {
    /// Its number in the file.
    pub number: u64,
    pub curve: Curve,
    /// Places in the list of corners.
    pub ends: [usize; 2],
    pub from: f64,
    pub to: f64,
}

impl Edge {
    /// `along` tells whether it goes with its curve.
    pub fn new(
        number: u64,
        curve: Curve,
        ends: [usize; 2],
        corners: &[Vector],
        along: bool,
    ) -> Self {
        let Range { from: low, to: high, .. } = curve.range();
        let period = curve.range().period();
        if ends[0] == ends[1] && period.is_some() {
            // All around, beginning at its corner.
            let from = curve.nearest(corners[ends[0]], None);
            let to = if along { from + high - low } else { from - high + low };
            return Self { number, curve, ends, from, to };
        }
        let from = curve.nearest(corners[ends[0]], None);
        let mut to = curve.nearest(corners[ends[1]], None);
        if let Some(period) = period {
            let tiny = 1e-9 * period;
            if along && to <= from + tiny {
                to += period;
            } else if !along && to >= from - tiny {
                to -= period;
            }
            if (to - from).abs() > period {
                to -= period.copysign(to - from);
            }
        }
        Self { number, curve, ends, from, to }
    }
}

/// An edge of a loop, and whether the loop follows it.
pub(crate) type Use = (usize, bool);

#[derive(Debug, Clone)]
pub(crate) struct Face {
    pub number: u64,
    pub name: String,
    pub colour: Option<[f64; 3]>,
    /// Which shell it belongs to; the first is the outer one.
    pub shell: usize,
    pub surface: Surface,
    /// With the face on the left in the plane of u and v.
    pub loops: Vec<Vec<Use>>,
    /// Whether the solid is on the side to which u and v turn anticlockwise.
    pub turned: bool,
}

/// A face as the file has it.
pub(crate) struct Plain {
    pub number: u64,
    pub name: String,
    pub shell: usize,
    pub kind: Kind,
    /// Whether the surface faces out of the solid.
    pub outward: bool,
    /// With the face on the left as seen from outside.
    pub loops: Vec<Vec<Use>>,
}

/// Leaves out edges that a face uses in both directions, such as the seam of
/// a cylinder, and joins or splits the loops there.
fn without_seams(loops: Vec<Vec<Use>>) -> Vec<Vec<Use>> {
    let mut uses: Vec<Use> = Vec::new();
    let mut next: Vec<usize> = Vec::new();
    for own in loops {
        let from = uses.len();
        next.extend((0..own.len()).map(|k| from + (k + 1) % own.len()));
        uses.extend(own);
    }
    let mut places: HashMap<Use, Vec<usize>> = HashMap::new();
    for (k, own) in uses.iter().enumerate() {
        places.entry(*own).or_default().push(k);
    }
    let single = |own: &Use| match places.get(own).map(Vec::as_slice) {
        Some([place]) => Some(*place),
        _ => None,
    };
    let other: Vec<Option<usize>> = uses
        .iter()
        .map(|(edge, along)| single(&(*edge, *along)).and_then(|_| single(&(*edge, !along))))
        .collect();
    let mut seen: Vec<bool> = other.iter().map(Option::is_some).collect();
    let mut found = Vec::new();
    for start in 0..uses.len() {
        let mut own = Vec::new();
        let mut at = start;
        while !seen[at] {
            seen[at] = true;
            own.push(uses[at]);
            at = next[at];
            // Behind a seam, the way goes on after its other side.
            for _ in 0..uses.len() {
                let Some(back) = other[at] else { break };
                at = next[back];
            }
            if other[at].is_some() {
                break;
            }
        }
        if !own.is_empty() {
            found.push(own);
        }
    }
    found
}

fn reversed(loops: &mut [Vec<Use>]) {
    for own in loops {
        own.reverse();
        for (_, along) in own {
            *along = !*along;
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Body {
    pub corners: Vec<Vector>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    /// The middle of the box around it, and the length of its diagonal.
    pub middle: Vector,
    pub size: f64,
    /// The distance at which two points count as one.
    pub near: f64,
}

/// Points along each edge.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    pub at: Vec<f64>,
    /// Places in the list of points of the solid.
    pub nodes: Vec<usize>,
}

/// One point of a loop and the way to the next one.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Step {
    pub uv: [f64; 2],
    pub node: usize,
    /// The edge, its parameters here and at the next point, or none for a way
    /// along a pole, which is a single point.
    pub along: Option<(usize, f64, f64)>,
}

#[derive(Debug, Clone)]
pub(crate) struct Loop {
    pub steps: Vec<Step>,
    /// How often it goes around, in the directions of u and v.
    pub turns: [i32; 2],
}

/// The edges of a solid as lines, and the loops of its faces.
#[derive(Debug, Clone)]
pub(crate) struct Traced {
    /// First the corners, then the points inside edges.
    pub points: Vec<Vector>,
    pub loops: Vec<Vec<Loop>>,
}

/// How a face lies in the plane of u and v.
#[derive(Debug, Clone)]
pub(crate) struct Region {
    pub loops: Vec<Loop>,
    /// All around the lower and upper end, if there is no loop: the value of
    /// v, for a face that includes a pole or all of a torus.
    pub ends: [Option<f64>; 2],
}

/// Twice the area that a loop encloses in the plane of u and v.
pub(crate) fn area(own: &Loop) -> f64 {
    let first = own.steps[0].uv;
    let mut sum = 0.0;
    for (k, step) in own.steps.iter().enumerate() {
        let to = own.steps[(k + 1) % own.steps.len()].uv;
        let [a, b] = [step.uv, to].map(|uv| [uv[0] - first[0], uv[1] - first[1]]);
        sum += a[0] * b[1] - a[1] * b[0];
    }
    sum
}

pub(crate) fn mean_v(own: &Loop) -> f64 {
    own.steps.iter().map(|step| step.uv[1]).sum::<f64>() / real(own.steps.len())
}

impl Body {
    pub fn new(
        corners: Vec<Vector>,
        edges: Vec<Edge>,
        faces: Vec<Plain>,
        near: f64,
    ) -> Result<Self, Diagnostic> {
        let mut samples = corners.clone();
        for edge in &edges {
            for part in [0.25, 0.5, 0.75] {
                samples.push(edge.curve.eval(edge.from + (edge.to - edge.from) * part).0);
            }
        }
        // Balls, rings and vases may have no edges at all.
        for face in faces.iter().filter(|face| face.loops.iter().all(Vec::is_empty)) {
            let surface = Surface::new(face.kind.clone(), &[], near);
            let ranges = [surface.range(0), surface.range(1)];
            if ranges.iter().all(|own| (own.to - own.from).is_finite()) {
                for k in 0..81 {
                    let part = [f64::from(k % 9) / 8.0, f64::from(k / 9) / 8.0];
                    samples.push(surface.point(std::array::from_fn(|way| {
                        ranges[way].from + (ranges[way].to - ranges[way].from) * part[way]
                    })));
                }
            }
        }
        let low: Vector =
            std::array::from_fn(|k| samples.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
        let high: Vector =
            std::array::from_fn(|k| samples.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
        let size = distance(low, high);
        if !(size > 1e-9 && size.is_finite()) {
            return Err(Diagnostic::error("open-solid", "its faces have no size, or no end"));
        }
        // The file says how exact it is, but not everyone says so well.
        let near = near.clamp(1e-9 * size, 1e-5 * size);
        let faces = faces.into_iter().map(|face| {
            let mut loops = without_seams(face.loops);
            let mut around = Vec::new();
            for (edge, _) in loops.iter().flatten() {
                let own = &edges[*edge];
                for part in 0..8 {
                    let t = own.from + (own.to - own.from) * f64::from(part) / 8.0;
                    around.push(own.curve.eval(t).0);
                }
                around.push(corners[own.ends[1]]);
            }
            let surface = Surface::new(face.kind, &around, near);
            let turned = face.outward == surface.swapped;
            if turned {
                reversed(&mut loops);
            }
            let Plain { number, name, shell, .. } = face;
            Face { number, name, colour: None, shell, surface, loops, turned }
        });
        let faces = faces.collect();
        Ok(Self { corners, edges, faces, middle: between(low, high, 0.5), size, near })
    }

    /// Turns the faces of a shell round.
    pub fn turn(&mut self, shell: usize) {
        for face in self.faces.iter_mut().filter(|face| face.shell == shell) {
            face.turned = !face.turned;
            // The loops keep the face on their left: a face that is seen from
            // the other side has the same place in the plane of u and v.
        }
    }

    /// Lines along all edges that keep within `deviation` of them, also where
    /// the parameters of a face are not even, and the loops of all faces.
    pub fn trace(&mut self, deviation: f64, work: &Work) -> Result<Traced, Diagnostic> {
        let mut at = Vec::with_capacity(self.edges.len());
        for edge in &self.edges {
            let own = edge.curve.divided(edge.from, edge.to, deviation);
            work.spend(20 * own.len())?;
            at.push(own);
        }
        // Small faces between an arc and its chord, or between two arcs, would
        // vanish with a line for each edge.
        for own in self.faces.iter().flat_map(|face| &face.loops) {
            if own.iter().map(|(edge, _)| at[*edge].len() - 1).sum::<usize>() >= 6 {
                continue;
            }
            for (edge, _) in own {
                let Edge { curve, from, to, .. } = &self.edges[*edge];
                if at[*edge].len() < 5 && !matches!(curve, Curve::Line { .. }) {
                    let step = (to - from) / 4.0;
                    at[*edge] = vec![*from, from + step, from + 2.0 * step, to - step, *to];
                }
            }
        }
        let mut loops: Vec<Vec<Loop>> = vec![Vec::new(); self.faces.len()];
        let mut again: Vec<usize> = (0..self.faces.len()).collect();
        let mut users: Vec<Vec<usize>> = vec![Vec::new(); self.edges.len()];
        for (k, face) in self.faces.iter().enumerate() {
            for (edge, _) in face.loops.iter().flatten() {
                users[*edge].push(k);
            }
        }
        for round in 0..10 {
            let (points, lines) = self.lines(&at);
            work.spend(8 * points.len())?;
            let mut split: Vec<(usize, f64)> = Vec::new();
            for k in &again {
                let mut found = self.loops(*k, &points, &lines, work)?;
                if found.iter().any(|own| own.turns[1] != 0)
                    && found.iter().all(|own| own.turns[0] == 0)
                {
                    let face = &mut self.faces[*k];
                    face.surface = face.surface.exchanged();
                    face.turned = !face.turned;
                    reversed(&mut face.loops);
                    found = self.loops(*k, &points, &lines, work)?;
                }
                if round < 9 {
                    self.uneven(*k, &found, deviation, &mut split);
                }
                loops[*k] = found;
            }
            if split.is_empty() {
                // Only the numbers of points may have changed for the others.
                for own in loops.iter_mut().flatten().flat_map(|own| &mut own.steps) {
                    if let Some((edge, t, _)) = own.along {
                        let line = &lines[edge];
                        let falls = line.at[0] > line.at[line.at.len() - 1];
                        let k = line
                            .at
                            .partition_point(|other| if falls { *other > t } else { *other < t });
                        own.node = line.nodes[k];
                    }
                }
                return Ok(Traced { points, loops });
            }
            split.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
            split.dedup();
            again.clear();
            for (edge, t) in split {
                at[edge].push(t);
                again.extend(&users[edge]);
            }
            for (edge, own) in self.edges.iter().zip(&mut at) {
                own.sort_by(f64::total_cmp);
                if edge.from > edge.to {
                    own.reverse();
                }
            }
            again.sort_unstable();
            again.dedup();
        }
        unreachable!("the last round splits nothing")
    }

    fn lines(&self, at: &[Vec<f64>]) -> (Vec<Vector>, Vec<Line>) {
        let mut points = self.corners.clone();
        let lines = self.edges.iter().zip(at).map(|(edge, at)| {
            let mut nodes = vec![edge.ends[0]];
            for t in &at[1..at.len() - 1] {
                nodes.push(points.len());
                points.push(edge.curve.eval(*t).0);
            }
            nodes.push(edge.ends[1]);
            Line { at: at.clone(), nodes }
        });
        let lines = lines.collect();
        (points, lines)
    }

    /// The loops of a face in the plane of u and v.
    fn loops(
        &self,
        face: usize,
        points: &[Vector],
        lines: &[Line],
        work: &Work,
    ) -> Result<Vec<Loop>, Diagnostic> {
        let face = &self.faces[face];
        let surface = &face.surface;
        let periods = [0, 1].map(|way| surface.range(way).period());
        let mut found = Vec::new();
        for own in &face.loops {
            // Every point with the way that begins there.
            let mut ways: Vec<(usize, (usize, f64, f64))> = Vec::new();
            for (edge, along) in own {
                let line = &lines[*edge];
                let count = line.at.len() - 1;
                for k in 0..count {
                    let (k, next) = if *along { (k, k + 1) } else { (count - k, count - k - 1) };
                    ways.push((line.nodes[k], (*edge, line.at[k], line.at[next])));
                }
            }
            work.spend(2 * surface.cost() * ways.len())?;
            let searches = surface.searches();
            let pole = |node: usize| surface.pole(points[node], self.near);
            // So near to a pole, the direction from it says little.
            let vague = |node: usize| surface.pole(points[node], CLEAR * self.near).is_some();
            let first = ways.iter().position(|(node, _)| !vague(*node));
            let first = first.or_else(|| ways.iter().position(|(node, _)| pole(*node).is_none()));
            let Some(first) = first else { continue };
            ways.rotate_left(first);
            let place = |point: Vector, near: Option<[f64; 2]>| -> [f64; 2] {
                let uv = surface.project(point, near);
                let Some(near) = near else { return uv };
                std::array::from_fn(|k| periods[k].map_or(uv[k], |p| lifted(uv[k], near[k], p)))
            };
            let start = place(points[ways[0].0], None);
            let mut steps: Vec<Step> = Vec::with_capacity(ways.len());
            let mut last = start;
            for k in 0..ways.len() {
                let (node, along) = ways[k];
                let Some(end) = pole(node) else {
                    if k > 0 {
                        let [u, v] = place(points[node], Some(last));
                        let jump = periods[0].is_some_and(|own| (u - last[0]).abs() > own / 4.0);
                        last = [if jump && vague(node) { last[0] } else { u }, v];
                    }
                    steps.push(Step { uv: last, node, along: Some(along) });
                    continue;
                };
                if k > 0 && pole(ways[k - 1].0).is_some() {
                    // Another point that counts as the pole.
                    steps.push(Step { uv: last, node, along: Some(along) });
                    continue;
                }
                let v = surface.poles[end].unwrap_or(last[1]);
                // The direction in which the edges come to the pole and leave.
                let before = ways[k - 1].1;
                let come = place(self.beside(surface, before.0, before.2), Some(last))[0];
                let rest = ways[k + 1..].iter().take_while(|own| pole(own.0).is_some());
                let leave = rest.last().map_or(along, |own| own.1);
                let go = self.beside(surface, leave.0, leave.1);
                let mut go = place(go, Some([come, last[1]]))[0];
                if let Some(period) = periods[0] {
                    // With the face on the left, the way along the upper pole
                    // goes back and that along the lower one goes on.
                    let turn = (go - come) / period;
                    let turn = turn - turn.floor();
                    let turn = if turn < 1e-6 || turn > 1.0 - 1e-6 { 0.0 } else { turn };
                    let turn = if end == 1 {
                        turn - 1.0
                    } else if turn == 0.0 {
                        1.0
                    } else {
                        turn
                    };
                    go = come + turn * period;
                }
                steps.push(Step { uv: [come, v], node, along: None });
                steps.push(Step { uv: [go, v], node, along: Some(along) });
                last = [go, v];
            }
            let end = place(points[ways[0].0], Some(last));
            // The numbers are small, because each step is less than a turn.
            #[allow(clippy::cast_possible_truncation)]
            let turns = std::array::from_fn(|k| {
                periods[k].map_or(0, |p| ((end[k] - start[k]) / p).round() as i32)
            });
            work.spend(surface.searches() - searches)?;
            found.push(Loop { steps, turns });
        }
        Ok(found)
    }

    /// A place that shows in which direction an edge leaves the pole of a
    /// surface, where it is at `at`.
    ///
    /// Very near to the pole, small errors of the file change the direction
    /// completely, so the tangent of the edge counts only if a place farther
    /// away agrees.
    fn beside(&self, surface: &Surface, edge: usize, at: f64) -> Vector {
        let own = &self.edges[edge];
        let other = if (at - own.from).abs() < (at - own.to).abs() { own.to } else { own.from };
        let (pole, slope) = own.curve.eval(at);
        let clear = CLEAR * self.near;
        let mut chord = pole;
        for part in [1e-3, 3e-3, 0.01, 0.03, 0.1, 0.3, 0.5] {
            let point = own.curve.eval(at + (other - at) * part).0;
            if distance(point, pole) > distance(chord, pole) {
                chord = point;
            }
            if distance(chord, pole) > clear {
                break;
            }
        }
        let way = crate::vector::sub(chord, pole);
        let Some(tangent) = unit(crate::vector::scale(slope, other - at)) else { return chord };
        let far = crate::vector::length(way);
        if surface.is_round() && crate::vector::dot(tangent, way) > 0.95 * far {
            return crate::vector::add(pole, crate::vector::scale(tangent, far));
        }
        chord
    }

    /// Finds where a straight way between two points in the plane of u and v
    /// is far from the edge.
    fn uneven(&self, face: usize, loops: &[Loop], deviation: f64, split: &mut Vec<(usize, f64)>) {
        let surface = &self.faces[face].surface;
        if surface.is_plane() {
            return;
        }
        let periods = [0, 1].map(|way| surface.range(way).period().unwrap_or(0.0));
        for own in loops {
            for (k, step) in own.steps.iter().enumerate() {
                let Some((edge, from, to)) = step.along else { continue };
                let mut next = own.steps[(k + 1) % own.steps.len()].uv;
                if k + 1 == own.steps.len() {
                    next = std::array::from_fn(|k| next[k] + f64::from(own.turns[k]) * periods[k]);
                }
                let middle = std::array::from_fn(|k| f64::midpoint(step.uv[k], next[k]));
                let point = surface.point(middle);
                let line = &self.edges[edge].curve;
                let t = f64::midpoint(from, to);
                let ends = [from, to].map(|t| line.eval(t).0);
                // From the edge as a line, because its parameter need not go
                // with u and v.
                let here = line.eval(t).0;
                let far = segment(point, ends[0], here).min(segment(point, here, ends[1]));
                if far > deviation.max(10.0 * self.near) && distance(ends[0], ends[1]) > self.near {
                    split.push((edge, t));
                }
            }
        }
    }

    /// Finds what a face covers. `loops` are those of the face.
    pub fn region(&self, face: usize, loops: &[Loop]) -> Result<Region, Diagnostic> {
        let own = &self.faces[face];
        let surface = &own.surface;
        let mut loops = loops.to_vec();
        let around: Vec<i32> = loops.iter().map(|own| own.turns[0]).filter(|n| *n != 0).collect();
        let odd = loops.iter().any(|own| own.turns[1] != 0);
        let tangled = || self.wrong(face, "its edges go around it in a way that is not understood");
        if odd {
            return Err(tangled());
        }
        match around[..] {
            [1, -1] | [-1, 1] => {
                if let Some(period) = surface.range(1).period() {
                    let low = loops.iter().find(|own| own.turns[0] == 1).map_or(0.0, mean_v);
                    for own in loops.iter_mut().filter(|own| own.turns[0] == -1) {
                        let turns = ((low - mean_v(own)) / period).floor() + 1.0;
                        shift(own, [0.0, turns * period]);
                    }
                }
                Ok(Region { loops, ends: [None; 2] })
            }
            [turn @ (1 | -1)] => {
                let end = usize::from(turn == 1);
                let pole = surface.poles[end];
                let pole = pole.ok_or_else(|| self.wrong(face, "it has no edge on one side"))?;
                let mut ends = [None; 2];
                ends[end] = Some(pole);
                Ok(Region { loops, ends })
            }
            [] if loops.iter().map(area).sum::<f64>() > 0.0 => {
                Ok(Region { loops, ends: [None; 2] })
            }
            [] => {
                if let [Some(low), Some(high)] = surface.poles {
                    return Ok(Region { loops, ends: [Some(low), Some(high)] });
                }
                if let (Some(_), Some(period)) =
                    (surface.range(0).period(), surface.range(1).period())
                {
                    let low = free(&loops, period, surface.range(1).from).ok_or_else(tangled)?;
                    for own in &mut loops {
                        let turns = ((mean_v(own) - low) / period).floor();
                        shift(own, [0.0, -turns * period]);
                    }
                    return Ok(Region { loops, ends: [Some(low), Some(low + period)] });
                }
                Err(self.wrong(face, "its edges do not enclose it"))
            }
            _ => Err(tangled()),
        }
    }

    /// An error about one face.
    pub fn wrong(&self, face: usize, why: &str) -> Diagnostic {
        let text = format!("{} cannot be used: {why}", self.face(face));
        Diagnostic::error("open-solid", text)
            .help("repair the part in the program that made it, or give its mass and inertia")
    }

    /// What messages call a face.
    pub fn face(&self, face: usize) -> String {
        let own = &self.faces[face];
        let name = if own.name.is_empty() || own.name == "NONE" {
            String::new()
        } else {
            format!(" `{}`", own.name)
        };
        let points = own.loops.iter().flatten().map(|(edge, _)| {
            let edge = &self.edges[*edge];
            edge.curve.eval(f64::midpoint(edge.from, edge.to)).0
        });
        let points: Vec<Vector> = points.collect();
        let place = if points.is_empty() {
            String::new()
        } else {
            let middle: Vector = std::array::from_fn(|k| {
                points.iter().map(|p| p[k]).sum::<f64>() / real(points.len())
            });
            format!(" near {}", crate::place(middle))
        };
        format!("face{name} #{} ({}{place})", own.number, own.surface.kind.word())
    }

    /// Edges that the faces do not use once in each direction, with a face.
    pub fn loose(&self) -> Vec<(usize, usize)> {
        let mut balance: Vec<(i32, usize)> = vec![(0, 0); self.edges.len()];
        for (k, face) in self.faces.iter().enumerate() {
            for (edge, along) in face.loops.iter().flatten() {
                // Loops of turned faces go the other way as seen from outside.
                balance[*edge].0 += if *along == face.turned { -1 } else { 1 };
                balance[*edge].1 = k;
            }
        }
        let open = balance.iter().enumerate().filter(|(_, (sum, _))| *sum != 0);
        open.map(|(edge, (_, face))| (edge, *face)).collect()
    }
}

pub(crate) fn shift(own: &mut Loop, by: [f64; 2]) {
    for step in &mut own.steps {
        step.uv = [step.uv[0] + by[0], step.uv[1] + by[1]];
    }
}

/// The distance of a point from a straight line between two others.
pub(crate) fn segment(point: Vector, a: Vector, b: Vector) -> f64 {
    let Some(along) = unit(crate::vector::sub(b, a)) else { return distance(point, a) };
    let far = crate::vector::dot(crate::vector::sub(point, a), along);
    let far = far.clamp(0.0, distance(a, b));
    distance(point, crate::vector::add(a, crate::vector::scale(along, far)))
}

/// A value of v that no loop reaches, in the middle of the widest gap.
fn free(loops: &[Loop], period: f64, start: f64) -> Option<f64> {
    let mut covered: Vec<[f64; 2]> = Vec::new();
    for own in loops {
        let low = own.steps.iter().map(|step| step.uv[1]).fold(f64::INFINITY, f64::min);
        let high = own.steps.iter().map(|step| step.uv[1]).fold(f64::NEG_INFINITY, f64::max);
        let turns = ((low - start) / period).floor() * period;
        covered.push([low - turns, high - turns]);
    }
    let Some(first) = covered.iter().map(|own| own[0]).reduce(f64::min) else { return Some(start) };
    covered.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut best = (0.0, start);
    let mut end = covered[0][1];
    for [low, high] in covered.into_iter().skip(1).chain([[first + period; 2]]) {
        if low - end > best.0 {
            best = (low - end, f64::midpoint(low, end));
        }
        end = end.max(high);
    }
    (best.0 > 1e-6 * period).then_some(best.1)
}
