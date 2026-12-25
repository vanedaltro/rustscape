//! Triangles on the surfaces of shapes, for pictures.

use std::f64::consts::{PI, TAU};

use crate::contact::Shape;
use crate::float;
use crate::math::{Vector, cross, dot, length, scale, sub, unit};

/// How many sides a circle gets, and how many steps from its pole to its
/// equator a ball.
const SIDES: usize = 32;
const STEPS: usize = 8;

/// Points with normals, and triangles that are anticlockwise as seen from
/// outside.
#[derive(Debug, Clone, Default)]
pub(crate) struct Surface {
    pub points: Vec<(Vector, Vector)>,
    pub triangles: Vec<[usize; 3]>,
}

impl Surface {
    /// The surface of a shape. A plane is a square with sides of twice `far`.
    pub fn of(shape: &Shape, far: f64) -> Self {
        let mut own = Self::default();
        match shape {
            Shape::Plane => {
                let corners = [[-far, -far], [far, -far], [far, far], [-far, far]];
                own.face(&corners.map(|[x, y]| [x, y, 0.0]));
            }
            Shape::Sphere { radius } => own.turned(&ball(*radius, 0.0)),
            Shape::Capsule { radius, height } => own.turned(&ball(*radius, *height)),
            Shape::Block { size } => own.block(size),
            Shape::Cylinder { radius, height } => {
                let (r, h) = (*radius, height / 2.0);
                let (down, out, up) = ([0.0, -1.0], [1.0, 0.0], [0.0, 1.0]);
                own.turned(&[([0.0, -h], down), ([r, -h], down)]);
                own.turned(&[([r, -h], out), ([r, h], out)]);
                own.turned(&[([r, h], up), ([0.0, h], up)]);
            }
            Shape::Hull { corners } => {
                for [a, b, c] in hull(corners) {
                    own.face(&[corners[a], corners[b], corners[c]]);
                }
            }
            Shape::Mesh(mesh) => {
                for triangle in mesh.triangles() {
                    own.face(&triangle.map(|k| mesh.corners()[k]));
                }
            }
        }
        own
    }

    /// Adds a flat polygon.
    fn face(&mut self, corners: &[Vector]) {
        let first = self.points.len();
        let normal = cross(&sub(&corners[1], &corners[0]), &sub(&corners[2], &corners[0]));
        let normal = unit(&normal).unwrap_or([0.0, 0.0, 1.0]);
        self.points.extend(corners.iter().map(|corner| (*corner, normal)));
        self.triangles.extend((2..corners.len()).map(|k| [first, first + k - 1, first + k]));
    }

    fn block(&mut self, size: &Vector) {
        for axis in 0..3 {
            for side in [-0.5, 0.5] {
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let corner = |a: f64, b: f64| {
                    let mut point = [0.0; 3];
                    point[axis] = side * size[axis];
                    point[u] = a * size[u];
                    // The other way round on the other side.
                    point[v] = b * side * size[v];
                    point
                };
                self.face(&[
                    corner(-0.5, -1.0),
                    corner(0.5, -1.0),
                    corner(0.5, 1.0),
                    corner(-0.5, 1.0),
                ]);
            }
        }
    }

    /// Turns a line of points `[radius, z]` with normals about the axis z. The
    /// line goes upwards on the outside.
    fn turned(&mut self, line: &[([f64; 2], [f64; 2])]) {
        let first = self.points.len();
        for ([r, z], [out, up]) in line {
            for side in 0..=SIDES {
                let (sin, cos) = (TAU * float(side % SIDES) / float(SIDES)).sin_cos();
                self.points.push(([r * cos, r * sin, *z], [out * cos, out * sin, *up]));
            }
        }
        let row = SIDES + 1;
        for step in 0..line.len() - 1 {
            for side in 0..SIDES {
                let a = first + step * row + side;
                let (b, c, d) = (a + 1, a + row, a + row + 1);
                // At a pole, one of the two has no area.
                if line[step].0[0] > 0.0 {
                    self.triangles.push([a, b, d]);
                }
                if line[step + 1].0[0] > 0.0 {
                    self.triangles.push([a, d, c]);
                }
            }
        }
    }
}

/// The outline of a ball that is cut in the middle and pulled apart.
fn ball(radius: f64, height: f64) -> Vec<([f64; 2], [f64; 2])> {
    let half = |side: f64| {
        (0..=STEPS).map(move |step| {
            let step = if side < 0.0 { step } else { STEPS - step };
            // The angle from the pole.
            let (sin, cos) = (PI / 2.0 * float(step) / float(STEPS)).sin_cos();
            ([radius * sin, side * (height / 2.0 + radius * cos)], [sin, side * cos])
        })
    };
    half(-1.0).chain(half(1.0)).collect()
}

/// The triangles of a convex hull, found by adding one corner after another.
/// None if all points lie in a plane.
pub(crate) fn hull(points: &[Vector]) -> Vec<[usize; 3]> {
    let far = points.iter().flatten().fold(0.0_f64, |most, x| most.max(x.abs()));
    let tolerance = 1e-9 * far;
    let normal =
        |[a, b, c]: [usize; 3]| cross(&sub(&points[b], &points[a]), &sub(&points[c], &points[a]));
    let farthest = |size: &dyn Fn(usize) -> f64| {
        (0..points.len()).max_by(|a, b| size(*a).total_cmp(&size(*b))).unwrap_or(0)
    };
    if points.len() < 4 {
        return Vec::new();
    }
    // A first tetrahedron from points that are far from each other.
    let a = farthest(&|k| length(&sub(&points[k], &points[0])));
    let b = farthest(&|k| length(&sub(&points[k], &points[a])));
    let c = farthest(&|k| length(&normal([a, b, k])));
    let Some(up) = unit(&normal([a, b, c])) else { return Vec::new() };
    let height = |k: usize| dot(&up, &sub(&points[k], &points[a]));
    let d = farthest(&|k| height(k).abs());
    if height(d).abs() <= tolerance {
        return Vec::new();
    }
    let [a, b] = if height(d) > 0.0 { [b, a] } else { [a, b] };
    let mut faces = vec![[a, b, c], [a, d, b], [b, d, c], [c, d, a]];
    for k in 0..points.len() {
        let visible = |face: &[usize; 3]| {
            let up = unit(&normal(*face));
            up.is_some_and(|up| dot(&up, &sub(&points[k], &points[face[0]])) > tolerance)
        };
        let (seen, mut kept): (Vec<[usize; 3]>, Vec<_>) =
            faces.iter().partition(|face| visible(face));
        let edges: Vec<[usize; 2]> =
            seen.iter().flat_map(|[a, b, c]| [[*a, *b], [*b, *c], [*c, *a]]).collect();
        // The outline of what the new corner sees is joined to it.
        let outline = edges.iter().filter(|[a, b]| !edges.contains(&[*b, *a]));
        kept.extend(outline.map(|[a, b]| [*a, *b, k]));
        faces = kept;
    }
    faces
}

/// A capsule from one point to another, or `None` if they are the same.
pub(crate) fn bone(from: &Vector, to: &Vector, radius: f64) -> Option<crate::Solid> {
    let way = sub(to, from);
    let axis = unit(&way).filter(|_| length(&way) > radius)?;
    let position = crate::math::add(from, &scale(&way, &0.5));
    let rotation = crate::Frame::along(axis);
    let shape = Shape::Capsule { radius, height: length(&way) };
    Some(shape.at(crate::Frame { position, rotation }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MassProperties;

    /// The volume inside, with the sign that says whether triangles face
    /// outwards, comes from the mass properties of the surface.
    #[test]
    fn surfaces_are_closed_and_face_outwards() {
        let corners: Vec<Vector> =
            (0..27).map(|k| [k % 3, k / 3 % 3, k / 9].map(|x| f64::from(x) - 1.0)).collect();
        let shapes = [
            (Shape::Block { size: [1.0, 2.0, 3.0] }, [13.0, 10.0, 5.0].map(|x| x / 12.0), 1e-12),
            (Shape::Hull { corners }, [2.0 / 3.0; 3], 1e-12),
            (Shape::Sphere { radius: 1.0 }, [0.4; 3], 0.02),
            (Shape::Cylinder { radius: 1.0, height: 1.0 }, [1.0 / 3.0, 1.0 / 3.0, 0.5], 0.01),
        ];
        for (shape, inertia, tolerance) in shapes {
            let surface = Surface::of(&shape, 1.0);
            let corners: Vec<Vector> = surface.points.iter().map(|(point, _)| *point).collect();
            let solid = MassProperties::solid(1.0, &corners, &surface.triangles).unwrap();
            for k in 0..3 {
                let own = solid.inertia[k][k];
                assert!((own - inertia[k]).abs() < tolerance, "{shape:?}: {own} {}", inertia[k]);
            }
            for triangle in &surface.triangles {
                let [a, b, c] = triangle.map(|k| corners[k]);
                let normal = cross(&sub(&b, &a), &sub(&c, &a));
                assert!(dot(&normal, &surface.points[triangle[0]].1) > 0.0, "{shape:?}");
            }
        }
        assert_eq!(hull(&[[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0]]).len(), 0);
    }
}
