//! Frames on faces, holes, edges and corners.
//!
//! A feature is found by its geometry and not by its number or place in the
//! file, because these change with every export. Its frame does not depend on
//! how the file describes it either: a cylinder has the same frame whether it
//! is one face or two halves, and wherever the file puts its origin.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, Vector};

use crate::curve::Curve;
use crate::solid::{Measured, Solid};
use crate::spots::Spot;
use crate::vector::{Axes, across, add, between, distance, dot, length, scale, sub, unit};

/// How far a feature may be from the given place, relative to the size of the
/// solid, if nothing else is given.
const WITHIN: f64 = 0.02;

/// What a frame is placed on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FeatureKind {
    /// The axis of a cylinder, cone or another round face. The frame is in the
    /// middle of the face, with z along the axis.
    Axis,
    /// A face, with z out of the solid. The frame of a flat face is at the
    /// centre of its area, and that of a curved one at its point nearest to
    /// the given place.
    Face,
    /// A round edge. The frame is at its centre, with z along its axis.
    Circle,
    /// A straight edge. The frame is in its middle, with z along it.
    Edge,
    /// A corner. The frame has the axes of the part.
    Corner,
}

impl FeatureKind {
    /// The word for it in marks and for programs.
    #[must_use]
    pub fn mark(self) -> &'static str {
        match self {
            Self::Axis => "axis",
            Self::Face => "face",
            Self::Circle => "circle",
            Self::Edge => "edge",
            Self::Corner => "corner",
        }
    }

    /// The kind with a [`mark`](Self::mark).
    #[must_use]
    pub fn marked(word: &str) -> Option<Self> {
        let all = [Self::Axis, Self::Face, Self::Circle, Self::Edge, Self::Corner];
        all.into_iter().find(|own| own.mark() == word)
    }

    fn word(self) -> &'static str {
        match self {
            Self::Axis => "axis",
            Self::Face => "face",
            Self::Circle => "circle",
            Self::Edge => "straight edge",
            Self::Corner => "corner",
        }
    }
}

/// A feature of a solid, named by a place on it or near it.
///
/// ```
/// use rustscape_step::Feature;
///
/// // The hole of 6 mm at x = 40 mm.
/// let hole = Feature::axis([0.04, 0.0, 0.0]).radius(0.003);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    /// What it is.
    pub kind: FeatureKind,
    /// A place on it, its axis or its centre in m, as the part sees it.
    pub near: Vector,
    /// Its radius in m, to choose among round ones with the same axis.
    pub radius: Option<f64>,
    /// How far it may be from the place in m; 2 percent of the size of the
    /// solid if nothing is given.
    pub within: Option<f64>,
}

impl Feature {
    fn new(kind: FeatureKind, near: Vector) -> Self {
        Self { kind, near, radius: None, within: None }
    }

    /// The axis of a round face such as a hole, with a place on the axis or
    /// the face.
    #[must_use]
    pub fn axis(near: Vector) -> Self {
        Self::new(FeatureKind::Axis, near)
    }

    /// A face, with a place on it.
    #[must_use]
    pub fn face(near: Vector) -> Self {
        Self::new(FeatureKind::Face, near)
    }

    /// A round edge, with a place on it or its centre.
    #[must_use]
    pub fn circle(near: Vector) -> Self {
        Self::new(FeatureKind::Circle, near)
    }

    /// A straight edge, with a place on it.
    #[must_use]
    pub fn edge(near: Vector) -> Self {
        Self::new(FeatureKind::Edge, near)
    }

    /// A corner.
    #[must_use]
    pub fn corner(near: Vector) -> Self {
        Self::new(FeatureKind::Corner, near)
    }

    /// The same with a radius in m, to 1 part in 1000.
    #[must_use]
    pub fn radius(self, radius: f64) -> Self {
        Self { radius: Some(radius), ..self }
    }

    /// The same, but it may be this far from the place, in m.
    #[must_use]
    pub fn within(self, within: f64) -> Self {
        Self { within: Some(within), ..self }
    }
}

/// What a [`Site`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum SiteKind {
    /// A round hole.
    Hole,
    /// A round pin or the round outside of a part.
    Pin,
    /// A flat face.
    Flat,
}

impl SiteKind {
    /// The word for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Hole => "hole",
            Self::Pin => "pin",
            Self::Flat => "flat",
        }
    }
}

/// A place of a part where a joint could be: a hole, a pin or a flat face.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Site {
    /// What it is.
    pub kind: SiteKind,
    /// Its frame as the part sees it, as [`Part::frame`](crate::Part::frame)
    /// gives it: in the middle, with z along the axis of a hole or pin and out
    /// of a flat face.
    pub frame: Frame,
    /// The radius of a hole or pin in m.
    pub radius: Option<f64>,
    /// The length of a hole or pin along its axis in m.
    pub length: Option<f64>,
    /// The area of a flat face in m^2.
    pub area: Option<f64>,
    /// What finds it again on the part.
    pub feature: Feature,
}

struct Found {
    origin: Vector,
    /// None for corners.
    along: Option<Vector>,
    radius: Option<f64>,
    far: f64,
}

impl Found {
    fn frame(&self) -> Frame {
        let axes = match self.along {
            Some(z) => Axes::new(self.origin, Some(z), Some(across(z))),
            None => Axes::new(self.origin, None, None),
        };
        crate::shapes::frame(&axes)
    }
}

/// A direction and its opposite are the same axis; this chooses one, by the
/// first of its largest components.
fn canonical(along: Vector) -> Vector {
    let most = along.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    let first = along.iter().find(|x| x.abs() > most - 1e-6).copied().unwrap_or(1.0);
    if first < 0.0 { scale(along, -1.0) } else { along }
}

/// The frame on the feature that is nearest to a place, and how far it is.
pub(crate) fn find(
    solid: &Solid,
    name: &str,
    feature: &Feature,
) -> Result<(Frame, f64), Diagnostic> {
    let (found, far) = search(solid, name, feature)?;
    Ok((found.frame(), far))
}

/// The feature that is nearest to the place of another one, in such a way that
/// it is found again without a distance.
pub(crate) fn nearest_of(solid: &Solid, feature: &Feature) -> Result<Spot, Diagnostic> {
    let (found, away) = search(solid, "spot", feature)?;
    let round = matches!(feature.kind, FeatureKind::Axis | FeatureKind::Circle);
    // The place of a face stays, because the centre of a face can be in a hole.
    let near = if feature.kind == FeatureKind::Face { feature.near } else { found.origin };
    let radius = found.radius.filter(|_| round);
    let frame = found.frame();
    Ok(Spot { feature: Feature { kind: feature.kind, near, radius, within: None }, frame, away })
}

/// Whether the straight edge with this middle is only where a file divides a
/// round face, so that nobody sees it.
pub(crate) fn is_seam(solid: &Solid, middle: Vector) -> Result<bool, Diagnostic> {
    let body = &solid.measured()?.body;
    let small = 1e-6 * body.size;
    let here = |edge: usize| {
        let [a, b] = body.edges[edge].ends.map(|k| body.corners[k]);
        distance(between(a, b, 0.5), middle) <= small
    };
    let mut normals = Vec::new();
    for face in &body.faces {
        for (edge, _) in face.loops.iter().flatten() {
            if matches!(body.edges[*edge].curve, Curve::Line { .. }) && here(*edge) {
                let normal = face.surface.facing(face.surface.project(middle, None));
                let turned = if face.turned { -1.0 } else { 1.0 };
                normals.extend(normal.map(|own| scale(own, turned)));
            }
        }
    }
    let first = normals.first().copied();
    // No face has an edge that it would use in both directions.
    Ok(first.is_none_or(|first| normals.iter().all(|own| dot(first, *own) > 1.0 - 1e-9)))
}

fn search(solid: &Solid, name: &str, feature: &Feature) -> Result<(Found, f64), Diagnostic> {
    let own = solid.measured()?;
    let numbers = feature.near.iter().chain(&feature.radius).chain(&feature.within);
    if numbers.clone().any(|x| !x.is_finite()) {
        let text = format!("the place of the frame `{name}` is not finite");
        return Err(Diagnostic::error("invalid-argument", text));
    }
    let mut found = match feature.kind {
        FeatureKind::Axis => axes(solid, own, feature.near)?,
        FeatureKind::Face => faces(solid, own, feature.near)?,
        FeatureKind::Circle => circles(own, feature.near),
        FeatureKind::Edge => edges(own, feature.near),
        FeatureKind::Corner => corners(own, feature.near),
    };
    found.sort_by(|a, b| a.far.total_cmp(&b.far));
    let size = own.body.size;
    let within = feature.within.unwrap_or(WITHIN * size);
    let fits = |own: &&Found| {
        let radius = match (feature.radius, own.radius) {
            (Some(wanted), Some(radius)) => (radius - wanted).abs() <= 1e-3 * wanted.abs(),
            (Some(_), None) => false,
            (None, _) => true,
        };
        radius && own.far <= within
    };
    let near: Vec<&Found> = found.iter().filter(fits).collect();
    let kind = feature.kind.word();
    let list = |all: &mut dyn Iterator<Item = &Found>| {
        let texts = all.map(|own| {
            let mut text = format!("one at {}", crate::place(own.origin));
            if let Some(along) = own.along {
                let [x, y, z] = along.map(|x| (x * 1e3).round() / 1e3 + 0.0);
                let _ = write!(text, " along ({x}, {y}, {z})");
            }
            if let Some(radius) = own.radius {
                let _ = write!(text, " with radius {} mm", (radius * 1e6).round() / 1e3);
            }
            text + &format!(", {} mm away", (own.far * 1e6).round() / 1e3)
        });
        texts.collect::<Vec<String>>().join("; ")
    };
    let Some(first) = near.first() else {
        let mut text = format!(
            "the solid `{}` has no {kind} for the frame `{name}` within {} mm of {}",
            solid.name(),
            (within * 1e6).round() / 1e3,
            crate::place(feature.near)
        );
        if let Some(radius) = feature.radius {
            let _ = write!(text, " with radius {} mm", (radius * 1e6).round() / 1e3);
        }
        let help = if found.is_empty() {
            format!("the solid has nothing of this kind at all ({kind})")
        } else {
            format!("nearest are: {}", list(&mut found.iter().take(3)))
        };
        return Err(Diagnostic::error("no-feature", text).help(help));
    };
    // Others that are just as near, but would give another frame.
    let differs = |own: &&&Found| {
        let turned = match (first.along, own.along) {
            (Some(a), Some(b)) => dot(a, b) < 1.0 - 1e-9,
            _ => false,
        };
        own.far <= first.far + 1e-6 * size
            && (turned || distance(own.origin, first.origin) > 1e-6 * size)
    };
    let others: Vec<&Found> = near.iter().filter(differs).copied().collect();
    if !others.is_empty() {
        let text = format!(
            "several features of the solid `{}` are equally near to the frame `{name}` at {}: {}",
            solid.name(),
            crate::place(feature.near),
            list(&mut std::iter::once(*first).chain(others.into_iter().take(2)))
        );
        let help = "give a place that is on only one of them, or a radius";
        return Err(Diagnostic::error("ambiguous-feature", text).help(help));
    }
    Ok((Found { ..**first }, first.far))
}

/// A pin or a hole: round faces around one axis that follow each other.
#[derive(Debug, Clone)]
pub(crate) struct Rod {
    /// A point of the axis in the middle of the faces.
    pub middle: Vector,
    pub along: Vector,
    pub radius: f64,
    /// Half its length.
    pub half: f64,
    /// Whether the solid is outside of it.
    pub hole: bool,
    /// How much of a whole cylinder the faces are.
    pub share: f64,
}

/// A flat face as its triangles.
#[derive(Debug, Clone)]
pub(crate) struct Flat {
    /// Out of the solid.
    pub normal: Vector,
    /// The centre of its area, which can be in a hole of it.
    pub centre: Vector,
    /// A place on the face, far from its edges.
    pub point: Vector,
    pub area: f64,
    pub triangles: Vec<[Vector; 3]>,
}

/// The cylinders and flat faces of a solid.
pub(crate) fn pieces(solid: &Solid) -> Result<(Vec<Rod>, Vec<Flat>), Diagnostic> {
    let own = solid.measured()?;
    let all = solid.triangles()?;
    let mut faces: Vec<Vec<[Vector; 3]>> = vec![Vec::new(); own.body.faces.len()];
    for (triangle, face) in all.all.iter().zip(&all.faces) {
        faces[*face].push(triangle.map(|k| all.points[k]));
    }
    let small = 1e-6 * own.body.size;
    // Twice the area of a triangle, along its normal.
    let area = |[a, b, c]: &[Vector; 3]| crate::vector::cross(sub(*b, *a), sub(*c, *a));
    let (mut rods, mut flats) = (Vec::<Rod>::new(), Vec::new());
    let mut areas: Vec<f64> = Vec::new();
    for ((face, side), triangles) in own.body.faces.iter().zip(&own.sum.sides).zip(faces) {
        let total = triangles.iter().map(|own| length(area(own))).sum::<f64>() / 2.0;
        if face.surface.is_plane() || is_flat(&triangles, small) {
            let largest = triangles
                .iter()
                .max_by(|a, b| length(area(a)).total_cmp(&length(area(b))))
                .copied();
            let Some(largest) = largest else { continue };
            let Some(normal) = unit(area(&largest)) else { continue };
            let [a, b, c] = largest;
            let point = scale(add(add(a, b), c), 1.0 / 3.0);
            flats.push(Flat { normal, centre: side.centre, point, area: side.area, triangles });
            continue;
        }
        let Some((origin, along, Some(radius))) = face.surface.axis() else { continue };
        let along = canonical(along);
        let origin = add(origin, scale(along, dot(sub(own.body.middle, origin), along)));
        let (mut from, mut to, mut outward) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
        for triangle in &triangles {
            for point in triangle {
                let at = dot(sub(*point, origin), along);
                (from, to) = (from.min(at), to.max(at));
            }
            let [a, b, c] = *triangle;
            let from_axis = sub(scale(add(add(a, b), c), 1.0 / 3.0), origin);
            outward +=
                dot(from_axis, area(triangle)) - dot(from_axis, along) * dot(along, area(triangle));
        }
        if to - from <= small || radius <= small {
            continue;
        }
        let new = Rod {
            middle: add(origin, scale(along, f64::midpoint(from, to))),
            along,
            radius,
            half: (to - from) / 2.0,
            hole: outward < 0.0,
            share: 0.0,
        };
        // Pieces of one cylinder are one.
        let mut joined = (new, total);
        while let Some(k) = rods.iter().position(|own| one_cylinder(own, &joined.0, small)) {
            let (other, more) = (rods.remove(k), areas.remove(k));
            joined = (together(&joined.0, &other), joined.1 + more);
        }
        rods.push(joined.0);
        areas.push(joined.1);
    }
    for (rod, area) in rods.iter_mut().zip(areas) {
        rod.share = area / (std::f64::consts::TAU * rod.radius * 2.0 * rod.half);
    }
    Ok((rods, flats))
}

/// Whether triangles lie in one plane, as those of a net can.
fn is_flat(triangles: &[[Vector; 3]], small: f64) -> bool {
    let normal = triangles
        .iter()
        .map(|[a, b, c]| crate::vector::cross(sub(*b, *a), sub(*c, *a)))
        .max_by(|a, b| length(*a).total_cmp(&length(*b)));
    let Some(normal) = normal.and_then(unit) else { return false };
    let first = triangles[0][0];
    triangles.iter().flatten().all(|own| dot(sub(*own, first), normal).abs() <= small)
}

/// Whether two pieces lie around one axis and touch or overlap along it.
fn one_cylinder(a: &Rod, b: &Rod, small: f64) -> bool {
    let way = sub(b.middle, a.middle);
    let shift = dot(way, a.along);
    a.hole == b.hole
        && (a.radius - b.radius).abs() <= small
        && dot(a.along, b.along) > 1.0 - 1e-12
        && length(sub(way, scale(a.along, shift))) <= small
        && shift.abs() <= a.half + b.half + small
}

fn together(a: &Rod, b: &Rod) -> Rod {
    let shift = dot(sub(b.middle, a.middle), a.along);
    let (from, to) = ((-a.half).min(shift - b.half), a.half.max(shift + b.half));
    let middle = add(a.middle, scale(a.along, f64::midpoint(from, to)));
    Rod { middle, half: (to - from) / 2.0, ..a.clone() }
}

/// How far a place is from each face, and the nearest point there. Triangles
/// find where, and the surface how far.
fn nearest(solid: &Solid, own: &Measured, near: Vector) -> Result<Vec<Near>, Diagnostic> {
    let triangles = solid.triangles()?;
    let mut found = vec![(f64::INFINITY, near); own.body.faces.len()];
    for (triangle, face) in triangles.all.iter().zip(&triangles.faces) {
        let foot = foot(near, triangle.map(|k| triangles.points[k]));
        let far = distance(foot, near);
        if far < found[*face].0 {
            found[*face] = (far, foot);
        }
    }
    let deviation = 2.0 * 1e-3 * own.body.size;
    let exact = found.into_iter().zip(&own.body.faces).map(|((far, foot), face)| {
        let surface = &face.surface;
        let start = surface.project(foot, None);
        let uv = surface.project(near, Some(start));
        let point = surface.point(uv);
        // Beside its edges, a surface goes on but the face does not.
        if far.is_finite() && distance(point, foot) <= deviation {
            Near { far: distance(point, near), uv }
        } else {
            Near { far, uv: start }
        }
    });
    Ok(exact.collect())
}

#[derive(Clone, Copy)]
struct Near {
    far: f64,
    uv: [f64; 2],
}

/// The point of a triangle that is nearest to a place.
fn foot(near: Vector, [a, b, c]: [Vector; 3]) -> Vector {
    let normal = crate::vector::cross(sub(b, a), sub(c, a));
    let sides = [[a, b], [b, c], [c, a]];
    let inside = length(normal) > 0.0
        && sides
            .iter()
            .all(|[p, q]| dot(crate::vector::cross(sub(*q, *p), sub(near, *p)), normal) >= 0.0);
    if inside {
        let off = dot(sub(near, a), normal) / dot(normal, normal);
        return sub(near, scale(normal, off));
    }
    let on = |[p, q]: [Vector; 2]| {
        let way = sub(q, p);
        let square = dot(way, way);
        let part = if square > 0.0 { dot(sub(near, p), way) / square } else { 0.0 };
        between(p, q, part.clamp(0.0, 1.0))
    };
    let feet = sides.map(on);
    feet.into_iter()
        .fold(a, |best, own| if distance(own, near) < distance(best, near) { own } else { best })
}

/// Faces around one axis, between two places along it.
struct Round {
    origin: Vector,
    along: Vector,
    radius: Option<f64>,
    from: f64,
    to: f64,
    far: f64,
}

fn axes(solid: &Solid, own: &Measured, near: Vector) -> Result<Vec<Found>, Diagnostic> {
    let nearest = nearest(solid, own, near)?;
    let triangles = solid.triangles()?;
    let small = 1e-6 * own.body.size;
    let mut rounds: Vec<Round> = Vec::new();
    for (k, face) in own.body.faces.iter().enumerate() {
        let Some((origin, along, radius)) = face.surface.axis() else { continue };
        let along = canonical(along);
        // The point of the axis that is nearest to the middle of the solid.
        let origin = add(origin, scale(along, dot(sub(own.body.middle, origin), along)));
        let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
        for (triangle, _) in
            triangles.all.iter().zip(&triangles.faces).filter(|(_, own)| **own == k)
        {
            for node in triangle {
                let at = dot(sub(triangles.points[*node], origin), along);
                (from, to) = (from.min(at), to.max(at));
            }
        }
        if from > to {
            continue;
        }
        rounds.push(Round { origin, along, radius, from, to, far: nearest[k].far });
    }
    // Halves of one cylinder are one, as are pieces that follow each other.
    let mut joined: Vec<Round> = Vec::new();
    rounds.sort_by(|a, b| a.from.total_cmp(&b.from));
    for round in rounds {
        let same = joined.iter_mut().find(|own| {
            let radius = match (own.radius, round.radius) {
                (Some(a), Some(b)) => (a - b).abs() <= small && round.from <= own.to + small,
                // Other faces only if they are beside each other.
                (None, None) => {
                    (round.from - own.from).abs() <= small && (round.to - own.to).abs() <= small
                }
                _ => false,
            };
            radius
                && dot(own.along, round.along) > 1.0 - 1e-12
                && distance(own.origin, round.origin) <= small
        });
        match same {
            Some(own) => {
                own.to = own.to.max(round.to);
                own.far = own.far.min(round.far);
            }
            None => joined.push(round),
        }
    }
    let found = joined.into_iter().map(|own| {
        let at = dot(sub(near, own.origin), own.along).clamp(own.from, own.to);
        let foot = add(own.origin, scale(own.along, at));
        Found {
            origin: add(own.origin, scale(own.along, f64::midpoint(own.from, own.to))),
            along: Some(own.along),
            radius: own.radius,
            far: own.far.min(distance(foot, near)),
        }
    });
    Ok(found.collect())
}

fn faces(solid: &Solid, own: &Measured, near: Vector) -> Result<Vec<Found>, Diagnostic> {
    let nearest = nearest(solid, own, near)?;
    let found = own.body.faces.iter().zip(&own.sum.sides).zip(nearest).map(|((face, side), at)| {
        let surface = &face.surface;
        // The centre of a round face would depend on how the file divides it.
        let uv = if surface.is_plane() { surface.project(side.centre, None) } else { at.uv };
        let normal = surface.facing(uv).unwrap_or([0.0, 0.0, 1.0]);
        let normal = if face.turned { scale(normal, -1.0) } else { normal };
        Found {
            origin: surface.point(uv),
            along: Some(normal),
            radius: surface.axis().and_then(|own| own.2),
            far: at.far,
        }
    });
    Ok(found.collect())
}

fn circles(own: &Measured, near: Vector) -> Vec<Found> {
    let small = 1e-6 * own.body.size;
    let mut found: Vec<Found> = Vec::new();
    for edge in &own.body.edges {
        let Curve::Ellipse { axes, radii: [a, b] } = &edge.curve else { continue };
        if (a - b).abs() > 1e-9 * a {
            continue;
        }
        let along = canonical(axes.z);
        let t = edge.curve.nearest(near, None);
        let (low, high) = (edge.from.min(edge.to), edge.from.max(edge.to));
        let turns = ((low - t) / std::f64::consts::TAU).ceil();
        let on = t + turns * std::f64::consts::TAU <= high;
        let ends = edge.ends.map(|k| own.body.corners[k]);
        let far = if on {
            distance(edge.curve.eval(t).0, near)
        } else {
            distance(ends[0], near).min(distance(ends[1], near))
        };
        let far = far.min(distance(axes.origin, near));
        // Arcs of one circle are one.
        let same = found.iter_mut().find(|own| {
            distance(own.origin, axes.origin) <= small
                && own.radius.is_some_and(|own| (own - a).abs() <= small)
                && own.along.is_some_and(|own| dot(own, along) > 1.0 - 1e-12)
        });
        match same {
            Some(own) => own.far = own.far.min(far),
            None => {
                found.push(Found {
                    origin: axes.origin,
                    along: Some(along),
                    radius: Some(*a),
                    far,
                });
            }
        }
    }
    found
}

fn edges(own: &Measured, near: Vector) -> Vec<Found> {
    let lines = own.body.edges.iter().filter(|edge| matches!(edge.curve, Curve::Line { .. }));
    let found = lines.filter_map(|edge| {
        let [a, b] = edge.ends.map(|k| own.body.corners[k]);
        Some(Found {
            origin: between(a, b, 0.5),
            along: Some(canonical(unit(sub(b, a))?)),
            radius: None,
            far: crate::body::segment(near, a, b),
        })
    });
    found.collect()
}

fn corners(own: &Measured, near: Vector) -> Vec<Found> {
    let corner =
        |p: &Vector| Found { origin: *p, along: None, radius: None, far: distance(*p, near) };
    own.body.corners.iter().map(corner).collect()
}
