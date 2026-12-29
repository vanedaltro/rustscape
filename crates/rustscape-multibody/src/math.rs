//! Frames and spatial vectors over any kind of number.
//!
//! A spatial vector joins a rotational and a linear part. Motions are measured
//! at the origin of the frame whose axes they use, and moments are taken about
//! it. The rules are those of R. Featherstone, *Rigid Body Dynamics
//! Algorithms*, Springer (2008).

// Formulas with components are easier to compare with a book this way.
#![allow(clippy::many_single_char_names)]

use std::array::from_fn;
use std::fmt::Debug;
use std::ops::{Add, Div, Mul, Neg, Sub};

use rustscape_ir::{BinaryOp, Number as _, UnaryOp};

/// A number, or an expression that stands for one.
pub trait Scalar:
    Clone
    + Debug
    + From<f64>
    + Add<Output = Self>
    + Sub<Output = Self>
    + Mul<Output = Self>
    + Div<Output = Self>
    + Neg<Output = Self>
{
    /// The sine.
    #[must_use]
    fn sin(self) -> Self;
    /// The cosine.
    #[must_use]
    fn cos(self) -> Self;
    /// The power of e.
    #[must_use]
    fn exp(self) -> Self;
    /// The square root.
    #[must_use]
    fn sqrt(self) -> Self;
    /// The angle with this as its sine and the other one as its cosine, both
    /// times any positive number.
    #[must_use]
    fn atan2(self, cosine: Self) -> Self;
    /// The larger of two.
    #[must_use]
    fn max(self, other: Self) -> Self;
    /// The smaller of two.
    #[must_use]
    fn min(self, other: Self) -> Self;
    /// `yes` if this is above zero, otherwise `no`.
    #[must_use]
    fn if_positive(self, yes: Self, no: Self) -> Self;
    /// The same for two sides that meet without a jump, so that a simulation
    /// need not find the moment at which it changes.
    #[must_use]
    fn if_positive_quietly(self, yes: Self, no: Self) -> Self {
        self.if_positive(yes, no)
    }
    /// The largest whole number that is not above this one.
    #[must_use]
    fn floor(self) -> Self;
    /// The number, if it is known now.
    fn known(&self) -> Option<f64>;
}

impl Scalar for f64 {
    fn floor(self) -> Self {
        self.floor()
    }
    fn known(&self) -> Option<f64> {
        Some(*self)
    }
    fn sin(self) -> Self {
        self.unary(UnaryOp::Sin)
    }
    fn cos(self) -> Self {
        self.unary(UnaryOp::Cos)
    }
    fn exp(self) -> Self {
        self.unary(UnaryOp::Exp)
    }
    fn sqrt(self) -> Self {
        self.sqrt()
    }
    fn atan2(self, cosine: Self) -> Self {
        self.binary(BinaryOp::Atan2, cosine)
    }
    fn max(self, other: Self) -> Self {
        self.max(other)
    }
    fn min(self, other: Self) -> Self {
        self.min(other)
    }
    fn if_positive(self, yes: Self, no: Self) -> Self {
        if self > 0.0 { yes } else { no }
    }
}

/// Three components along the axes of a frame.
pub type Vector<T = f64> = [T; 3];

/// Three rows of three numbers.
pub type Matrix<T = f64> = [[T; 3]; 3];

pub(crate) fn constant<T: Scalar>(v: Vector) -> Vector<T> {
    v.map(T::from)
}

pub(crate) fn zero<T: Scalar>() -> Vector<T> {
    from_fn(|_| T::from(0.0))
}

pub(crate) fn add<T: Scalar>(a: &Vector<T>, b: &Vector<T>) -> Vector<T> {
    from_fn(|i| a[i].clone() + b[i].clone())
}

pub(crate) fn sub<T: Scalar>(a: &Vector<T>, b: &Vector<T>) -> Vector<T> {
    from_fn(|i| a[i].clone() - b[i].clone())
}

pub(crate) fn scale<T: Scalar>(a: &Vector<T>, by: &T) -> Vector<T> {
    from_fn(|i| a[i].clone() * by.clone())
}

pub(crate) fn dot<T: Scalar>(a: &Vector<T>, b: &Vector<T>) -> T {
    let [x, y, z] = from_fn(|i| a[i].clone() * b[i].clone());
    x + y + z
}

pub(crate) fn cross<T: Scalar>(a: &Vector<T>, b: &Vector<T>) -> Vector<T> {
    from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        a[j].clone() * b[k].clone() - a[k].clone() * b[j].clone()
    })
}

pub(crate) fn length(a: &Vector) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn column<T: Scalar>(m: &Matrix<T>, k: usize) -> Vector<T> {
    from_fn(|i| m[i][k].clone())
}

pub(crate) fn times<T: Scalar>(m: &Matrix<T>, v: &Vector<T>) -> Vector<T> {
    from_fn(|i| dot(&m[i], v))
}

/// The product of the transposed matrix and a vector.
pub(crate) fn times_transposed<T: Scalar>(m: &Matrix<T>, v: &Vector<T>) -> Vector<T> {
    from_fn(|k| dot(&column(m, k), v))
}

pub(crate) fn product<T: Scalar>(a: &Matrix<T>, b: &Matrix<T>) -> Matrix<T> {
    from_fn(|i| from_fn(|k| dot(&a[i], &column(b, k))))
}

pub(crate) fn transposed<T: Scalar>(m: &Matrix<T>) -> Matrix<T> {
    from_fn(|i| column(m, i))
}

pub(crate) fn identity<T: Scalar>() -> Matrix<T> {
    from_fn(|i| from_fn(|k| T::from(if i == k { 1.0 } else { 0.0 })))
}

/// The turn by an angle, given by sine and cosine, about a unit vector.
pub(crate) fn turn<T: Scalar>(axis: &Vector, sin: &T, cos: &T) -> Matrix<T> {
    let rest = T::from(1.0) - cos.clone();
    from_fn(|i| {
        from_fn(|k| {
            let outer = rest.clone() * T::from(axis[i] * axis[k]);
            if i == k {
                // The factors of a coordinate axis are exactly zero and one.
                return T::from(axis[i] * axis[i]) + cos.clone() * T::from(1.0 - axis[i] * axis[i]);
            }
            let other = 3 - i - k;
            let sense = if (i + 1) % 3 == k { -1.0 } else { 1.0 };
            outer + sin.clone() * T::from(sense * axis[other])
        })
    })
}

/// The rotation of a quaternion with the real part first. Its length does not
/// matter.
pub(crate) fn from_quaternion<T: Scalar>(q: &[T; 4]) -> Matrix<T> {
    let [w, x, y, z] = q.clone();
    let square = |a: &T| a.clone() * a.clone();
    let two = |a: &T, b: &T| T::from(2.0) * a.clone() * b.clone();
    let (ww, xx, yy, zz) = (square(&w), square(&x), square(&y), square(&z));
    let size = ww.clone() + xx.clone() + yy.clone() + zz.clone();
    let m = [
        [
            ww.clone() + xx.clone() - yy.clone() - zz.clone(),
            two(&x, &y) - two(&w, &z),
            two(&x, &z) + two(&w, &y),
        ],
        [
            two(&x, &y) + two(&w, &z),
            ww.clone() - xx.clone() + yy.clone() - zz.clone(),
            two(&y, &z) - two(&w, &x),
        ],
        [two(&x, &z) - two(&w, &y), two(&y, &z) + two(&w, &x), ww - xx - yy + zz],
    ];
    m.map(|row| row.map(|value| value / size.clone()))
}

/// The quaternion of a rotation, with a real part that is not negative.
pub(crate) fn to_quaternion(m: &Matrix) -> [f64; 4] {
    // Start from the largest component, so that nothing small is divided by.
    let trace = m[0][0] + m[1][1] + m[2][2];
    let largest = (0..3).fold(0, |best, i| if m[i][i] > m[best][best] { i } else { best });
    let mut q = [0.0; 4];
    if trace > m[largest][largest] {
        q[0] = 1.0 + trace;
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            q[i + 1] = m[k][j] - m[j][k];
        }
    } else {
        let (i, j, k) = (largest, (largest + 1) % 3, (largest + 2) % 3);
        q[0] = m[k][j] - m[j][k];
        q[i + 1] = 1.0 + m[i][i] - m[j][j] - m[k][k];
        q[j + 1] = m[j][i] + m[i][j];
        q[k + 1] = m[k][i] + m[i][k];
    }
    normalised(q)
}

/// A quaternion of length one with a real part that is not negative.
pub(crate) fn normalised(q: [f64; 4]) -> [f64; 4] {
    let size = q.iter().map(|x| x * x).sum::<f64>().sqrt();
    let size = if q[0] < 0.0 { -size } else { size };
    if size == 0.0 || !size.is_finite() { [1.0, 0.0, 0.0, 0.0] } else { q.map(|x| x / size) }
}

/// Whether numbers can be a quaternion: their squares neither vanish nor
/// overflow.
pub(crate) fn is_turn(q: &[f64]) -> bool {
    q.iter().map(|x| x * x).sum::<f64>().is_normal()
}

/// The product of two quaternions: first the turn `b`, then `a`.
pub(crate) fn quaternion_product<T: Scalar>(a: &[T; 4], b: &[T; 4]) -> [T; 4] {
    let vector = |q: &[T; 4]| -> Vector<T> { from_fn(|i| q[i + 1].clone()) };
    let (av, bv) = (vector(a), vector(b));
    let v = add(&add(&scale(&bv, &a[0]), &scale(&av, &b[0])), &cross(&av, &bv));
    let [x, y, z] = v;
    [a[0].clone() * b[0].clone() - dot(&av, &bv), x, y, z]
}

/// The vector along the axis of a rotation whose length is the angle, up to
/// half a turn.
pub(crate) fn rotation_vector(m: &Matrix) -> Vector {
    let [w, x, y, z] = to_quaternion(m);
    let v = [x, y, z];
    let size = length(&v);
    if size < 1e-12 { v.map(|x| 2.0 * x) } else { v.map(|x| x * 2.0 * size.atan2(w) / size) }
}

/// A unit vector, or `None` for one without a direction.
pub(crate) fn unit(v: &Vector) -> Option<Vector> {
    let size = length(v);
    // Exact unit vectors stay exact.
    let found = if (size - 1.0).abs() < 1e-15 { *v } else { v.map(|x| x / size) };
    (size > 0.0 && size.is_finite()).then_some(found)
}

/// A place and an orientation, relative to another frame.
///
/// ```
/// use rustscape_multibody::Frame;
///
/// // One metre along x, then a quarter turn about z.
/// let hand = Frame::at([1.0, 0.0, 0.0]).turned([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
/// let tip = hand.point(&[0.5, 0.0, 0.0]);
/// assert!((tip[0] - 1.0).abs() < 1e-15 && (tip[1] - 0.5).abs() < 1e-15);
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame<T = f64> {
    /// Where its origin is.
    pub position: Vector<T>,
    /// Its axes, as the columns of a matrix.
    pub rotation: Matrix<T>,
}

impl<T: Scalar> Frame<T> {
    /// The same place and orientation as the other frame.
    #[must_use]
    pub fn identity() -> Self {
        Self { position: zero(), rotation: identity() }
    }

    /// A point given in this frame, as the outer frame sees it.
    #[must_use]
    pub fn point(&self, p: &Vector<T>) -> Vector<T> {
        add(&self.position, &times(&self.rotation, p))
    }

    /// A direction given in this frame, as the outer frame sees it.
    #[must_use]
    pub fn direction(&self, v: &Vector<T>) -> Vector<T> {
        times(&self.rotation, v)
    }

    /// The frame `inner`, which is given in this one, as the outer frame sees
    /// it.
    #[must_use]
    pub fn then(&self, inner: &Self) -> Self {
        Self {
            position: self.point(&inner.position),
            rotation: product(&self.rotation, &inner.rotation),
        }
    }

    /// The outer frame as this one sees it.
    #[must_use]
    pub fn inverse(&self) -> Self {
        let back = times_transposed(&self.rotation, &self.position);
        Self { position: back.map(Neg::neg), rotation: transposed(&self.rotation) }
    }

    /// A motion of the outer frame, as this frame sees it.
    pub(crate) fn motion_inward(&self, m: &Spatial<T>) -> Spatial<T> {
        let linear = add(&m.linear, &cross(&m.angular, &self.position));
        Spatial {
            angular: times_transposed(&self.rotation, &m.angular),
            linear: times_transposed(&self.rotation, &linear),
        }
    }

    /// A force in this frame, as the outer frame sees it.
    pub(crate) fn force_outward(&self, f: &Spatial<T>) -> Spatial<T> {
        let linear = times(&self.rotation, &f.linear);
        let angular = times(&self.rotation, &f.angular);
        Spatial { angular: add(&angular, &cross(&self.position, &linear)), linear }
    }
}

impl Frame {
    /// A frame at a place, without a turn.
    #[must_use]
    pub fn at(position: Vector) -> Self {
        Self { position, ..Self::identity() }
    }

    /// This frame after a turn about an axis through its own origin, given in
    /// its own directions. An axis without a direction turns nothing.
    #[must_use]
    pub fn turned(&self, axis: Vector, angle: f64) -> Self {
        let Some(axis) = unit(&axis) else { return *self };
        let turn = turn(&axis, &angle.sin(), &angle.cos());
        Self { rotation: product(&self.rotation, &turn), ..*self }
    }

    /// This frame moved along its own axes.
    #[must_use]
    pub fn moved(&self, by: Vector) -> Self {
        Self { position: self.point(&by), ..*self }
    }

    /// A frame whose turns about the fixed axes x, y and z follow each other in
    /// this order, as URDF files give them.
    #[must_use]
    pub fn from_angles(position: Vector, [roll, pitch, yaw]: Vector) -> Self {
        let axis = |k: usize| from_fn(|i| if i == k { 1.0 } else { 0.0 });
        Self::at(position).turned(axis(2), yaw).turned(axis(1), pitch).turned(axis(0), roll)
    }

    /// The orientation as a quaternion with the real part first, which is not
    /// negative.
    #[must_use]
    pub fn quaternion(&self) -> [f64; 4] {
        to_quaternion(&self.rotation)
    }

    /// A frame whose axis z has a direction. Coordinate axes are used where
    /// possible, so that many products vanish.
    pub(crate) fn along(axis: Vector) -> Matrix {
        let smallest = (0..3)
            .fold(0, |best, i| if axis[i].abs() < axis[best].abs() - 1e-12 { i } else { best });
        let helper = from_fn(|i| if i == smallest { 1.0 } else { 0.0 });
        let y = unit(&cross(&axis, &helper)).unwrap_or([0.0, 1.0, 0.0]);
        let x = cross(&y, &axis);
        transposed(&[x, y, axis])
    }

    pub(crate) fn is_finite(&self) -> bool {
        self.position.iter().chain(self.rotation.iter().flatten()).all(|x| x.is_finite())
    }

    pub(crate) fn lift<T: Scalar>(&self) -> Frame<T> {
        Frame { position: constant(self.position), rotation: self.rotation.map(constant) }
    }
}

/// A motion or a force: a rotational and a linear part.
///
/// As a motion, it is an angular velocity with the velocity of the origin of a
/// frame. As a force, it is a moment about this origin with a force.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spatial<T = f64> {
    /// Angular velocity or moment.
    pub angular: Vector<T>,
    /// Velocity or force.
    pub linear: Vector<T>,
}

impl<T: Scalar> Spatial<T> {
    pub(crate) fn zero() -> Self {
        Self { angular: zero(), linear: zero() }
    }

    pub(crate) fn plus(&self, other: &Self) -> Self {
        Self {
            angular: add(&self.angular, &other.angular),
            linear: add(&self.linear, &other.linear),
        }
    }

    pub(crate) fn minus(&self, other: &Self) -> Self {
        Self {
            angular: sub(&self.angular, &other.angular),
            linear: sub(&self.linear, &other.linear),
        }
    }

    /// The power of a force with a motion, or the reverse.
    #[must_use]
    pub fn power(&self, other: &Self) -> T {
        dot(&self.angular, &other.angular) + dot(&self.linear, &other.linear)
    }

    /// How a motion fixed in a body changes while the body moves with `self`.
    pub(crate) fn cross_motion(&self, m: &Self) -> Self {
        Self {
            angular: cross(&self.angular, &m.angular),
            linear: add(&cross(&self.angular, &m.linear), &cross(&self.linear, &m.angular)),
        }
    }

    /// How a force fixed in a body changes while the body moves with `self`.
    pub(crate) fn cross_force(&self, f: &Self) -> Self {
        Self {
            angular: add(&cross(&self.angular, &f.angular), &cross(&self.linear, &f.linear)),
            linear: cross(&self.angular, &f.linear),
        }
    }

    /// The velocity of a point, if this is the motion of a body.
    #[must_use]
    pub fn velocity_at(&self, p: &Vector<T>) -> Vector<T> {
        add(&self.linear, &cross(&self.angular, p))
    }

    /// The force of a pull at a point.
    pub(crate) fn pull(p: &Vector<T>, force: Vector<T>) -> Self {
        Self { angular: cross(p, &force), linear: force }
    }
}

impl Spatial {
    pub(crate) fn to_array(self) -> [f64; 6] {
        let ([a, b, c], [d, e, f]) = (self.angular, self.linear);
        [a, b, c, d, e, f]
    }

    pub(crate) fn from_array([a, b, c, d, e, f]: [f64; 6]) -> Self {
        Self { angular: [a, b, c], linear: [d, e, f] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: &[f64], b: &[f64]) {
        assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-14), "{a:?} and {b:?}");
    }

    #[test]
    fn turns_about_any_axis() {
        // A third of a turn about the diagonal carries x to y, y to z, z to x.
        let frame = Frame::identity().turned([1.0; 3], 2.0 * std::f64::consts::FRAC_PI_3);
        near(&frame.direction(&[1.0, 2.0, 3.0]), &[3.0, 1.0, 2.0]);
        assert_eq!(Frame::identity().turned([0.0; 3], 1.0), Frame::identity());
    }

    #[test]
    fn quaternions_and_matrices_agree() {
        let axis = unit(&[0.3, -0.5, 0.8]).unwrap();
        for step in 0..13 {
            let angle = 0.5 * f64::from(step);
            let frame = Frame::identity().turned(axis, angle);
            let (sin, cos) = (0.5 * angle).sin_cos();
            let mut q = [cos, sin * axis[0], sin * axis[1], sin * axis[2]];
            near(
                from_quaternion(&q.map(|x| 3.0 * x)).as_flattened(),
                frame.rotation.as_flattened(),
            );
            if cos < 0.0 {
                q = q.map(|x| -x);
            }
            near(&frame.quaternion(), &q);
        }
        let turn = Frame::identity().turned(axis, 0.7);
        near(&rotation_vector(&turn.rotation), &axis.map(|x| 0.7 * x));
        let (a, b) = (Frame::identity().turned([1.0, 0.0, 0.0], 0.4), turn);
        let both = quaternion_product(&a.quaternion(), &b.quaternion());
        near(&both, &a.then(&b).quaternion());
    }

    #[test]
    fn angles_follow_the_convention_of_urdf() {
        // Rz(yaw) Ry(pitch) Rx(roll), written out.
        let (r, p, y): (f64, f64, f64) = (0.2, -0.7, 1.9);
        let (sr, cr, sp, cp, sy, cy) = (r.sin(), r.cos(), p.sin(), p.cos(), y.sin(), y.cos());
        let expected = [
            [cy * cp, cy * sp * sr - sy * cr, cy * sp * cr + sy * sr],
            [sy * cp, sy * sp * sr + cy * cr, sy * sp * cr - cy * sr],
            [-sp, cp * sr, cp * cr],
        ];
        let frame = Frame::from_angles([1.0, 2.0, 3.0], [r, p, y]);
        near(frame.rotation.as_flattened(), expected.as_flattened());
        near(&frame.position, &[1.0, 2.0, 3.0]);
    }

    /// Power does not depend on the frame in which it is computed.
    #[test]
    fn motions_and_forces_are_dual() {
        let frame = Frame::from_angles([0.3, -1.2, 0.8], [0.4, 1.1, -0.6]);
        let motion = Spatial { angular: [0.2, 0.5, -0.9], linear: [1.4, -0.3, 0.6] };
        let force = Spatial { angular: [2.0, -1.0, 0.5], linear: [0.7, 3.0, -2.2] };
        let inside = frame.motion_inward(&motion).power(&force);
        let outside = motion.power(&frame.force_outward(&force));
        near(&[inside], &[outside]);
        // The velocity of a fixed point is the same vector in both.
        let p = [0.1, 0.2, 0.3];
        let outer = motion.velocity_at(&frame.point(&p));
        near(&frame.direction(&frame.motion_inward(&motion).velocity_at(&p)), &outer);
        near(frame.then(&frame.inverse()).rotation.as_flattened(), identity().as_flattened());
        near(&frame.then(&frame.inverse()).position, &[0.0; 3]);
        // d/dt (m . f) = 0 for things that move together.
        let still =
            motion.cross_motion(&motion).power(&force) + motion.power(&motion.cross_force(&force));
        near(&[still], &[0.0]);
    }

    #[test]
    fn frames_along_an_axis_are_right_handed() {
        for axis in [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.6, 0.0, 0.8]] {
            let m = Frame::along(axis);
            near(&column(&m, 2), &axis);
            near(&cross(&column(&m, 0), &column(&m, 1)), &axis);
        }
    }
}
