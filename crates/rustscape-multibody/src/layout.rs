//! A mechanism as a tree of simple motions.

use std::array::from_fn;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use crate::curve::Curve;
use crate::joint::{Law, Motion};
use crate::mass::{Inertia, MassProperties};
use crate::math::{Frame, Scalar, Spatial, Vector, constant, dot, from_quaternion, turn, unit};
use crate::mechanism::{Mechanism, invalid, part};
use crate::kept::Kept;
use crate::water::{Carried, carried};

/// One simple motion and everything that moves with it up to the next ones.
#[derive(Debug, Clone)]
pub(crate) struct Segment {
    /// The segment that carries it, or `None` for the ground.
    pub parent: Option<usize>,
    /// Where the motion starts, in the frame of the parent.
    before: Frame,
    pub motion: Motion,
    /// Mass properties in its own frame.
    pub mass: MassProperties,
    pub inertia: Inertia,
    pub joint: usize,
    /// Which motion of the joint it is.
    pub index: usize,
    pub law: Law,
    /// What it follows, for a motion along a curve.
    curve: Option<Arc<Curve>>,
    /// First position and first velocity.
    pub position: usize,
    pub velocity: usize,
}

/// Where a body is fixed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Seat {
    pub segment: Option<usize>,
    pub frame: Frame,
}

/// The tree without the names and the places of everything.
#[derive(Debug, Clone)]
pub(crate) struct Layout {
    /// Parents come before their children.
    pub segments: Vec<Segment>,
    /// For each body.
    pub seats: Vec<Seat>,
    /// For each joint its segments.
    pub joints: Vec<std::ops::Range<usize>>,
    pub positions: usize,
    pub velocities: usize,
    /// The added masses of bodies in water.
    pub carried: Kept<Carried>,
}

/// The order in which the joints lead away from the ground.
fn ordered(mechanism: &Mechanism) -> Result<Vec<usize>, Vec<Diagnostic>> {
    let mut found = Vec::new();
    let mut carrier: Vec<Option<usize>> = vec![None; mechanism.bodies.len()];
    for (index, joint) in mechanism.joints.iter().enumerate() {
        if let Some(first) = carrier[joint.child].replace(index) {
            let body = mechanism.called(joint.child);
            let text = format!("{body} is the child of two joints");
            found.push(
                Diagnostic::error("invalid-mechanism", text)
                    .at(&mechanism.joints[first].origin, "is one of them")
                    .at(&joint.origin, "is the other one")
                    .help("the second one closes a loop: use `close`, or `constraints` in a file"),
            );
        }
    }
    for (index, body) in mechanism.bodies.iter().enumerate().skip(1) {
        if carrier[index].is_none() {
            let text = format!("no joint leads to {}", mechanism.called(index));
            let help = "a body that moves freely needs a free joint to the ground";
            found.push(invalid(&text, &body.origin).help(help));
        }
    }
    if !found.is_empty() {
        return Err(found);
    }
    let mut children = vec![Vec::new(); mechanism.bodies.len()];
    for (index, joint) in mechanism.joints.iter().enumerate() {
        children[joint.parent].push(index);
    }
    let mut order = Vec::new();
    let mut pending = vec![0];
    while let Some(body) = pending.pop() {
        order.extend(&children[body]);
        pending.extend(children[body].iter().map(|joint| mechanism.joints[*joint].child));
    }
    if order.len() < mechanism.joints.len() {
        let lost = (0..mechanism.joints.len()).find(|joint| !order.contains(joint));
        let lost = &mechanism.joints[lost.unwrap_or(0)];
        let text = format!("the joints around `{}` form a circle without the ground", lost.name);
        return Err(vec![
            invalid(&text, &lost.origin)
                .help("close the loop with `close`, or under `constraints` in a file"),
        ]);
    }
    Ok(order)
}

fn is_coordinate_axis(axis: &Vector) -> bool {
    axis.iter().filter(|x| **x != 0.0).count() == 1
}

impl Layout {
    pub fn new(mechanism: &Mechanism) -> Result<Self, Vec<Diagnostic>> {
        let order = ordered(mechanism)?;
        // Numbers follow the order of the joints, segments that of the tree.
        let (mut positions, mut velocities) = (0, 0);
        let mut numbers = Vec::with_capacity(mechanism.joints.len());
        for own in &mechanism.joints {
            numbers.push((positions, velocities));
            for motion in own.joint.kind.motions() {
                let (more, faster) = motion.sizes();
                (positions, velocities) = (positions + more, velocities + faster);
            }
        }
        let ground = Seat { segment: None, frame: Frame::identity() };
        let mut layout = Self {
            segments: Vec::new(),
            seats: vec![ground; mechanism.bodies.len()],
            joints: vec![0..0; mechanism.joints.len()],
            positions,
            velocities,
            carried: Kept::new(),
        };
        for joint in order {
            let connection = &mechanism.joints[joint];
            let own = &connection.joint;
            let Seat { mut segment, frame } = layout.seats[connection.parent];
            let mut before = frame.then(&own.on_parent);
            let first = layout.segments.len();
            let mut motions = own.kind.motions();
            if motions.is_empty() && mechanism.gauges.iter().any(|gauge| gauge.joint == joint) {
                motions.push(Motion::Still);
            }
            let (mut position, mut velocity) = numbers[joint];
            for (index, motion) in motions.into_iter().enumerate() {
                let (motion, after) = aligned(motion, &mut before);
                let (positions, velocities) = motion.sizes();
                layout.segments.push(Segment {
                    parent: segment,
                    before,
                    motion,
                    mass: MassProperties::NONE,
                    inertia: MassProperties::NONE.about_origin(),
                    joint,
                    index,
                    law: own.laws.get(index).copied().unwrap_or_default(),
                    curve: own.curve.clone(),
                    position,
                    velocity,
                });
                (position, velocity) = (position + positions, velocity + velocities);
                segment = Some(layout.segments.len() - 1);
                before = after;
            }
            layout.joints[joint] = first..layout.segments.len();
            let frame = before.then(&own.on_child.inverse());
            layout.seats[connection.child] = Seat { segment, frame };
            if let Some(segment) = segment {
                let own = mechanism.bodies[connection.child].mass.placed(&frame);
                let segment = &mut layout.segments[segment];
                segment.mass = segment.mass.joined(&own);
            }
        }
        for segment in &mut layout.segments {
            segment.inertia = segment.mass.about_origin();
        }
        layout.carried = carried(mechanism, &layout).into();
        Ok(layout)
    }

    /// Which segments only pass on what they get.
    pub fn light(&self) -> Vec<bool> {
        let mut children = vec![0; self.segments.len()];
        self.segments.iter().filter_map(|own| own.parent).for_each(|own| children[own] += 1);
        let mut light: Vec<bool> = self
            .segments
            .iter()
            .zip(children)
            .map(|(own, k)| own.mass.is_none() && k < 2)
            .collect();
        self.carried.iter().for_each(|own| light[own.row] = false);
        light
    }

    /// The segments from the ground to one of them.
    pub fn path(&self, segment: Option<usize>) -> Vec<usize> {
        let up = std::iter::successors(segment, |s| self.segments[*s].parent);
        let mut path: Vec<usize> = up.collect();
        path.reverse();
        path
    }
}

/// Turns the frames such that the axis of a motion is a coordinate axis,
/// which makes most products vanish. Returns what follows the motion.
fn aligned(motion: Motion, before: &mut Frame) -> (Motion, Frame) {
    let (Motion::Turn(axis) | Motion::Slide(axis)) = motion else {
        return (motion, Frame::identity());
    };
    let axis = unit(&axis).unwrap_or([0.0, 0.0, 1.0]);
    let along = Frame { rotation: Frame::along(axis), ..Frame::identity() };
    let (axis, after) = if is_coordinate_axis(&axis) {
        (axis, Frame::identity())
    } else {
        *before = before.then(&along);
        ([0.0, 0.0, 1.0], along.inverse())
    };
    let motion =
        if let Motion::Turn(_) = motion { Motion::Turn(axis) } else { Motion::Slide(axis) };
    (motion, after)
}

impl Segment {
    fn values<const N: usize, T: Scalar>(list: &[T], first: usize) -> [T; N] {
        from_fn(|k| list[first + k].clone())
    }

    /// Its frame as the parent sees it.
    pub fn frame<T: Scalar>(&self, positions: &[T]) -> Frame<T> {
        let own = || positions[self.position].clone();
        let motion = match &self.motion {
            Motion::Turn(axis) => {
                let rotation = turn(axis, &own().sin(), &own().cos());
                Frame { rotation, ..Frame::identity() }
            }
            Motion::Slide(axis) => {
                Frame { position: axis.map(|x| T::from(x) * own()), ..Frame::identity() }
            }
            Motion::Track => {
                let position = self.on_curve(positions, 0);
                Frame { position, ..Frame::identity() }
            }
            Motion::Still => Frame::identity(),
            Motion::Ball => {
                let rotation = from_quaternion(&Self::values(positions, self.position));
                Frame { rotation, ..Frame::identity() }
            }
        };
        self.before.lift().then(&motion)
    }

    /// The place on its curve, or a derivative of it by the position.
    fn on_curve<T: Scalar>(&self, positions: &[T], order: usize) -> Vector<T> {
        let none = || constant([0.0; 3]);
        self.curve.as_ref().map_or_else(none, |own| own.at(&positions[self.position], order))
    }

    /// The acceleration that a motion has because its direction changes.
    pub fn bend<T: Scalar>(&self, positions: &[T], velocities: &[T]) -> Spatial<T> {
        if self.motion != Motion::Track {
            return Spatial::zero();
        }
        let speed = velocities[self.velocity].clone();
        let square = speed.clone() * speed;
        let linear = self.on_curve(positions, 2).map(|x| x * square.clone());
        Spatial { linear, ..Spatial::zero() }
    }

    /// Its motion relative to the parent, in its own frame.
    pub fn rate<T: Scalar>(&self, positions: &[T], velocities: &[T]) -> Spatial<T> {
        let along = |axis: &Vector| axis.map(|x| T::from(x) * velocities[self.velocity].clone());
        match &self.motion {
            Motion::Turn(axis) => Spatial { angular: along(axis), ..Spatial::zero() },
            Motion::Slide(axis) => Spatial { linear: along(axis), ..Spatial::zero() },
            Motion::Track => {
                let speed = &velocities[self.velocity];
                let linear = self.on_curve(positions, 1).map(|x| x * speed.clone());
                Spatial { linear, ..Spatial::zero() }
            }
            Motion::Still => Spatial::zero(),
            Motion::Ball => {
                Spatial { angular: Self::values(velocities, self.velocity), ..Spatial::zero() }
            }
        }
    }

    /// The torques or the force that a load exerts along the motion.
    pub fn along<T: Scalar>(&self, positions: &[T], force: &Spatial<T>) -> Vec<T> {
        match &self.motion {
            Motion::Turn(axis) => vec![dot(&constant(*axis), &force.angular)],
            Motion::Slide(axis) => vec![dot(&constant(*axis), &force.linear)],
            Motion::Track => vec![dot(&self.on_curve(positions, 1), &force.linear)],
            Motion::Still => Vec::new(),
            Motion::Ball => force.angular.to_vec(),
        }
    }

    /// The motions of unit velocities.
    pub fn columns(&self, positions: &[f64]) -> Vec<Spatial> {
        let turn = |axis| Spatial { angular: axis, ..Spatial::zero() };
        match self.motion {
            Motion::Turn(axis) => vec![turn(axis)],
            Motion::Slide(axis) => vec![Spatial { linear: axis, ..Spatial::zero() }],
            Motion::Track => {
                vec![Spatial { linear: self.on_curve(positions, 1), ..Spatial::zero() }]
            }
            Motion::Still => Vec::new(),
            Motion::Ball => crate::math::identity().map(turn).to_vec(),
        }
    }

    pub fn velocities(&self) -> std::ops::Range<usize> {
        part(self.velocity, self.motion.sizes().1)
    }

    pub fn positions(&self) -> std::ops::Range<usize> {
        part(self.position, self.motion.sizes().0)
    }
}
