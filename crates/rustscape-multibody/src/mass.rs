//! Mass, centre of mass and inertia of rigid bodies.

use std::array::from_fn;

use rustscape_ir::Diagnostic;

use crate::math::{
    Frame, Matrix, Scalar, Spatial, Vector, add, constant, cross, dot, length, product, scale, sub,
    transposed,
};

/// How far an inertia may miss the rules that all bodies obey, relative to its
/// size, because its digits were cut off.
const ROUNDING: f64 = 1e-3;

/// Mass, centre of mass and inertia of a rigid body.
///
/// ```
/// use rustscape_multibody::{Frame, MassProperties};
///
/// // A dumb-bell of two balls of steel, 0.4 m apart.
/// let ball = MassProperties::sphere(4.0, 0.05);
/// let bell = ball.placed(&Frame::at([0.2, 0.0, 0.0]))
///     .joined(&ball.placed(&Frame::at([-0.2, 0.0, 0.0])));
/// assert_eq!(bell.mass, 8.0);
/// // Steiner's theorem: 2 (2/5 m r^2 + m d^2).
/// assert!((bell.inertia[2][2] - 2.0 * (0.4 * 4.0 * 0.0025 + 4.0 * 0.04)).abs() < 1e-15);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    /// Mass in kg.
    pub mass: f64,
    /// Centre of mass in m.
    pub centre: Vector,
    /// Inertia in kg m^2 about the centre of mass, along the axes of the body.
    pub inertia: Matrix,
}

fn diagonal(values: Vector) -> Matrix {
    from_fn(|i| from_fn(|k| if i == k { values[i] } else { 0.0 }))
}

/// `|v|^2 - v v'`, the inertia of a unit mass at `v`.
fn at_distance(v: &Vector) -> Matrix {
    let square = dot(v, v);
    from_fn(|i| from_fn(|k| if i == k { square - v[i] * v[i] } else { -v[i] * v[k] }))
}

impl MassProperties {
    /// No mass at all.
    pub const NONE: Self = Self { mass: 0.0, centre: [0.0; 3], inertia: [[0.0; 3]; 3] };

    /// A mass at one point.
    #[must_use]
    pub fn point(mass: f64, position: Vector) -> Self {
        Self { mass, centre: position, ..Self::NONE }
    }

    /// A body with its centre of mass at the origin and the given inertia about
    /// its axes, which are principal ones.
    #[must_use]
    pub fn principal(mass: f64, inertia: Vector) -> Self {
        Self { mass, centre: [0.0; 3], inertia: diagonal(inertia) }
    }

    /// A solid ball around the origin.
    #[must_use]
    pub fn sphere(mass: f64, radius: f64) -> Self {
        Self::principal(mass, [0.4 * mass * radius * radius; 3])
    }

    /// A solid block around the origin with these lengths of its edges.
    #[must_use]
    pub fn block(mass: f64, [x, y, z]: Vector) -> Self {
        let (x, y, z) = (x * x, y * y, z * z);
        Self::principal(mass, [y + z, x + z, x + y].map(|sum| mass * sum / 12.0))
    }

    /// A solid cylinder around the origin with its axis along z.
    #[must_use]
    pub fn cylinder(mass: f64, radius: f64, height: f64) -> Self {
        let side = mass * (3.0 * radius * radius + height * height) / 12.0;
        Self::principal(mass, [side, side, 0.5 * mass * radius * radius])
    }

    /// A tube around the origin with its axis along z.
    #[must_use]
    pub fn tube(mass: f64, inner: f64, outer: f64, height: f64) -> Self {
        let squares = inner * inner + outer * outer;
        let side = mass * (3.0 * squares + height * height) / 12.0;
        Self::principal(mass, [side, side, 0.5 * mass * squares])
    }

    /// A solid cylinder along z with half balls on its ends. `height` is that
    /// of the cylinder alone.
    #[must_use]
    pub fn capsule(mass: f64, radius: f64, height: f64) -> Self {
        // Volumes without the common factor pi r^2.
        let (cylinder, balls) = (height, 4.0 * radius / 3.0);
        let density = mass / (cylinder + balls);
        let (m, half) = (density * cylinder, density * balls / 2.0);
        // The centre of a half ball is 3/8 r from its flat side.
        let part = Self::cylinder(m, radius, height);
        let square = radius * radius;
        let cap = |side: f64| Self {
            mass: half,
            centre: [0.0, 0.0, side * (height / 2.0 + 0.375 * radius)],
            inertia: diagonal([83.0 / 320.0, 83.0 / 320.0, 0.4].map(|k| k * half * square)),
        };
        let mut whole = part.joined(&cap(1.0)).joined(&cap(-1.0));
        whole.mass = mass;
        whole
    }

    /// A solid with a closed surface of triangles whose corners are listed
    /// anticlockwise as seen from outside.
    ///
    /// # Errors
    ///
    /// Fails if a triangle names a corner that does not exist or the surface
    /// encloses no volume.
    pub fn solid(
        mass: f64,
        corners: &[Vector],
        triangles: &[[usize; 3]],
    ) -> Result<Self, Diagnostic> {
        let wrong = |text: &str| Diagnostic::error("invalid-shape", text);
        let origin = corners.first().copied().unwrap_or_default();
        // Sums over the tetrahedra between the triangles and one point:
        // six times the volume, the first and the second moments.
        let (mut volume, mut first) = (0.0, [0.0; 3]);
        let mut second = [[0.0; 3]; 3];
        for triangle in triangles {
            let mut points = [[0.0; 3]; 3];
            for (point, corner) in points.iter_mut().zip(triangle) {
                let corner = corners.get(*corner);
                let corner = corner
                    .ok_or_else(|| wrong("a triangle of the surface has an unknown corner"))?;
                *point = sub(corner, &origin);
            }
            let part = dot(&points[0], &cross(&points[1], &points[2]));
            let sum = add(&add(&points[0], &points[1]), &points[2]);
            volume += part;
            first = add(&first, &scale(&sum, &(part / 4.0)));
            for (i, row) in second.iter_mut().enumerate() {
                for (k, entry) in row.iter_mut().enumerate() {
                    let own: f64 = points.iter().map(|p| p[i] * p[k]).sum();
                    *entry += part * (own + sum[i] * sum[k]) / 20.0;
                }
            }
        }
        if !(volume > 0.0 && volume.is_finite()) {
            return Err(wrong("the surface encloses no volume, or its triangles face inwards"));
        }
        let centre = scale(&first, &volume.recip());
        let trace: f64 = (0..3).map(|i| second[i][i]).sum();
        let about_origin: Matrix = from_fn(|i| {
            from_fn(|k| mass / volume * (if i == k { trace - second[i][i] } else { -second[i][k] }))
        });
        let shift = at_distance(&centre);
        let inertia = from_fn(|i| from_fn(|k| about_origin[i][k] - mass * shift[i][k]));
        Ok(Self { mass, centre: add(&origin, &centre), inertia })
    }

    /// The same body where a frame puts it, as seen from outside the frame.
    #[must_use]
    pub fn placed(&self, frame: &Frame) -> Self {
        let turned =
            product(&product(&frame.rotation, &self.inertia), &transposed(&frame.rotation));
        Self { mass: self.mass, centre: frame.point(&self.centre), inertia: turned }
    }

    /// Two bodies as one.
    #[must_use]
    pub fn joined(&self, other: &Self) -> Self {
        let mass = self.mass + other.mass;
        if mass == 0.0 {
            return Self::NONE;
        }
        let moments = add(&scale(&self.centre, &self.mass), &scale(&other.centre, &other.mass));
        let centre = scale(&moments, &mass.recip());
        let shifts = [self, other]
            .map(|part| (part.mass, at_distance(&sub(&part.centre, &centre)), part.inertia));
        let inertia = from_fn(|i| {
            from_fn(|k| shifts.iter().map(|(m, shift, own)| own[i][k] + m * shift[i][k]).sum())
        });
        Self { mass, centre, inertia }
    }

    /// The inertia about the origin instead of the centre of mass.
    #[must_use]
    pub fn inertia_at_origin(&self) -> Matrix {
        let shift = at_distance(&self.centre);
        from_fn(|i| from_fn(|k| self.inertia[i][k] + self.mass * shift[i][k]))
    }

    /// The moments of inertia about the principal axes, smallest first.
    #[must_use]
    pub fn principal_moments(&self) -> Vector {
        let mut m = self.inertia;
        // Turns that make one entry after the other zero (Jacobi).
        for sweep in 0..60 {
            let (i, k) = [(0, 1), (0, 2), (1, 2)][sweep % 3];
            if m[i][k] == 0.0 {
                continue;
            }
            let angle = 0.5 * (2.0 * m[i][k]).atan2(m[k][k] - m[i][i]);
            let axis = from_fn(|n| if n == 3 - i - k { 1.0 } else { 0.0 });
            // From i to k is a positive turn except for the pair of x and z.
            let angle = if k - i == 1 { angle } else { -angle };
            let turn = Frame::identity().turned(axis, -angle).rotation;
            m = product(&product(&transposed(&turn), &m), &turn);
        }
        let mut found: Vector = from_fn(|i| m[i][i]);
        found.sort_by(f64::total_cmp);
        found
    }

    /// Why no rigid body can have these properties, if that is so.
    pub(crate) fn problem(&self) -> Option<String> {
        let finite = self.mass.is_finite()
            && self.centre.iter().chain(self.inertia.iter().flatten()).all(|x| x.is_finite());
        if !finite {
            return Some("a mass, centre or inertia is not a finite number".into());
        }
        if self.mass < 0.0 {
            return Some(format!("the mass {} kg is negative", self.mass));
        }
        let size = self.inertia.iter().flatten().fold(0.0_f64, |most, x| most.max(x.abs()));
        let uneven =
            |(i, k): (usize, usize)| (self.inertia[i][k] - self.inertia[k][i]).abs() > 1e-9 * size;
        if [(0, 1), (0, 2), (1, 2)].into_iter().any(uneven) {
            return Some("the matrix of inertia is not symmetric".into());
        }
        let [a, b, c] = self.principal_moments();
        if a < -ROUNDING * size {
            return Some(format!("the principal moment of inertia {a:.3e} kg*m^2 is negative"));
        }
        if a + b < c - ROUNDING * size {
            return Some(format!(
                "the principal moments of inertia {a:.4e}, {b:.4e} and {c:.4e} kg*m^2 fit no \
                 body, because the largest exceeds the sum of the others"
            ));
        }
        (self.mass == 0.0 && size > 0.0).then(|| "it has inertia but no mass".into())
    }

    /// Whether it cannot influence any motion.
    pub(crate) fn is_none(&self) -> bool {
        self.mass == 0.0 && self.inertia == [[0.0; 3]; 3]
    }

    pub(crate) fn about_origin(&self) -> Inertia {
        Inertia {
            mass: self.mass,
            moment: scale(&self.centre, &self.mass),
            second: self.inertia_at_origin(),
        }
    }

    /// Distance of the centre of mass from the origin plus the radius of
    /// gyration, a measure of the size of the body.
    pub(crate) fn extent(&self) -> f64 {
        if self.mass == 0.0 {
            return 0.0;
        }
        let trace: f64 = (0..3).map(|i| self.inertia[i][i]).sum();
        length(&self.centre) + (trace.max(0.0) / self.mass).sqrt()
    }
}

/// Mass properties about the origin of a frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Inertia {
    mass: f64,
    /// Mass times centre of mass.
    moment: Vector,
    second: Matrix,
}

impl Inertia {
    /// The momentum of a motion, or the force for an acceleration.
    pub fn times<T: Scalar>(&self, m: &Spatial<T>) -> Spatial<T> {
        let moment = constant::<T>(self.moment);
        let turned: Vector<T> = from_fn(|i| dot(&constant(self.second[i]), &m.angular));
        Spatial {
            angular: add(&turned, &cross(&moment, &m.linear)),
            linear: sub(&scale(&m.linear, &T::from(self.mass)), &cross(&moment, &m.angular)),
        }
    }

    pub fn matrix(&self) -> [[f64; 6]; 6] {
        // The matrix is symmetric, so its columns are its rows.
        from_fn(|k| {
            let unit = from_fn(|i| if i == k { 1.0 } else { 0.0 });
            self.times(&Spatial::from_array(unit)).to_array()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f64], b: &[f64], relative: f64) {
        let size = b.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() <= relative * size), "{a:?}\n{b:?}");
    }

    /// F. Tonon, "Explicit exact formulas for the 3-D tetrahedron inertia
    /// tensor in terms of its vertex coordinates", Journal of Mathematics and
    /// Statistics 1 (2004), gives this example with density one.
    #[test]
    fn published_tetrahedron() {
        let corners = [
            [8.332_20, -11.868_75, 0.933_55],
            [0.755_23, 5.000_00, 16.370_72],
            [52.612_36, 5.000_00, -5.385_80],
            [2.000_00, 5.000_00, 3.000_00],
        ];
        let faces = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [0, 3, 2]];
        let edge = |k: usize| sub(&corners[k], &corners[0]);
        let volume = dot(&edge(1), &cross(&edge(2), &edge(3))).abs() / 6.0;
        let faces = if MassProperties::solid(1.0, &corners, &faces).is_ok() {
            faces
        } else {
            faces.map(|[a, b, c]| [a, c, b])
        };
        let body = MassProperties::solid(volume, &corners, &faces).unwrap();
        near(&body.centre, &[15.924_92, 0.782_81, 3.729_62], 2e-6);
        let [[xx, xy, xz], [_, yy, yz], [_, _, zz]] = body.inertia;
        let published = [43_520.332_57, 194_711.289_38, 191_168.761_73];
        near(&[xx, yy, zz], &published, 1e-6);
        // The paper calls the products of inertia a', b' and c'.
        near(&[yz.abs(), xz.abs(), xy.abs()], &[4_417.661_50, 46_343.166_62, 11_996.201_19], 1e-6);
    }

    #[test]
    fn shapes_agree_with_their_surfaces() {
        let (x, y, z) = (0.3, 0.5, 0.7);
        let corners: Vec<Vector> = (0..8)
            .map(|k| {
                let side = |bit: usize, size: f64| if k >> bit & 1 == 1 { size } else { 0.0 };
                [side(0, x), side(1, y), side(2, z)]
            })
            .collect();
        let quads =
            [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let faces: Vec<_> = quads.iter().flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]]).collect();
        let solid = MassProperties::solid(2.0, &corners, &faces).unwrap();
        let block =
            MassProperties::block(2.0, [x, y, z]).placed(&Frame::at([x / 2.0, y / 2.0, z / 2.0]));
        near(&solid.centre, &block.centre, 1e-14);
        near(solid.inertia.as_flattened(), block.inertia.as_flattened(), 1e-14);
        let inside_out: Vec<_> = faces.iter().map(|&[a, b, c]| [a, c, b]).collect();
        assert!(MassProperties::solid(2.0, &corners, &inside_out).is_err());
        assert!(MassProperties::solid(2.0, &corners, &[[0, 1, 9]]).is_err());
        assert!(MassProperties::solid(2.0, &[], &[]).is_err());
    }

    #[test]
    fn capsules_lie_between_balls_and_rods() {
        // Without a cylinder it is a ball.
        let ball = MassProperties::sphere(3.0, 0.2);
        let capsule = MassProperties::capsule(3.0, 0.2, 0.0);
        near(capsule.inertia.as_flattened(), ball.inertia.as_flattened(), 1e-14);
        // Very thin ones are rods: m l^2 / 12.
        let rod = MassProperties::capsule(3.0, 1e-6, 2.0);
        near(&[rod.inertia[0][0]], &[1.0], 1e-5);
        // A tube without a hole is a cylinder, and a tube is a cylinder less
        // another one.
        let whole = MassProperties::cylinder(4.0, 0.2, 0.5);
        assert_eq!(MassProperties::tube(4.0, 0.0, 0.2, 0.5), whole);
        let hole = MassProperties::cylinder(1.0, 0.1, 0.5);
        let tube = MassProperties::tube(3.0, 0.1, 0.2, 0.5).joined(&hole);
        near(tube.inertia.as_flattened(), whole.inertia.as_flattened(), 1e-14);
    }

    #[test]
    fn principal_moments_do_not_depend_on_the_frame() {
        let body = MassProperties::principal(1.0, [0.3, 0.1, 0.25]);
        for angles in [[0.0, 0.0, 0.9], [0.0, 0.7, 0.0], [1.3, 0.0, 0.0], [0.3, -1.2, 2.2]] {
            let turned = body.placed(&Frame::from_angles([0.0; 3], angles));
            near(&turned.principal_moments(), &[0.1, 0.25, 0.3], 1e-12);
            assert_eq!(turned.problem(), None);
        }
    }

    #[test]
    fn impossible_bodies_are_refused() {
        let problem = |body: MassProperties| body.problem().unwrap();
        assert!(problem(MassProperties::principal(1.0, [1.0, 1.0, 2.1])).contains("exceeds"));
        assert!(problem(MassProperties::principal(1.0, [1.0, -1.0, 1.0])).contains("negative"));
        assert!(problem(MassProperties::point(-1.0, [0.0; 3])).contains("negative"));
        assert!(problem(MassProperties::point(f64::NAN, [0.0; 3])).contains("finite"));
        assert!(problem(MassProperties::principal(0.0, [1.0; 3])).contains("no mass"));
        // A flat plate just meets the limit.
        assert_eq!(MassProperties::principal(1.0, [1.0, 2.0, 3.0]).problem(), None);
    }

    #[test]
    fn momentum_is_that_of_the_centre() {
        let body = MassProperties::block(2.0, [0.1, 0.2, 0.3])
            .placed(&Frame::from_angles([0.4, -0.1, 0.2], [0.5, 0.1, 0.9]));
        let motion = Spatial { angular: [0.3, -0.7, 1.1], linear: [0.2, 0.1, -0.5] };
        let momentum = body.about_origin().times(&motion);
        let linear = scale(&motion.velocity_at(&body.centre), &body.mass);
        near(&momentum.linear, &linear, 1e-14);
        let spin: Vector = from_fn(|i| dot(&body.inertia[i], &motion.angular));
        near(&momentum.angular, &add(&spin, &cross(&body.centre, &linear)), 1e-14);
    }
}
