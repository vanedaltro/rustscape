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
    /// A face. The frame is at the centre of its area, or the nearest point
    /// of a curved one, with z out of the solid.
    Face,
    /// A round edge. The frame is at its centre, with z along its axis.
    Circle,
    /// A straight edge. The frame is in its middle, with z along it.
    Edge,
    /// A corner. The frame has the axes of the part.
    Corner,
}

impl FeatureKind {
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

struct Found {
    origin: Vector,
    /// None for corners.
    along: Option<Vector>,
    radius: Option<f64>,
    far: f64,
}

/// A direction and its opposite are the same axis; this chooses one, by the
/// first of its largest components.
fn canonical(along: Vector) -> Vector {
    let most = along.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    let first = along.iter().find(|x| x.abs() > most - 1e-6).copied().unwrap_or(1.0);
    if first < 0.0 { scale(along, -1.0) } else { along }
}

pub(crate) fn find(solid: &Solid, name: &str, feature: &Feature) -> Result<Frame, Diagnostic> {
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
    let axes = match first.along {
        Some(z) => Axes::new(first.origin, Some(z), Some(across(z))),
        None => Axes::new(first.origin, None, None),
    };
    Ok(crate::shapes::frame(&axes))
}

/// The distance of a place from each face. Triangles find where, and the
/// surface how far.
fn far(solid: &Solid, own: &Measured, near: Vector) -> Result<Vec<f64>, Diagnostic> {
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
        if !far.is_finite() {
            return far;
        }
        let surface = &face.surface;
        let start = surface.project(foot, None);
        let point = surface.point(surface.project(near, Some(start)));
        // Beside its edges, a surface goes on but the face does not.
        if distance(point, foot) <= deviation { distance(point, near) } else { far }
    });
    Ok(exact.collect())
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
    let far = far(solid, own, near)?;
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
        rounds.push(Round { origin, along, radius, from, to, far: far[k] });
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
    let far = far(solid, own, near)?;
    let small = 1e-6 * own.body.size;
    let found = own.body.faces.iter().zip(&own.sum.sides).zip(far).map(|((face, side), far)| {
        let centre = side.centre;
        let radius = face.surface.axis().and_then(|own| own.2);
        // All around an axis, no point of the face is nearest to its centre.
        if let Some((origin, along, _)) = face.surface.axis() {
            let from = sub(centre, origin);
            if length(sub(from, scale(along, dot(from, along)))) <= small {
                return Found { origin: centre, along: Some(canonical(along)), radius, far };
            }
        }
        let uv = face.surface.project(centre, None);
        let normal = face.surface.normal(uv).unwrap_or([0.0, 0.0, 1.0]);
        let normal = if face.turned { scale(normal, -1.0) } else { normal };
        Found { origin: face.surface.point(uv), along: Some(normal), radius, far }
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
