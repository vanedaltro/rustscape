//! Closed surfaces with few flat triangles, over which the pressure of water is
//! summed.
//!
//! The number of triangles decides how long a run takes, so surfaces with more
//! are made simpler, and those with large triangles are divided where waves need
//! that. The volume always stays that of the shape.

use std::array::from_fn;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use rustscape_ir::Diagnostic;

use crate::contact::Shape;
use crate::float;
use crate::math::{Vector, add, cross, dot, length, scale, sub};
use crate::mechanism::Solid;
use crate::surface::hull;

/// A simpler surface may have lost this part of the volume before it is stretched
/// to have it again. Flat triangles cut off a part of every round shape.
const LOST: f64 = 0.15;

/// The integrals of the squares of the places may differ by this part of their sum
/// then. More means that a part of the shape is gone.
const MOVED: f64 = 0.03;

/// How much a corner is held at the middle of the corners that it stands for,
/// against the planes of their triangles.
const HELD: f64 = 1e-3;

/// The thickness of a cell, as the largest part of that of the shape.
const THIN: f64 = 0.9;

/// A closed surface. Its triangles are anticlockwise as seen from outside.
#[derive(Debug, Clone, Default)]
pub(crate) struct Panels {
    pub corners: Vec<Vector>,
    pub triangles: Vec<[usize; 3]>,
}

fn wrong(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-shape", text)
}

impl Panels {
    /// The surface of a solid with at most about this many triangles. None of its
    /// edges is longer than `longest`, if the number allows that.
    pub fn of(solid: &Solid, most: usize, longest: f64) -> Result<Self, Diagnostic> {
        let mut own = Self::whole(&solid.shape, most)?;
        if own.triangles.len() > most {
            own = own.simpler(most)?;
        }
        for corner in &mut own.corners {
            *corner = solid.frame.point(corner);
        }
        own.divide(most, longest);
        Ok(own)
    }

    fn whole(shape: &Shape, most: usize) -> Result<Self, Diagnostic> {
        // As many sides as steps from pole to pole make triangles of even sizes.
        let ball = |radius: f64, height: f64| {
            let half = (float(most) / 8.0).sqrt().floor().max(4.0);
            // From the equator to a pole. Each slice has the volume of that of the
            // ball, so the rings lie a little outside or on it by turns.
            let below = |z: f64| PI * z * (radius * radius - z * z / 3.0);
            let mut side = vec![[radius, 0.0]];
            for k in (1..=most).map(float).take_while(|k| *k < half) {
                let z = radius * libm::sin(PI / 2.0 * k / half);
                let [wide, from] = side[side.len() - 1];
                // The volume of a slice of a cone, solved for its other radius.
                let square = 3.0 * (below(z) - below(from)) / (PI * (z - from));
                let next = (square - 0.75 * wide * wide).sqrt() - 0.5 * wide;
                side.push([next, z]);
            }
            let [wide, from] = side[side.len() - 1];
            let left = below(radius) - below(from);
            side.push([0.0, from + 3.0 * left / (PI * wide * wide)]);
            let up = |sign: f64| side.iter().map(move |[r, z]| [*r, sign * (z + height / 2.0)]);
            let mut line: Vec<[f64; 2]> = up(-1.0).rev().collect();
            // The equator of a sphere belongs to both halves.
            line.extend(up(1.0).skip(usize::from(height == 0.0)));
            Self::turned(&line, (2.0 * half, most))
        };
        match shape {
            Shape::Plane => Err(wrong("a plane has no volume")),
            Shape::Sphere { radius } => Ok(ball(*radius, 0.0)),
            Shape::Capsule { radius, height } => Ok(ball(*radius, *height)),
            Shape::Cylinder { radius, height } => {
                let (r, h) = (*radius, height / 2.0);
                let sides = (float(most) / 4.0).floor().clamp(8.0, 32.0);
                Ok(Self::turned(&[[0.0, -h], [r, -h], [r, h], [0.0, h]], (sides, most)))
            }
            Shape::Block { size } => {
                let corner = |k: usize| {
                    from_fn(|axis| size[axis] * if k >> axis & 1 == 0 { -0.5 } else { 0.5 })
                };
                let sides = [
                    [0, 2, 3, 1],
                    [4, 5, 7, 6],
                    [0, 1, 5, 4],
                    [2, 6, 7, 3],
                    [0, 4, 6, 2],
                    [1, 3, 7, 5],
                ];
                let halves = sides.iter().flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]);
                Ok(Self { corners: (0..8).map(corner).collect(), triangles: halves.collect() })
            }
            Shape::Hull { corners } => {
                let triangles = hull(corners);
                if triangles.is_empty() {
                    return Err(wrong("the points of the hull lie in one plane"));
                }
                Ok(Self { corners: corners.clone(), triangles }.compact())
            }
            Shape::Mesh(mesh) => {
                // It finds holes in the surface and parts that are inside out.
                mesh.mass_properties(1.0)?;
                let own =
                    Self { corners: mesh.corners().to_vec(), triangles: mesh.triangles().to_vec() };
                Ok(if own.volume() < 0.0 { own.inside_out() } else { own }.compact())
            }
        }
    }

    /// Turns a line of points `[radius, z]` about the axis z. It begins and ends
    /// on the axis. The polygons have the areas of the circles.
    fn turned(line: &[[f64; 2]], (sides, most): (f64, usize)) -> Self {
        let mut own = Self::default();
        let wide = (TAU / sides / libm::sin(TAU / sides)).sqrt();
        let around: Vec<[f64; 2]> = (0..most)
            .map(float)
            .take_while(|k| *k < sides)
            .map(|k| {
                let (sine, cosine) = libm::sincos(TAU * k / sides);
                [wide * cosine, wide * sine]
            })
            .collect();
        let mut rows: Vec<Vec<usize>> = Vec::new();
        for [r, z] in line {
            let first = own.corners.len();
            if *r == 0.0 {
                own.corners.push([0.0, 0.0, *z]);
                rows.push(vec![first; around.len()]);
            } else {
                own.corners.extend(around.iter().map(|[x, y]| [r * x, r * y, *z]));
                rows.push((first..own.corners.len()).collect());
            }
        }
        for pair in rows.windows(2) {
            for side in 0..around.len() {
                let next = (side + 1) % around.len();
                let [a, b, c, d] = [pair[0][side], pair[0][next], pair[1][side], pair[1][next]];
                // Every other one is divided the other way, which is more even.
                let halves =
                    if side % 2 == 0 { [[a, b, d], [a, d, c]] } else { [[a, b, c], [b, d, c]] };
                let flat =
                    |own: &[usize; 3]| own[0] == own[1] || own[1] == own[2] || own[2] == own[0];
                own.triangles.extend(halves.into_iter().filter(|own| !flat(own)));
            }
        }
        own
    }

    fn inside_out(mut self) -> Self {
        self.triangles.iter_mut().for_each(|own| own.swap(1, 2));
        self
    }

    /// Without corners that no triangle has.
    fn compact(self) -> Self {
        let used: BTreeSet<usize> = self.triangles.iter().flatten().copied().collect();
        let places: BTreeMap<usize, usize> =
            used.iter().enumerate().map(|(k, own)| (*own, k)).collect();
        Self {
            corners: used.iter().map(|own| self.corners[*own]).collect(),
            triangles: self.triangles.iter().map(|own| own.map(|k| places[&k])).collect(),
        }
    }

    /// The volume inside.
    pub fn volume(&self) -> f64 {
        let origin = self.corners.first().copied().unwrap_or_default();
        let part = |own: &[usize; 3]| {
            let [a, b, c] = own.map(|k| sub(&self.corners[k], &origin));
            dot(&a, &cross(&b, &c)) / 6.0
        };
        self.triangles.iter().map(part).sum()
    }

    /// The middle of the box around it, and the largest distance from there.
    pub fn extent(&self) -> (Vector, f64) {
        let side = |axis: usize, pick: fn(f64, f64) -> f64, start: f64| {
            self.corners.iter().map(|own| own[axis]).fold(start, pick)
        };
        let middle = from_fn(|axis| {
            let [low, high] =
                [side(axis, f64::min, f64::INFINITY), side(axis, f64::max, f64::NEG_INFINITY)];
            f64::midpoint(low, high)
        });
        let far = self.corners.iter().map(|own| length(&sub(own, &middle)));
        (middle, far.fold(0.0, f64::max))
    }

    /// The centre of the volume.
    fn centre(&self) -> Vector {
        let (from, _) = self.extent();
        let mut sum = [0.0; 3];
        for own in &self.triangles {
            let [a, b, c] = own.map(|k| sub(&self.corners[k], &from));
            let part = dot(&a, &cross(&b, &c)) / 24.0;
            sum = add(&sum, &scale(&add(&a, &add(&b, &c)), &part));
        }
        add(&from, &scale(&sum, &self.volume().recip()))
    }

    /// Stretched evenly and moved, so that it has this volume and its centre.
    fn with_volume(mut self, volume: f64, centre: &Vector) -> Self {
        let factor = libm::cbrt(volume / self.volume());
        let own = self.centre();
        for corner in &mut self.corners {
            *corner = add(centre, &scale(&sub(corner, &own), &factor));
        }
        self
    }

    /// A surface with fewer triangles, the same volume and the same centre: the finest
    /// one that has all parts of the shape.
    fn simpler(self, most: usize) -> Result<Self, Diagnostic> {
        let volume = self.volume();
        let (middle, radius) = self.extent();
        let centre = self.centre();
        let own = self.spread(&middle);
        let all: f64 = own.iter().sum();
        let mut cell = radius / float(most).sqrt();
        let mut why = None;
        while cell < radius {
            let found = self.joined(cell);
            cell *= 1.1;
            if found.triangles.len() > most {
                continue;
            }
            let lost = 1.0 - found.volume() / volume;
            if found.triangles.is_empty() || lost.abs() > LOST {
                why.get_or_insert(format!("loses {:.0} % of its volume", 100.0 * lost));
                continue;
            }
            let found = found.with_volume(volume, &centre);
            let new = found.spread(&middle);
            if (0..3).all(|k| (own[k] - new[k]).abs() <= MOVED * all) {
                return Ok(found);
            }
            why.get_or_insert("loses a part".to_owned());
        }
        let why = why.unwrap_or_else(|| "has too many separate parts".to_owned());
        Err(wrong(format!("with {most} panels, the shape {why}"))
            .help("allow more `panels`, or give a shape with fewer triangles"))
    }

    /// The integrals of the squares of x, y and z from a place over the volume.
    fn spread(&self, from: &Vector) -> Vector {
        let mut sum = [0.0; 3];
        for own in &self.triangles {
            let [a, b, c] = own.map(|k| sub(&self.corners[k], from));
            let volume = dot(&a, &cross(&b, &c)) / 6.0;
            for (k, sum) in sum.iter_mut().enumerate() {
                let (a, b, c) = (a[k], b[k], c[k]);
                *sum += volume / 10.0 * (a * a + b * b + c * c + a * b + b * c + c * a);
            }
        }
        sum
    }

    /// Joins all corners in each cell of a grid. The one that is left is as near as
    /// possible to the planes of all triangles there, so that edges and corners of
    /// the shape stay. P. Lindstrom, *Out-of-core simplification of large polygonal
    /// models*, SIGGRAPH (2000).
    fn joined(&self, cell: f64) -> Self {
        /// The planes of triangles, and the sum of their corners.
        #[derive(Default)]
        struct Cell {
            planes: [[f64; 4]; 3],
            middle: Vector,
            count: f64,
            place: usize,
        }
        // Half a cell aside, so that flat sides do not lie on borders of cells. A cell
        // is not as thick as the whole shape, so both sides of a plate stay apart.
        let (middle, _) = self.extent();
        let sides: Vector = from_fn(|k| {
            let far = self.corners.iter().map(|own| (own[k] - middle[k]).abs());
            cell.min(THIN * 2.0 * far.fold(0.0, f64::max))
        });
        let key = |own: &Vector| -> [i64; 3] {
            #[expect(clippy::cast_possible_truncation, reason = "it is a small whole number")]
            from_fn(|k| ((own[k] - middle[k]) / sides[k] + 0.5).floor() as i64)
        };
        let keys: Vec<[i64; 3]> = self.corners.iter().map(key).collect();
        let mut cells: BTreeMap<[i64; 3], Cell> = BTreeMap::new();
        for triangle in &self.triangles {
            let [a, b, c] = triangle.map(|k| self.corners[k]);
            let normal = cross(&sub(&b, &a), &sub(&c, &a));
            let distance = dot(&normal, &sub(&a, &middle));
            for k in *triangle {
                let own = cells.entry(keys[k]).or_default();
                for (i, row) in own.planes.iter_mut().enumerate() {
                    (0..3).for_each(|j| row[j] += normal[i] * normal[j]);
                    row[3] += normal[i] * distance;
                }
                own.middle = add(&own.middle, &sub(&self.corners[k], &middle));
                own.count += 1.0;
            }
        }
        let mut corners = Vec::new();
        for own in cells.values_mut() {
            own.place = corners.len();
            let mean = scale(&own.middle, &own.count.recip());
            let held = HELD * (0..3).map(|k| own.planes[k][k]).sum::<f64>();
            let rows: [Vector; 3] =
                from_fn(|i| from_fn(|j| own.planes[i][j] + if i == j { held } else { 0.0 }));
            let right: Vector = from_fn(|i| own.planes[i][3] + held * mean[i]);
            let size = dot(&rows[0], &cross(&rows[1], &rows[2]));
            // The matrix is symmetric, so its rows are its columns.
            let solved = [
                dot(&right, &cross(&rows[1], &rows[2])) / size,
                dot(&rows[0], &cross(&right, &rows[2])) / size,
                dot(&rows[0], &cross(&rows[1], &right)) / size,
            ];
            let near = length(&sub(&solved, &mean)) <= cell;
            corners.push(add(&middle, if near { &solved } else { &mean }));
        }
        // What is left of a thin part are triangles with the same corners, which
        // face each other.
        let mut kept: BTreeMap<[usize; 3], i64> = BTreeMap::new();
        for triangle in &self.triangles {
            let mut own = triangle.map(|k| cells[&keys[k]].place);
            if own[0] == own[1] || own[1] == own[2] || own[2] == own[0] {
                continue;
            }
            let least = (0..3).fold(0, |best, k| if own[k] < own[best] { k } else { best });
            own.rotate_left(least);
            let turned = own[1] > own[2];
            if turned {
                own.swap(1, 2);
            }
            *kept.entry(own).or_default() += if turned { -1 } else { 1 };
        }
        let mut triangles = Vec::new();
        for ([a, b, c], count) in kept {
            let own = if count > 0 { [a, b, c] } else { [a, c, b] };
            triangles.extend((0..count.abs()).map(|_| own));
        }
        Self { corners, triangles }.compact()
    }

    /// Divides the longest edges, with the triangles on both sides, until all are
    /// short enough or there are as many triangles as allowed.
    fn divide(&mut self, most: usize, longest: f64) {
        let size = |corners: &[Vector], a: usize, b: usize| length(&sub(&corners[a], &corners[b]));
        while self.triangles.len() < most {
            let edges = self.triangles.iter().flat_map(|[a, b, c]| [[*a, *b], [*b, *c], [*c, *a]]);
            // Rounding must not decide between edges of the same length.
            let edges = edges.map(|[a, b]| (size(&self.corners, a, b), [a.min(b), a.max(b)]));
            let best = edges.fold((longest, None), |(far, best), (own, edge)| {
                if own > far * (1.0 + 1e-9) { (own, Some(edge)) } else { (far, best) }
            });
            let (_, Some([a, b])) = best else { return };
            let new = self.corners.len();
            let middle = scale(&add(&self.corners[a], &self.corners[b]), &0.5);
            self.corners.push(middle);
            for k in 0..self.triangles.len() {
                let own = self.triangles[k];
                let on = |from: usize, to: usize| {
                    (0..3).find(|i| own[*i] == from && own[(i + 1) % 3] == to)
                };
                let Some(i) = on(a, b).or_else(|| on(b, a)) else { continue };
                let (first, second, third) = (own[i], own[(i + 1) % 3], own[(i + 2) % 3]);
                self.triangles[k] = [first, new, third];
                self.triangles.push([new, second, third]);
            }
        }
    }
}
