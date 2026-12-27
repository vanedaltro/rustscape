//! Where two parts of an assembly hold each other: pins in holes, and flat
//! faces that lie on each other.

use std::cmp::Ordering;

use rustscape_ir::Diagnostic;
use rustscape_multibody::Frame;

use crate::features::{Flat, Rod, pieces};
use crate::shapes;
use crate::vector::across as beside;
use crate::vector::{Axes, Vector, Work, add, distance, dot, scale, sub};
use crate::{Assembly, Feature, Part, Site, SiteKind};

/// The cosine up to which two directions are the same, one thousandth of a rad.
const SAME: f64 = 1.0 - 5e-7;

/// The sine up to which two directions are at right angles.
const ACROSS: f64 = 1e-3;

/// How far flat faces may be apart, relative to the size of the smaller part.
/// Parts that move need some room.
const APART: f64 = 0.01;

/// How much larger a hole may be than its pin, relative to its radius.
const LOOSE: f64 = 0.12;

/// How much larger a pin may be than its hole. It is then pressed in.
const PRESSED: f64 = 0.01;

/// How much of a cylinder must be there for a pin or a hole. Fillets are less.
const SHARE: f64 = 0.55;

/// How much of the smaller of two flat faces must lie on the other one.
const COVERED: f64 = 0.02;

/// Computing steps for all pairs together.
const WORK: u64 = 100_000_000;

/// The pins, holes and flat faces of a part, as it sees them.
pub(crate) struct Pieces {
    pub rods: Vec<Rod>,
    pub flats: Vec<Flat>,
    low: Vector,
    high: Vector,
}

impl Pieces {
    pub fn new(part: &Part) -> Result<Self, Diagnostic> {
        let (mut rods, mut flats) = (Vec::new(), Vec::new());
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for solid in part.solids() {
            let (own, sides) = pieces(solid)?;
            rods.extend(own.into_iter().filter(|own| own.share > SHARE));
            flats.extend(sides);
            for point in &solid.triangles()?.points {
                for k in 0..3 {
                    low[k] = low[k].min(point[k]);
                    high[k] = high[k].max(point[k]);
                }
            }
        }
        Ok(Self { rods, flats, low, high })
    }

    fn size(&self) -> f64 {
        distance(self.low, self.high)
    }
}

impl Part {
    /// Its holes, pins and flat faces, in an order that does not depend on the
    /// file: holes, then pins, then flat faces, the largest first. Round faces
    /// that go less than about half way round, such as fillets, are left out.
    ///
    /// # Errors
    ///
    /// Fails as [`Solid::mesh`](crate::Solid::mesh) does.
    pub fn sites(&self) -> Result<Vec<Site>, Diagnostic> {
        let pieces = Pieces::new(self)?;
        let frame = |origin, z| shapes::frame(&Axes::new(origin, Some(z), Some(beside(z))));
        let round = pieces.rods.iter().map(|own| Site {
            kind: if own.hole { SiteKind::Hole } else { SiteKind::Pin },
            frame: frame(own.middle, own.along),
            radius: Some(own.radius),
            length: Some(2.0 * own.half),
            area: None,
            feature: Feature::axis(own.middle).radius(own.radius),
        });
        let flat = pieces.flats.iter().map(|own| Site {
            kind: SiteKind::Flat,
            frame: frame(own.centre, own.normal),
            radius: None,
            length: None,
            area: Some(own.area),
            // The centre can be in a hole of the face.
            feature: Feature::face(own.point),
        });
        let mut found: Vec<Site> = round.chain(flat).collect();
        // Rounded, so that another export with other last digits has the same
        // order.
        let small = 1e-6 * pieces.size().max(f64::MIN_POSITIVE);
        let steps = |x: f64, size: f64| (x / size).round() + 0.0;
        let key = |own: &Site| {
            let radius = own.radius.map_or(0.0, |x| steps(x, small));
            let area = own.area.map_or(0.0, |x| steps(x, small * pieces.size()));
            let [x, y, z] = own.frame.position.map(|x| steps(x, small));
            let along = own.frame.rotation.map(|row| steps(row[2], 1e-6));
            [-radius, -area, x, y, z, along[0], along[1], along[2]]
        };
        found.sort_by(|a, b| {
            let numbers = key(a).into_iter().zip(key(b)).map(|(a, b)| a.total_cmp(&b));
            a.kind.cmp(&b.kind).then(numbers.fold(Ordering::Equal, Ordering::then))
        });
        Ok(found)
    }
}

/// A pin of one body in a hole of another.
#[derive(Debug, Clone)]
pub(crate) struct Shaft {
    /// Which of the two bodies has the pin.
    pub pin: usize,
    /// The places of both in the lists of their parts.
    pub rods: [usize; 2],
    /// A point of the axis, and its direction.
    pub middle: Vector,
    pub along: Vector,
    /// The radii of the pin and of the hole.
    pub radii: [f64; 2],
    /// The length along which one is in the other.
    pub depth: f64,
}

/// Two flat faces that lie on each other.
#[derive(Debug, Clone)]
pub(crate) struct Touch {
    /// Out of the first body.
    pub normal: Vector,
    pub gap: f64,
    pub area: f64,
    /// The corners of the pieces of the common area.
    pub corners: Vec<Vector>,
    pub flats: [usize; 2],
}

/// What holds two bodies.
#[derive(Debug)]
pub(crate) struct Pair {
    pub bodies: [usize; 2],
    pub shafts: Vec<Shaft>,
    pub touches: Vec<Touch>,
}

/// A body with its pieces as the assembly sees them.
struct Body<'a> {
    pieces: &'a Pieces,
    frame: Frame,
    rods: Vec<Rod>,
    /// Normals and places of the flat faces.
    flats: Vec<[Vector; 2]>,
    low: Vector,
    high: Vector,
}

impl<'a> Body<'a> {
    fn new(pieces: &'a Pieces, frame: Frame) -> Self {
        let rod = |own: &Rod| Rod {
            middle: frame.point(&own.middle),
            along: frame.direction(&own.along),
            ..own.clone()
        };
        let flat = |own: &Flat| [frame.direction(&own.normal), frame.point(&own.point)];
        // The box around the turned box, with room for a gap.
        let middle = scale(add(pieces.low, pieces.high), 0.5);
        let half = scale(sub(pieces.high, pieces.low), 0.5);
        let reach = frame.rotation.map(|row| dot(row.map(f64::abs), half) + APART * pieces.size());
        let middle = frame.point(&middle);
        Self {
            pieces,
            frame,
            rods: pieces.rods.iter().map(rod).collect(),
            flats: pieces.flats.iter().map(flat).collect(),
            low: sub(middle, reach),
            high: add(middle, reach),
        }
    }

    fn meets(&self, other: &Self) -> bool {
        (0..3).all(|k| self.low[k] <= other.high[k] && other.low[k] <= self.high[k])
    }
}

/// All pairs of bodies that hold each other somehow. Parts without pieces are
/// left out.
pub(crate) fn pairs(
    assembly: &Assembly,
    pieces: &[Option<Pieces>],
) -> Result<Vec<Pair>, Diagnostic> {
    let work = Work::new(WORK);
    let own = assembly.bodies().iter().enumerate();
    let mut bodies: Vec<(usize, Body)> = own
        .filter_map(|(k, body)| Some((k, Body::new(pieces[body.part].as_ref()?, body.frame))))
        .collect();
    bodies.sort_by(|a, b| a.1.low[0].total_cmp(&b.1.low[0]).then(a.0.cmp(&b.0)));
    let mut found = Vec::new();
    for (at, (k, a)) in bodies.iter().enumerate() {
        for (other, b) in bodies[at + 1..].iter().take_while(|own| own.1.low[0] <= a.high[0]) {
            if !a.meets(b) {
                continue;
            }
            // The first body is the one that is first in the file.
            let (ids, two) =
                if k < other { ([*k, *other], [a, b]) } else { ([*other, *k], [b, a]) };
            work.spend(a.rods.len() * b.rods.len() + a.flats.len() * b.flats.len())?;
            let (shafts, touches) = (shafts(two), touches(two, &work)?);
            if !shafts.is_empty() || !touches.is_empty() {
                found.push(Pair { bodies: ids, shafts, touches });
            }
        }
    }
    found.sort_by_key(|own| own.bodies);
    Ok(found)
}

fn shafts([a, b]: [&Body; 2]) -> Vec<Shaft> {
    let mut found = Vec::new();
    let size = a.pieces.size().min(b.pieces.size());
    let small = 1e-6 * size;
    for (i, first) in a.rods.iter().enumerate() {
        for (k, second) in b.rods.iter().enumerate() {
            if first.hole == second.hole || dot(first.along, second.along).abs() < SAME {
                continue;
            }
            let (pin, hole) = if first.hole { (second, first) } else { (first, second) };
            let room = hole.radius - pin.radius;
            if room > LOOSE * hole.radius || room < -PRESSED * hole.radius - small {
                continue;
            }
            // How the pin lies along the axis of the hole.
            let way = sub(pin.middle, hole.middle);
            let shift = dot(way, hole.along);
            let (from, to) =
                ((shift - pin.half).max(-hole.half), (shift + pin.half).min(hole.half));
            let depth = to - from;
            if depth < 0.25 * pin.radius {
                continue;
            }
            // The distance of the axes there, not where the pin has its middle.
            let at = add(hole.middle, scale(hole.along, f64::midpoint(from, to)));
            let off = sub(at, pin.middle);
            let off = sub(off, scale(pin.along, dot(off, pin.along)));
            if dot(off, off).sqrt() > room.max(0.0) + 1e-4 * hole.radius + small {
                continue;
            }
            found.push(Shaft {
                pin: usize::from(first.hole),
                rods: [i, k],
                middle: at,
                along: pin.along,
                radii: [pin.radius, hole.radius],
                depth,
            });
        }
    }
    found
}

fn touches([a, b]: [&Body; 2], work: &Work) -> Result<Vec<Touch>, Diagnostic> {
    let mut found = Vec::new();
    let size = a.pieces.size().min(b.pieces.size());
    for (i, [normal, point]) in a.flats.iter().enumerate() {
        for (k, [other, place]) in b.flats.iter().enumerate() {
            if dot(*normal, *other) > -SAME {
                continue;
            }
            let gap = dot(sub(*place, *point), *normal);
            if !(-1e-4 * size..=APART * size).contains(&gap) {
                continue;
            }
            let flats = [&a.pieces.flats[i], &b.pieces.flats[k]];
            let axes = Axes::new(*point, Some(*normal), None);
            let own = |frame: &Frame, flat: &Flat| -> Vec<[[f64; 2]; 3]> {
                let flatten = |p: &Vector| {
                    let [x, y, _] = axes.local(frame.point(p));
                    [x, y]
                };
                flat.triangles.iter().map(|own| own.each_ref().map(flatten)).collect()
            };
            work.spend(4 * (flats[0].triangles.len() + 1) * (flats[1].triangles.len() + 1))?;
            let (area, corners) = common(&own(&a.frame, flats[0]), &own(&b.frame, flats[1]));
            if area < COVERED * flats[0].area.min(flats[1].area) {
                continue;
            }
            let corners = corners.into_iter().map(|[x, y]| axes.point([x, y, 0.0])).collect();
            found.push(Touch { normal: *normal, gap, area, corners, flats: [i, k] });
        }
    }
    Ok(found)
}

/// The area that two sets of triangles in a plane have in common, and the
/// corners of its pieces.
fn common(a: &[[[f64; 2]; 3]], b: &[[[f64; 2]; 3]]) -> (f64, Vec<[f64; 2]>) {
    let bounds = |own: &[[f64; 2]; 3]| {
        let end = |k: usize, sign: f64| own.iter().map(|p| sign * p[k]).fold(f64::MIN, f64::max);
        [-end(0, -1.0), end(0, 1.0), -end(1, -1.0), end(1, 1.0)]
    };
    let boxes: Vec<[f64; 4]> = b.iter().map(bounds).collect();
    let (mut sum, mut corners) = (0.0, Vec::new());
    for first in a {
        let own = bounds(first);
        for (second, other) in b.iter().zip(&boxes) {
            if own[0] >= other[1] || other[0] >= own[1] || own[2] >= other[3] || other[2] >= own[3]
            {
                continue;
            }
            let piece = clipped(first, second);
            let area = area(&piece).abs();
            if area > 0.0 {
                sum += area;
                corners.extend(piece);
            }
        }
    }
    (sum, corners)
}

fn area(own: &[[f64; 2]]) -> f64 {
    let Some(first) = own.first() else { return 0.0 };
    let pairs = own.iter().zip(own.iter().skip(1));
    let side = |(a, b): (&[f64; 2], &[f64; 2])| {
        (a[0] - first[0]) * (b[1] - first[1]) - (a[1] - first[1]) * (b[0] - first[0])
    };
    pairs.map(side).sum::<f64>() / 2.0
}

/// What of a triangle lies in another one.
fn clipped(own: &[[f64; 2]; 3], other: &[[f64; 2]; 3]) -> Vec<[f64; 2]> {
    let sense = match area(other).total_cmp(&0.0) {
        Ordering::Less => -1.0,
        _ => 1.0,
    };
    let mut rest = own.to_vec();
    for k in 0..3 {
        let (p, q) = (other[k], other[(k + 1) % 3]);
        let side =
            |r: &[f64; 2]| sense * ((q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]));
        let mut next = Vec::with_capacity(rest.len() + 1);
        for (at, from) in rest.iter().enumerate() {
            let to = &rest[(at + 1) % rest.len()];
            let (a, b) = (side(from), side(to));
            if a >= 0.0 {
                next.push(*from);
            }
            if (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0) {
                let part = a / (a - b);
                next.push([0, 1].map(|i| from[i] + (to[i] - from[i]) * part));
            }
        }
        rest = next;
    }
    rest
}

/// Whether two directions are the same or opposite.
pub(crate) fn parallel(a: Vector, b: Vector) -> bool {
    dot(a, b).abs() > SAME
}

/// Whether two directions are at right angles.
pub(crate) fn across(a: Vector, b: Vector) -> bool {
    dot(a, b).abs() < ACROSS
}
