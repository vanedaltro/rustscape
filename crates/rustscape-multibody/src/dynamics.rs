//! Motions and forces in a tree of segments.

use crate::layout::Layout;
use crate::math::{Frame, Scalar, Spatial, Vector, constant, dot, from_quaternion};

/// Something that a walk through the tree computes for each segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Quantity {
    Velocity,
    Acceleration,
    Load,
}

/// Lets an algorithm give a name to an intermediate result, so that large
/// expressions do not grow with the length of a chain.
pub(crate) trait Naming<T: Scalar> {
    fn spatial(&mut self, segment: usize, what: Quantity, value: Spatial<T>) -> Spatial<T>;
    /// Where a segment is, seen from the ground.
    fn pose(&mut self, segment: usize, value: Frame<T>) -> Frame<T>;
    /// How it moves, along the axes of the ground.
    fn motion(&mut self, segment: usize, value: Spatial<T>) -> Spatial<T>;
    /// Something about a point of a contact.
    fn contact(&mut self, contact: usize, point: usize, what: &str, value: T) -> T;
    /// The force or torque in a section of a beam.
    fn section(&mut self, _joint: usize, _what: &'static str, value: T) -> T {
        value
    }
    /// Makes a result cheap to use many times, without a name.
    fn keep(&mut self, value: T) -> T {
        value
    }
}

/// For plain numbers there is nothing to name.
pub(crate) struct Unnamed;

impl Naming<f64> for Unnamed {
    fn spatial(&mut self, _: usize, _: Quantity, value: Spatial) -> Spatial {
        value
    }
    fn pose(&mut self, _: usize, value: Frame) -> Frame {
        value
    }
    fn motion(&mut self, _: usize, value: Spatial) -> Spatial {
        value
    }
    fn contact(&mut self, _: usize, _: usize, _: &str, value: f64) -> f64 {
        value
    }
}

/// The frame of each segment as its parent sees it.
pub(crate) fn frames<T: Scalar>(layout: &Layout, positions: &[T]) -> Vec<Frame<T>> {
    layout.segments.iter().map(|segment| segment.frame(positions)).collect()
}

/// The frame of each segment as the ground sees it.
pub(crate) fn poses(layout: &Layout, frames: &[Frame]) -> Vec<Frame> {
    let mut poses: Vec<Frame> = Vec::with_capacity(frames.len());
    for (segment, frame) in layout.segments.iter().zip(frames) {
        poses.push(segment.parent.map_or(*frame, |parent| poses[parent].then(frame)));
    }
    poses
}

/// The velocity of each segment in its own frame.
pub(crate) fn velocities<T: Scalar>(
    layout: &Layout,
    frames: &[Frame<T>],
    (positions, rates): (&[T], &[T]),
    naming: &mut impl Naming<T>,
) -> Vec<Spatial<T>> {
    let mut found: Vec<Spatial<T>> = Vec::with_capacity(frames.len());
    for (index, (segment, frame)) in layout.segments.iter().zip(frames).enumerate() {
        let own = segment.rate(positions, rates);
        let value = match segment.parent {
            Some(parent) => frame.motion_inward(&found[parent]).plus(&own),
            None => own,
        };
        found.push(naming.spatial(index, Quantity::Velocity, value));
    }
    found
}

/// Accelerations of the segments less that of free fall, from the
/// accelerations of the motions.
pub(crate) fn accelerations<T: Scalar>(
    layout: &Layout,
    frames: &[Frame<T>],
    velocities: &[Spatial<T>],
    (positions, rates, changes): (&[T], &[T], &[T]),
    gravity: &Vector,
    naming: &mut impl Naming<T>,
) -> Vec<Spatial<T>> {
    let ground = Spatial { linear: constant(gravity.map(|x| -x)), ..Spatial::zero() };
    let mut found: Vec<Spatial<T>> = Vec::with_capacity(frames.len());
    for (index, (segment, frame)) in layout.segments.iter().zip(frames).enumerate() {
        let carried = frame.motion_inward(segment.parent.map_or(&ground, |p| &found[p]));
        let bent = velocities[index].cross_motion(&segment.rate(positions, rates));
        let bent = bent.plus(&segment.bend(positions, rates));
        let value = carried.plus(&segment.rate(positions, changes)).plus(&bent);
        found.push(naming.spatial(index, Quantity::Acceleration, value));
    }
    found
}

/// The force that each segment gets through its motion so that it moves as
/// given, although forces from `outside` act on it. All in its own frame.
pub(crate) fn loads<T: Scalar>(
    layout: &Layout,
    frames: &[Frame<T>],
    velocities: &[Spatial<T>],
    accelerations: &[Spatial<T>],
    outside: &[Spatial<T>],
    naming: &mut impl Naming<T>,
) -> Vec<Spatial<T>> {
    let count = layout.segments.len();
    let mut found = vec![Spatial::zero(); count];
    let mut passed = vec![Spatial::<T>::zero(); count];
    for index in (0..count).rev() {
        let segment = &layout.segments[index];
        let momentum = layout.momentum(index, velocities);
        let own = layout.momentum(index, accelerations);
        let own = own.plus(&velocities[index].cross_force(&momentum));
        let total = own.minus(&outside[index]).plus(&passed[index]);
        found[index] = naming.spatial(index, Quantity::Load, total);
        if let Some(parent) = segment.parent {
            passed[parent] = passed[parent].plus(&frames[index].force_outward(&found[index]));
        }
    }
    found
}

/// The efforts along the motions for given accelerations, by the recursive
/// method of Newton and Euler.
pub(crate) fn inverse(
    layout: &Layout,
    gravity: &Vector,
    positions: &[f64],
    rates: &[f64],
    changes: &[f64],
    outside: &[Spatial],
) -> Vec<f64> {
    let frames = frames(layout, positions);
    let speeds = velocities(layout, &frames, (positions, rates), &mut Unnamed);
    let states = (positions, rates, changes);
    let changes = accelerations(layout, &frames, &speeds, states, gravity, &mut Unnamed);
    let loads = loads(layout, &frames, &speeds, &changes, outside, &mut Unnamed);
    let mut efforts = vec![0.0; layout.velocities];
    for (segment, load) in layout.segments.iter().zip(&loads) {
        for (place, own) in segment.velocities().zip(segment.along(positions, load)) {
            efforts[place] = own;
        }
    }
    efforts
}

/// A motion has no inertia, so that a force would accelerate it without limit.
#[derive(Debug)]
pub(crate) struct Weightless(pub usize);

type Six = [f64; 6];

fn inner(a: &Six, b: &Six) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// What the articulated-body algorithm keeps for each segment.
struct Articulated {
    /// Bias acceleration.
    bias: Spatial,
    /// For each velocity, the force for a unit acceleration.
    forces: Vec<Six>,
    /// Inverse of the inertia along the motions.
    inverse: Vec<Vec<f64>>,
    /// Efforts that are left for accelerating.
    rest: Vec<f64>,
}

/// The accelerations along the motions for given efforts, by the
/// articulated-body algorithm. Its cost grows linearly with the number of
/// segments.
pub(crate) fn forward(
    layout: &Layout,
    gravity: &Vector,
    positions: &[f64],
    rates: &[f64],
    efforts: &[f64],
    outside: &[Spatial],
) -> Result<Vec<f64>, Weightless> {
    if layout.is_coupled() {
        return forward_whole(layout, gravity, (positions, rates), efforts, outside);
    }
    let count = layout.segments.len();
    let frames = frames(layout, positions);
    let speeds = velocities(layout, &frames, (positions, rates), &mut Unnamed);
    let mut inertias: Vec<[Six; 6]> = layout.segments.iter().map(|s| s.inertia.matrix()).collect();
    for own in &layout.carried {
        let entries = inertias[own.row].iter_mut().flatten();
        entries.zip(own.matrix().iter().flatten()).for_each(|(sum, x)| *sum += x);
    }
    let mut forces: Vec<Spatial> = (0..count)
        .map(|k| {
            let momentum = layout.momentum(k, &speeds);
            speeds[k].cross_force(&momentum).minus(&outside[k])
        })
        .collect();
    let mut kept: Vec<Articulated> = Vec::with_capacity(count);
    for index in (0..count).rev() {
        let segment = &layout.segments[index];
        let columns: Vec<Six> =
            segment.columns(positions).into_iter().map(Spatial::to_array).collect();
        let inertia = inertias[index];
        let force = forces[index].to_array();
        let unit: Vec<Six> =
            columns.iter().map(|s| std::array::from_fn(|i| inner(&inertia[i], s))).collect();
        let along: Vec<Vec<f64>> =
            columns.iter().map(|s| unit.iter().map(|u| inner(s, u)).collect()).collect();
        let size = inertia.iter().enumerate().fold(0.0_f64, |most, (i, row)| most.max(row[i]));
        let inverse = inverted(&along, 1e-13 * size).ok_or(Weightless(index))?;
        let rest: Vec<f64> = segment
            .velocities()
            .zip(&columns)
            .map(|(k, s)| efforts[k] - inner(s, &force))
            .collect();
        let bias = speeds[index].cross_motion(&segment.rate(positions, rates));
        let bias = bias.plus(&segment.bend(positions, rates));
        if let Some(parent) = segment.parent {
            // What is left of the inertia once the motion gives way.
            let mut left = inertia;
            for (row, own) in unit.iter().zip(&inverse) {
                for (column, factor) in unit.iter().zip(own) {
                    for i in 0..6 {
                        for k in 0..6 {
                            left[i][k] -= row[i] * factor * column[k];
                        }
                    }
                }
            }
            let answer: Vec<f64> = inverse.iter().map(|row| weighted(row, &rest)).collect();
            let bias = bias.to_array();
            let total: Six = std::array::from_fn(|i| {
                let yielding: f64 = unit.iter().zip(&answer).map(|(u, a)| u[i] * a).sum();
                force[i] + inner(&left[i], &bias) + yielding
            });
            let total = frames[index].force_outward(&Spatial::from_array(total));
            forces[parent] = forces[parent].plus(&total);
            carry(&mut inertias[parent], &left, &frames[index]);
        }
        kept.push(Articulated { bias, forces: unit, inverse, rest });
    }
    kept.reverse();
    let ground = Spatial { linear: gravity.map(|x| -x), ..Spatial::zero() };
    let mut found = vec![0.0; layout.velocities];
    let mut moved: Vec<Spatial> = Vec::with_capacity(count);
    for (index, own) in kept.iter().enumerate() {
        let segment = &layout.segments[index];
        let carried = frames[index].motion_inward(segment.parent.map_or(&ground, |p| &moved[p]));
        let carried = carried.plus(&own.bias);
        let array = carried.to_array();
        let rest: Vec<f64> =
            own.rest.iter().zip(&own.forces).map(|(rest, u)| rest - inner(u, &array)).collect();
        for (k, row) in segment.velocities().zip(&own.inverse) {
            found[k] = weighted(row, &rest);
        }
        moved.push(carried.plus(&segment.rate(positions, &found)));
    }
    Ok(found)
}

/// The same from the mass matrix of the whole mechanism, column by column. Water
/// between bodies couples branches of the tree, which the walk above cannot
/// follow.
#[inline(never)]
fn forward_whole(
    layout: &Layout,
    gravity: &Vector,
    (positions, rates): (&[f64], &[f64]),
    efforts: &[f64],
    outside: &[Spatial],
) -> Result<Vec<f64>, Weightless> {
    let count = layout.velocities;
    let still = vec![0.0; count];
    let bias = inverse(layout, gravity, positions, rates, &still, outside);
    let none = vec![Spatial::zero(); layout.segments.len()];
    // The matrix is symmetric, so its columns are its rows.
    let mut matrix: Vec<Vec<f64>> = (0..count)
        .map(|k| {
            let mut unit = still.clone();
            unit[k] = 1.0;
            inverse(layout, &[0.0; 3], positions, &still, &unit, &none)
        })
        .collect();
    let sizes: Vec<f64> = (0..count).map(|k| matrix[k][k]).collect();
    let mut found: Vec<f64> = efforts.iter().zip(&bias).map(|(own, bias)| own - bias).collect();
    for k in 0..count {
        let row = matrix[k].clone();
        if !(row[k] > 1e-13 * sizes[k] && row[k].is_finite()) {
            let own = layout.segments.iter().position(|own| own.velocities().contains(&k));
            return Err(Weightless(own.unwrap_or_default()));
        }
        for i in k + 1..count {
            let factor = matrix[i][k] / row[k];
            matrix[i].iter_mut().zip(&row).skip(k).for_each(|(a, b)| *a -= factor * b);
            found[i] -= factor * found[k];
        }
    }
    for k in (0..count).rev() {
        let sum = weighted(&matrix[k][k + 1..], &found[k + 1..]);
        found[k] = (found[k] - sum) / matrix[k][k];
    }
    Ok(found)
}

fn weighted(row: &[f64], values: &[f64]) -> f64 {
    row.iter().zip(values).map(|(a, b)| a * b).sum()
}

/// The inverse of a symmetric matrix with up to three rows, or `None` if it is
/// not clearly positive.
fn inverted(m: &[Vec<f64>], least: f64) -> Option<Vec<Vec<f64>>> {
    let good = |x: f64| x > least && x.is_finite();
    if m.is_empty() {
        return Some(Vec::new());
    }
    if m.len() == 1 {
        return good(m[0][0]).then(|| vec![vec![m[0][0].recip()]]);
    }
    let rows: [Vector; 3] = std::array::from_fn(|i| std::array::from_fn(|k| m[i][k]));
    let minors: [Vector; 3] =
        std::array::from_fn(|i| crate::math::cross(&rows[(i + 1) % 3], &rows[(i + 2) % 3]));
    let whole = dot(&rows[0], &minors[0]);
    let largest = rows.iter().enumerate().fold(0.0_f64, |most, (i, row)| most.max(row[i]));
    // The smallest eigenvalue is at least the determinant over the square of
    // the largest entry of the diagonal, up to a small factor.
    let regular = good(largest) && whole > 1e-13 * largest.powi(3);
    regular.then(|| minors.iter().map(|row| row.iter().map(|x| x / whole).collect()).collect())
}

/// Adds the inertia of a segment to that of its parent.
fn carry(sum: &mut [Six; 6], own: &[Six; 6], frame: &Frame) {
    // Column by column: a unit motion of the parent, its force on the child.
    for k in 0..6 {
        let mut unit = [0.0; 6];
        unit[k] = 1.0;
        let motion = frame.motion_inward(&Spatial::from_array(unit)).to_array();
        let force = std::array::from_fn(|i| inner(&own[i], &motion));
        let force = frame.force_outward(&Spatial::from_array(force)).to_array();
        for (row, part) in sum.iter_mut().zip(force) {
            row[k] += part;
        }
    }
}

/// Kinetic energy, also of the water that bodies carry, and potential energy in
/// the field of gravity, which is zero for a mass at the origin of the ground.
pub(crate) fn energy(
    layout: &Layout,
    gravity: &Vector,
    positions: &[f64],
    rates: &[f64],
) -> (f64, f64) {
    let frames = frames(layout, positions);
    let speeds = velocities(layout, &frames, (positions, rates), &mut Unnamed);
    let poses = poses(layout, &frames);
    let (mut kinetic, mut potential) = (0.0, 0.0);
    for ((segment, speed), pose) in layout.segments.iter().zip(&speeds).zip(&poses) {
        kinetic += 0.5 * speed.power(&segment.inertia.times(speed));
        potential -= segment.mass.mass * dot(gravity, &pose.point(&segment.mass.centre));
    }
    for (index, speed) in speeds.iter().enumerate() {
        kinetic += layout.water(index, &speeds).map_or(0.0, |water| 0.5 * speed.power(&water));
    }
    (kinetic, potential)
}

/// Momentum along the axes of the ground, and angular momentum about its
/// origin.
pub(crate) fn momentum(layout: &Layout, positions: &[f64], rates: &[f64]) -> Spatial {
    let frames = frames(layout, positions);
    let speeds = velocities(layout, &frames, (positions, rates), &mut Unnamed);
    let poses = poses(layout, &frames);
    poses.iter().enumerate().fold(Spatial::zero(), |sum, (index, pose)| {
        sum.plus(&pose.force_outward(&layout.momentum(index, &speeds)))
    })
}

/// The torque of a spring that pulls the axes of a ball together, along the
/// axes of the child: the stiffness times the sine of the angle.
pub(crate) fn ball_spring<T: Scalar>(q: &[T; 4], stiffness: f64) -> Vector<T> {
    let square = q.iter().fold(T::from(0.0), |sum, x| sum + x.clone() * x.clone());
    let factor = T::from(-2.0 * stiffness) * q[0].clone() / square;
    std::array::from_fn(|k| factor.clone() * q[k + 1].clone())
}

/// The axis z of the parent as the child of a ball sees it, in line with the
/// sides of the cone that limits it.
pub(crate) fn ball_axis<T: Scalar>(q: &[T; 4]) -> Vector<T> {
    from_quaternion(q)[2].clone()
}
