//! Makes curves, surfaces and solids from records.

use std::collections::HashMap;
use std::f64::consts::FRAC_PI_2;

use rustscape_ir::Diagnostic;

use crate::body::{Body, Edge, Plain, Use};
use crate::curve::Curve;
use crate::records::{Record, Values, invalid};
use crate::spline::{Knots, Net, Spline, Weighted, weighted};
use crate::surface::Kind;
use crate::vector::{Axes, Vector, sub, unit};

/// How deep a curve may refer to others.
const DEPTH: usize = 8;

/// What numbers in a part of the file mean.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Units {
    /// Metres of one unit of length.
    pub length: f64,
    /// Radians of one unit of angle.
    pub angle: f64,
    /// The distance in m at which two points count as one.
    pub near: f64,
}

pub(crate) struct Shapes {
    pub units: Units,
}

/// The kinds of solids that are read.
pub(crate) const SOLIDS: [&str; 3] = ["MANIFOLD_SOLID_BREP", "BREP_WITH_VOIDS", "FACETED_BREP"];

pub(crate) fn unsupported(record: &Record, what: &str) -> Diagnostic {
    let text = format!(
        "{what} #{} is of the kind {}, which cannot be read",
        record.number(),
        record.names()
    );
    Diagnostic::error("step-unsupported", text)
        .help("export the part with other settings, such as AP214 or AP242 with exact solids")
}

/// Lists while a solid is read.
#[derive(Default)]
struct Parts {
    corners: Vec<Vector>,
    /// By the numbers of their records.
    places: HashMap<u64, usize>,
    edges: Vec<Edge>,
    known: HashMap<u64, usize>,
    /// Straight edges of loops that are only points, by their ends.
    straight: HashMap<[usize; 2], usize>,
}

/// One part of a record, or an error that says what it is instead.
fn part<'a>(record: &Record<'a>, name: &str) -> Result<Values<'a>, Diagnostic> {
    record.part(name).ok_or_else(|| {
        let found = record.names();
        invalid(format!("#{} should be {name} and is {found}", record.number()))
    })
}

fn direction(record: &Record) -> Result<Vector, Diagnostic> {
    let list = part(record, "DIRECTION")?.reals(1)?;
    let own: Option<Vector> = list.try_into().ok();
    own.and_then(unit)
        .ok_or_else(|| invalid(format!("#{} should be a direction in space", record.number())))
}

impl<'a> Shapes {
    fn length(&self, values: &Values, place: usize) -> Result<f64, Diagnostic> {
        let own = values.real(place)? * self.units.length;
        if own.abs() < 1e9 { Ok(own) } else { Err(invalid("a length is larger than a million km")) }
    }

    /// A length above zero.
    fn size(&self, record: &Record, place: usize) -> Result<f64, Diagnostic> {
        let own = self.length(&record.only(), place)?;
        if own > 1e-12 {
            return Ok(own);
        }
        let text = format!("#{} ({}): a radius is not above zero", record.number(), record.names());
        Err(invalid(text))
    }

    pub fn point(&self, record: &Record<'a>) -> Result<Vector, Diagnostic> {
        let list = part(record, "CARTESIAN_POINT")?.list(1)?;
        if list.len() != 3 {
            let text = format!("#{} should be a point in space", record.number());
            return Err(invalid(text));
        }
        Ok([self.length(&list, 0)?, self.length(&list, 1)?, self.length(&list, 2)?])
    }

    pub fn axes(&self, record: &Record<'a>) -> Result<Axes, Diagnostic> {
        let turned = record.is("AXIS1_PLACEMENT");
        let values = if turned { record.only() } else { part(record, "AXIS2_PLACEMENT_3D")? };
        let origin = self.point(&values.record(1)?)?;
        let way = |place: usize| -> Result<Option<Vector>, Diagnostic> {
            values.maybe(place)?.map(|own| direction(&own)).transpose()
        };
        Ok(Axes::new(origin, way(2)?, if turned { None } else { way(3)? }))
    }

    fn points(&self, values: &Values<'a>, place: usize) -> Result<Vec<Vector>, Diagnostic> {
        values.records(place)?.iter().map(|own| self.point(own)).collect()
    }

    /// Knots from a record that has them, or those that its kind implies.
    fn knots(
        record: &Record<'a>,
        way: usize,
        degree: usize,
        count: usize,
        first: usize,
        shape: &str,
    ) -> Result<Knots, Diagnostic> {
        let kinds = if shape == "CURVE" { 1 } else { 2 };
        if let Some(values) = record.part(&format!("B_SPLINE_{shape}_WITH_KNOTS")) {
            let (counts, knots) = (values.wholes(first + way)?, values.reals(first + kinds + way)?);
            return Knots::new(degree, count, &knots, &counts);
        }
        if record.is(&format!("BEZIER_{shape}")) {
            Knots::pieces(degree, count)
        } else if record.is(&format!("QUASI_UNIFORM_{shape}")) {
            Knots::even(degree, count, true)
        } else if record.is(&format!("UNIFORM_{shape}")) {
            Knots::even(degree, count, false)
        } else {
            Err(unsupported(record, "the spline"))
        }
    }

    /// A curve, and whether it goes backwards.
    pub fn curve(&self, record: &Record<'a>) -> Result<(Curve, bool), Diagnostic> {
        let mut record = *record;
        let mut back = false;
        for _ in 0..DEPTH {
            let values = record.only();
            let curve = match record.name() {
                "SURFACE_CURVE" | "SEAM_CURVE" | "INTERSECTION_CURVE" => {
                    record = values.record(1)?;
                    continue;
                }
                "TRIMMED_CURVE" => {
                    back ^= !values.flag(4)?;
                    record = values.record(1)?;
                    continue;
                }
                "LINE" => {
                    let origin = self.point(&values.record(1)?)?;
                    let vector = values.record(2)?;
                    let along = direction(&part(&vector, "VECTOR")?.record(1)?)?;
                    Curve::Line { origin, along }
                }
                "CIRCLE" => {
                    let radius = self.size(&record, 2)?;
                    Curve::Ellipse { axes: self.axes(&values.record(1)?)?, radii: [radius; 2] }
                }
                "ELLIPSE" | "HYPERBOLA" => {
                    let axes = self.axes(&values.record(1)?)?;
                    let radii = [self.size(&record, 2)?, self.size(&record, 3)?];
                    if record.is("ELLIPSE") {
                        Curve::Ellipse { axes, radii }
                    } else {
                        Curve::Hyperbola { axes, radii }
                    }
                }
                "PARABOLA" => {
                    let focus = self.size(&record, 2)?;
                    Curve::Parabola { axes: self.axes(&values.record(1)?)?, focus }
                }
                "POLYLINE" => {
                    let points = self.points(&values, 1)?;
                    let knots = Knots::even(1, points.len(), true)?;
                    let points = points.into_iter().map(|own| weighted(own, 1.0)).collect();
                    Curve::Spline(Box::new(Spline::new(knots, points, self.units.near)?))
                }
                _ => Curve::Spline(Box::new(self.spline(&record)?)),
            };
            return Ok((curve, back));
        }
        Err(invalid(format!("the curve #{} refers to too many others", record.number())))
    }

    fn spline(&self, record: &Record<'a>) -> Result<Spline, Diagnostic> {
        // Alone, the record begins with its name and has all values.
        let own = record.part("B_SPLINE_CURVE");
        let kinds =
            ["B_SPLINE_CURVE_WITH_KNOTS", "BEZIER_CURVE", "QUASI_UNIFORM_CURVE", "UNIFORM_CURVE"];
        let (values, first) = match own {
            Some(values) => (values, 0),
            None if kinds.contains(&record.name()) => (record.only(), 1),
            None => return Err(unsupported(record, "the curve")),
        };
        let degree = values.whole(first)?;
        let points = self.points(&values, first + 1)?;
        let knots = Self::knots(
            record,
            0,
            degree,
            points.len(),
            if own.is_some() { 0 } else { 6 },
            "CURVE",
        )?;
        let weights = match record.part("RATIONAL_B_SPLINE_CURVE") {
            Some(values) => values.reals(0)?,
            None => vec![1.0; points.len()],
        };
        if weights.len() != points.len() {
            return Err(invalid(format!("#{} has a wrong number of weights", record.number())));
        }
        let points = points.into_iter().zip(weights).map(|(p, w)| weighted(p, w)).collect();
        Spline::new(knots, points, self.units.near)
            .map_err(|own| invalid(format!("#{}: {}", record.number(), own.message)))
    }

    /// A surface, and whether it is seen from the other side.
    fn surface(&self, record: &Record<'a>) -> Result<(Kind, bool), Diagnostic> {
        let mut record = *record;
        let mut back = false;
        for _ in 0..DEPTH {
            let values = record.only();
            let axes = || self.axes(&values.record(1)?);
            let kind = match record.name() {
                "RECTANGULAR_TRIMMED_SURFACE" => {
                    back ^= !values.flag(6)?;
                    back ^= !values.flag(7)?;
                    record = values.record(1)?;
                    continue;
                }
                "PLANE" => Kind::Plane(axes()?),
                "CYLINDRICAL_SURFACE" => {
                    Kind::Cylinder { axes: axes()?, radius: self.size(&record, 2)? }
                }
                "CONICAL_SURFACE" => {
                    let (axes, radius) = (axes()?, self.length(&values, 2)?);
                    let angle = values.real(3)? * self.units.angle;
                    if angle.is_nan() || angle.abs() > 0.99999 * FRAC_PI_2 || radius < 0.0 {
                        let text =
                            format!("the cone #{} has the angle {angle} rad", record.number());
                        return Err(invalid(text));
                    }
                    if angle.abs() < 1e-9 && radius > 0.0 {
                        Kind::Cylinder { axes, radius }
                    } else {
                        Kind::Cone { axes, radius, growth: libm::tan(angle) }
                    }
                }
                "SPHERICAL_SURFACE" => {
                    Kind::Sphere { axes: axes()?, radius: self.size(&record, 2)? }
                }
                "TOROIDAL_SURFACE" => {
                    let (major, minor) = (self.size(&record, 2)?, self.size(&record, 3)?);
                    Kind::Torus { axes: axes()?, major, minor }
                }
                "DEGENERATE_TOROIDAL_SURFACE" => {
                    let (major, minor) = (self.size(&record, 2)?, self.size(&record, 3)?);
                    if major >= minor {
                        return Err(invalid(format!(
                            "the torus #{} is an ordinary one",
                            record.number()
                        )));
                    }
                    // The inner part turns its other side outwards.
                    let outer = values.flag(4)?;
                    back ^= !outer;
                    Kind::Torus { axes: axes()?, major: if outer { major } else { -major }, minor }
                }
                "SURFACE_OF_LINEAR_EXTRUSION" => {
                    let (curve, other) = self.curve(&values.record(1)?)?;
                    back ^= other;
                    let vector = values.record(2)?;
                    let along = direction(&part(&vector, "VECTOR")?.record(1)?)?;
                    Kind::Extrusion { curve, along }
                }
                "SURFACE_OF_REVOLUTION" => {
                    let (curve, other) = self.curve(&values.record(1)?)?;
                    back ^= other;
                    Kind::Revolution { axes: self.axes(&values.record(2)?)?, curve }
                }
                _ => Kind::Net(Box::new(self.net(&record)?)),
            };
            return Ok((kind, back));
        }
        Err(invalid(format!("the surface #{} refers to too many others", record.number())))
    }

    fn net(&self, record: &Record<'a>) -> Result<Net, Diagnostic> {
        let own = record.part("B_SPLINE_SURFACE");
        let kinds = [
            "B_SPLINE_SURFACE_WITH_KNOTS",
            "BEZIER_SURFACE",
            "QUASI_UNIFORM_SURFACE",
            "UNIFORM_SURFACE",
        ];
        let (values, first) = match own {
            Some(values) => (values, 0),
            None if kinds.contains(&record.name()) => (record.only(), 1),
            None => return Err(unsupported(record, "the surface")),
        };
        let degrees = [values.whole(first)?, values.whole(first + 1)?];
        let rows = values.list(first + 2)?;
        let weights =
            record.part("RATIONAL_B_SPLINE_SURFACE").map(|own| own.list(0)).transpose()?;
        let mut points: Vec<Weighted> = Vec::new();
        let mut width = None;
        let uneven = || invalid(format!("#{} has rows of different lengths", record.number()));
        for k in 0..rows.len() {
            let row = self.points(&rows, k)?;
            if *width.get_or_insert(row.len()) != row.len() {
                return Err(uneven());
            }
            let weights = match &weights {
                Some(own) => own.reals(k)?,
                None => vec![1.0; row.len()],
            };
            if weights.len() != row.len() {
                return Err(uneven());
            }
            points.extend(row.into_iter().zip(weights).map(|(p, w)| weighted(p, w)));
        }
        let at = if own.is_some() { 0 } else { 8 };
        let knots = [
            Self::knots(record, 0, degrees[0], rows.len(), at, "SURFACE")?,
            Self::knots(record, 1, degrees[1], width.unwrap_or(0), at, "SURFACE")?,
        ];
        Net::new(knots, points, self.units.near)
            .map_err(|own| invalid(format!("#{}: {}", record.number(), own.message)))
    }

    /// Reads a solid and the numbers of its shells.
    pub fn solid(&self, record: &Record<'a>) -> Result<Body, Diagnostic> {
        let values = record.only();
        let mut parts = Parts::default();
        let mut faces = Vec::new();
        self.shell(&values.record(1)?, 0, &mut parts, &mut faces)?;
        if record.is("BREP_WITH_VOIDS") {
            for (k, own) in values.records(2)?.iter().enumerate() {
                self.shell(own, k + 1, &mut parts, &mut faces)?;
            }
        }
        if faces.is_empty() {
            return Err(invalid(format!("the solid #{} has no faces", record.number())));
        }
        Body::new(parts.corners, parts.edges, faces, self.units.near)
    }

    fn shell(
        &self,
        record: &Record<'a>,
        shell: usize,
        parts: &mut Parts,
        faces: &mut Vec<Plain>,
    ) -> Result<(), Diagnostic> {
        let mut record = *record;
        let mut outward = true;
        if record.is("ORIENTED_CLOSED_SHELL") {
            outward = record.only().flag(3)?;
            record = record.only().record(2)?;
        }
        if !record.is("CLOSED_SHELL") {
            return Err(unsupported(&record, "the shell"));
        }
        for own in record.only().records(1)? {
            faces.push(self.face(&own, shell, outward, parts)?);
        }
        Ok(())
    }

    fn face(
        &self,
        record: &Record<'a>,
        shell: usize,
        mut outward: bool,
        parts: &mut Parts,
    ) -> Result<Plain, Diagnostic> {
        let mut record = *record;
        if record.is("ORIENTED_FACE") {
            outward ^= !record.only().flag(3)?;
            record = record.only().record(2)?;
        }
        if !record.is("ADVANCED_FACE") && !record.is("FACE_SURFACE") {
            return Err(unsupported(&record, "the face"));
        }
        let values = record.only();
        let (kind, back) = self.surface(&values.record(2)?)?;
        let same = values.flag(3)? != back;
        let mut loops = Vec::new();
        for bound in values.records(1)? {
            if !bound.is("FACE_OUTER_BOUND") && !bound.is("FACE_BOUND") {
                return Err(unsupported(&bound, "the edge of a face"));
            }
            let own = bound.only();
            let mut found = self.edges(&own.record(1)?, parts)?;
            // Seen from the other side, a loop goes the other way.
            if own.flag(2)? != outward {
                found.reverse();
                for (_, along) in &mut found {
                    *along = !*along;
                }
            }
            loops.push(found);
        }
        Ok(Plain {
            number: record.number(),
            name: values.text(0),
            shell,
            kind,
            outward: same == outward,
            loops,
        })
    }

    fn corner(&self, record: &Record<'a>, parts: &mut Parts) -> Result<usize, Diagnostic> {
        if let Some(known) = parts.places.get(&record.number()) {
            return Ok(*known);
        }
        let point = if record.is("CARTESIAN_POINT") {
            self.point(record)?
        } else {
            self.point(&part(record, "VERTEX_POINT")?.record(1)?)?
        };
        parts.corners.push(point);
        parts.places.insert(record.number(), parts.corners.len() - 1);
        Ok(parts.corners.len() - 1)
    }

    fn edges(&self, record: &Record<'a>, parts: &mut Parts) -> Result<Vec<Use>, Diagnostic> {
        let values = record.only();
        match record.name() {
            // A point on the surface, which bounds nothing.
            "VERTEX_LOOP" => Ok(Vec::new()),
            "POLY_LOOP" => {
                let points = values.records(1)?;
                let corners: Result<Vec<usize>, _> =
                    points.iter().map(|own| self.corner(own, parts)).collect();
                let corners = corners?;
                let mut found = Vec::new();
                for (k, from) in corners.iter().enumerate() {
                    let to = corners[(k + 1) % corners.len()];
                    let ends = [*from.min(&to), *from.max(&to)];
                    let [a, b] = ends.map(|own| parts.corners[own]);
                    let Some(along) = unit(sub(b, a)) else { continue };
                    let next = parts.edges.len();
                    let edge = *parts.straight.entry(ends).or_insert(next);
                    if edge == next {
                        let curve = Curve::Line { origin: a, along };
                        let number = record.number();
                        parts.edges.push(Edge::new(number, curve, ends, &parts.corners, true));
                    }
                    found.push((edge, *from == ends[0]));
                }
                Ok(found)
            }
            "EDGE_LOOP" => {
                let mut found = Vec::new();
                for own in values.records(1)? {
                    let values = part(&own, "ORIENTED_EDGE")?;
                    let edge = values.record(3)?;
                    found.push((self.edge(&edge, parts)?, values.flag(4)?));
                }
                let ends = |(edge, along): Use| {
                    let [a, b] = parts.edges[edge].ends;
                    if along { [a, b] } else { [b, a] }
                };
                for (k, own) in found.iter().enumerate() {
                    let next = found[(k + 1) % found.len()];
                    let (a, b) = (parts.corners[ends(*own)[1]], parts.corners[ends(next)[0]]);
                    if crate::vector::distance(a, b) > 100.0 * self.units.near {
                        let text = format!(
                            "the edges of the loop #{} do not follow each other at {}",
                            record.number(),
                            crate::place(a)
                        );
                        return Err(Diagnostic::error("open-solid", text));
                    }
                }
                Ok(found)
            }
            _ => Err(unsupported(record, "the edge of a face")),
        }
    }

    fn edge(&self, record: &Record<'a>, parts: &mut Parts) -> Result<usize, Diagnostic> {
        if let Some(known) = parts.known.get(&record.number()) {
            return Ok(*known);
        }
        if !record.is("EDGE_CURVE") {
            return Err(unsupported(record, "the edge"));
        }
        let values = record.only();
        let ends =
            [self.corner(&values.record(1)?, parts)?, self.corner(&values.record(2)?, parts)?];
        let (curve, back) = self.curve(&values.record(3)?)?;
        let along = values.flag(4)? != back;
        parts.edges.push(Edge::new(record.number(), curve, ends, &parts.corners, along));
        parts.known.insert(record.number(), parts.edges.len() - 1);
        Ok(parts.edges.len() - 1)
    }

    /// The three axes and the place of a transformation without a change of
    /// size.
    pub fn operator(&self, record: &Record<'a>) -> Result<Axes, Diagnostic> {
        if !record.is("CARTESIAN_TRANSFORMATION_OPERATOR_3D") {
            return self.axes(record);
        }
        // One record with all values, of which the last five count, or one
        // with those of each of its kinds.
        let whole = record.only();
        let own = record.part("CARTESIAN_TRANSFORMATION_OPERATOR");
        let (values, first) = own.map_or((whole, whole.len().saturating_sub(5)), |own| (own, 0));
        let way = |values: &Values<'a>, place: usize| -> Result<Option<Vector>, Diagnostic> {
            values.maybe(place)?.map(|own| direction(&own)).transpose()
        };
        let (x, y) = (way(&values, first)?, way(&values, first + 1)?);
        let origin = self.point(&values.record(first + 2)?)?;
        if values.real(first + 3).is_ok_and(|size| (size - 1.0).abs() > 1e-9) {
            return Err(unsupported(record, "a change of size in"));
        }
        let last = part(record, "CARTESIAN_TRANSFORMATION_OPERATOR_3D")?;
        let z = way(&last, last.len().saturating_sub(1))?;
        let z = z.or_else(|| Some(crate::vector::cross(x?, y?)));
        let axes = Axes::new(origin, z, x);
        if let Some(y) = y
            && crate::vector::dot(axes.y, y) < 0.0
        {
            return Err(unsupported(record, "the mirrored copy"));
        }
        Ok(axes)
    }
}

impl Kind {
    /// What messages call it.
    pub fn word(&self) -> &'static str {
        match self {
            Self::Plane(_) => "a plane",
            Self::Cylinder { .. } => "a cylinder",
            Self::Cone { .. } => "a cone",
            Self::Sphere { .. } => "a ball",
            Self::Torus { .. } => "a torus",
            Self::Extrusion { .. } => "an extruded curve",
            Self::Revolution { .. } => "a revolved curve",
            Self::Net(_) => "a spline surface",
        }
    }
}

/// The frame of axes.
pub(crate) fn frame(axes: &Axes) -> rustscape_multibody::Frame {
    rustscape_multibody::Frame {
        position: axes.origin,
        rotation: std::array::from_fn(|k| [axes.x[k], axes.y[k], axes.z[k]]),
    }
}

/// Where a place that `from` describes goes if `from` moves to `to`.
pub(crate) fn moved(from: &Axes, to: &Axes) -> rustscape_multibody::Frame {
    frame(to).then(&frame(from).inverse())
}
