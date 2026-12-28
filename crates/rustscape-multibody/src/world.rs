//! What acts on the segments from outside and in the joints, seen from the
//! ground.

use crate::contact::{Meeting, Way, meetings, moving_with, near_hull, push};
use crate::convex::{Act, Pair};
use crate::dynamics::{Naming, ball_axis, ball_spring};
use crate::elastic::{Elastic, Shifted};
use crate::joint::{Law, Motion};
use crate::layout::{Layout, Seat, Segment};
use crate::math::{
    Frame, Scalar, Spatial, Vector, add, cross, dot, scale, sub, times, times_transposed, unit,
    zero,
};
use crate::mechanism::{Mechanism, PortKind, Touch};
use crate::water::wet_segments;

/// Speeds that separate standing from moving in joints with dry friction, for
/// turns in rad/s and for shifts in m/s.
const CREEP: (f64, f64) = (1e-3, 1e-4);

/// Where a segment is and how it moves, along the axes of the ground.
#[derive(Debug, Clone)]
pub(crate) struct Moving<T> {
    pub pose: Frame<T>,
    /// Angular velocity, and velocity of the origin.
    pub speed: Spatial<T>,
}

impl<T: Scalar> Moving<T> {
    /// What stands still.
    fn ground() -> Self {
        Self { pose: Frame::identity(), speed: Spatial::zero() }
    }

    /// The velocity of a place.
    pub fn at(&self, place: &Vector<T>) -> Vector<T> {
        let Spatial { angular, linear } = &self.speed;
        moving_with(&self.pose.position, (angular, linear), place)
    }

    /// A force at a place as the segment itself sees it.
    pub fn load(&self, place: &Vector<T>, force: &Vector<T>) -> Spatial<T> {
        let arm = sub(place, &self.pose.position);
        Spatial {
            angular: times_transposed(&self.pose.rotation, &cross(&arm, force)),
            linear: times_transposed(&self.pose.rotation, force),
        }
    }
}

/// All segments of which a mechanism needs the place, and those before them.
pub(crate) fn needed(mechanism: &Mechanism, layout: &Layout) -> Vec<bool> {
    let mut found = vec![false; layout.segments.len()];
    for segment in wet_segments(mechanism, layout) {
        layout.path(Some(segment)).into_iter().for_each(|k| found[k] = true);
    }
    let mut need = |body: usize| {
        layout.path(layout.seats[body].segment).into_iter().for_each(|k| found[k] = true);
    };
    mechanism.touches.iter().flat_map(|touch| touch.bodies).for_each(&mut need);
    mechanism.probes.iter().map(|probe| probe.body).for_each(&mut need);
    for port in &mechanism.ports {
        match &port.kind {
            PortKind::Push { body, .. } => need(*body),
            PortKind::Line { ends } => ends.iter().for_each(|(body, _)| need(*body)),
            PortKind::Joint { .. } | PortKind::Spin { .. } => {}
        }
    }
    found
}

/// Places and velocities of the segments that are needed.
pub(crate) fn moving<T: Scalar>(
    layout: &Layout,
    frames: &[Frame<T>],
    speeds: &[Spatial<T>],
    needed: &[bool],
    naming: &mut impl Naming<T>,
) -> Vec<Option<Moving<T>>> {
    let mut found: Vec<Option<Moving<T>>> = Vec::with_capacity(frames.len());
    for (index, segment) in layout.segments.iter().enumerate() {
        if !needed[index] {
            found.push(None);
            continue;
        }
        let frame = &frames[index];
        let outer = segment.parent.and_then(|parent| found[parent].as_ref());
        let pose = outer.map_or_else(|| frame.clone(), |outer| outer.pose.then(frame));
        let pose = naming.pose(index, pose);
        let own = &speeds[index];
        let speed = Spatial {
            angular: times(&pose.rotation, &own.angular),
            linear: times(&pose.rotation, &own.linear),
        };
        let speed = naming.motion(index, speed);
        found.push(Some(Moving { pose, speed }));
    }
    found
}

/// The motion of what a body is fixed to.
pub(crate) fn carrier<T: Scalar>(moving: &[Option<Moving<T>>], seat: &Seat) -> Moving<T> {
    let own = seat.segment.and_then(|segment| moving[segment].clone());
    own.unwrap_or_else(Moving::ground)
}

/// A point of a body in the frame of the ground.
fn place<T: Scalar>(carrier: &Moving<T>, seat: &Seat, point: &Vector) -> Vector<T> {
    carrier.pose.point(&crate::math::constant(seat.frame.point(point)))
}

/// Place and velocity of a point of a body.
pub(crate) fn observed<T: Scalar>(
    moving: &[Option<Moving<T>>],
    seat: &Seat,
    point: &Vector,
) -> (Vector<T>, Vector<T>) {
    let carrier = carrier(moving, seat);
    let place = place(&carrier, seat, point);
    let speed = carrier.at(&place);
    (place, speed)
}

/// The acceleration of a point of a segment, along the axes of the ground,
/// from the velocities and accelerations of all segments.
pub(crate) fn accelerated<T: Scalar>(
    moving: &[Option<Moving<T>>],
    (speeds, changes): (&[Spatial<T>], &[Spatial<T>]),
    segment: Option<usize>,
    point: &Vector,
    gravity: &Vector,
) -> Vector<T> {
    let Some((segment, own)) = segment.and_then(|k| Some((k, moving[k].as_ref()?))) else {
        return zero();
    };
    let point = crate::math::constant(*point);
    let (speed, change) = (&speeds[segment], &changes[segment]);
    let turning = cross(&speed.angular, &speed.velocity_at(&point));
    // The accelerations of segments leave out that of free fall.
    let whole = times(&own.pose.rotation, &add(&change.velocity_at(&point), &turning));
    add(&whole, &crate::math::constant(*gravity))
}

/// Forces on segments, each in the frame of the segment.
pub(crate) type Loads<T> = Vec<(usize, Spatial<T>)>;

/// The forces of a contact.
pub(crate) fn touch<T: Scalar>(
    index: usize,
    touch: &Touch,
    layout: &Layout,
    moving: &[Option<Moving<T>>],
    naming: &mut impl Naming<T>,
) -> Loads<T> {
    let seats = touch.bodies.map(|body| layout.seats[body]);
    let carriers = [0, 1].map(|k| carrier(moving, &seats[k]));
    let frames =
        [0, 1].map(|k| carriers[k].pose.then(&seats[k].frame.then(&touch.solids[k].frame).lift()));
    let found = match &touch.way {
        Some(Way::Pair(pair, turned)) => {
            let bodies = (seats, carriers, frames);
            return together(index, (touch, pair, *turned), bodies, naming);
        }
        Some(Way::Ball(hull, radius, first)) => {
            let own = usize::from(!first);
            let order = [&frames[own], &frames[1 - own]];
            vec![near_hull((hull, *radius, *first), order, &mut |x| naming.keep(x))]
        }
        Some(Way::Points(shapes, _)) => {
            meetings(&shapes[0], &frames[0], &shapes[1], &frames[1]).unwrap_or_default()
        }
        None => Vec::new(),
    };
    let mut loads = Vec::new();
    for (point, Meeting { gap, normal, place }) in found.into_iter().enumerate() {
        let gap = naming.contact(index, point, "gap", gap);
        let speed = sub(&carriers[1].at(&place), &carriers[0].at(&place));
        let opening = dot(&speed, &normal);
        let pushing = naming.contact(index, point, "push", touch.contact.push(&gap, &opening));
        let mut force = scale(&normal, &pushing);
        if touch.contact.static_friction > 0.0 {
            let sliding = sub(&speed, &scale(&normal, &opening));
            let factor = touch.contact.rub(&pushing, &sliding);
            let mut rubbing = scale(&sliding, &factor);
            for (part, name) in rubbing.iter_mut().zip(["rub_x", "rub_y", "rub_z"]) {
                *part = naming.contact(index, point, name, part.clone());
            }
            force = add(&force, &rubbing);
        }
        if let Some(segment) = seats[1].segment {
            loads.push((segment, carriers[1].load(&place, &force)));
        }
        if let Some(segment) = seats[0].segment {
            loads.push((segment, carriers[0].load(&place, &force.map(|x| -x))));
        }
    }
    loads
}

/// The forces of a contact between two solids of any form.
fn together<T: Scalar>(
    index: usize,
    (touch, pair, turned): (&Touch, &Pair, bool),
    (mut seats, mut carriers, mut frames): ([Seat; 2], [Moving<T>; 2], [Frame<T>; 2]),
    naming: &mut impl Naming<T>,
) -> Loads<T> {
    if turned {
        seats.reverse();
        carriers.reverse();
        frames.reverse();
    }
    let mut name = |what: &str, axis: usize, value: T| {
        naming.contact(index, 0, &format!("{what}{}", ["x", "y", "z"][axis]), value)
    };
    let mut three = |what: &str, value: Vector<T>| {
        let mut axis = 0;
        value.map(|own| {
            axis += 1;
            name(what, axis - 1, own)
        })
    };
    let seen = frames[0].inverse().then(&frames[1]);
    let mut row = 0;
    let seen = Frame {
        position: three("#p", seen.position),
        rotation: seen.rotation.map(|own| {
            row += 1;
            three(["#rx", "#ry", "#rz"][row - 1], own)
        }),
    };
    let origin = &frames[0].position;
    let [own, other] = [0, 1].map(|k| (&carriers[k].speed.angular, carriers[k].at(origin)));
    let speed = Spatial {
        angular: times_transposed(&frames[0].rotation, &sub(other.0, own.0)),
        linear: times_transposed(&frames[0].rotation, &sub(&other.1, &own.1)),
    };
    let speed = Spatial { angular: three("#w", speed.angular), linear: three("#v", speed.linear) };
    let act = pair.act(&seen, &speed, &touch.contact, &mut |x| naming.keep(x));
    // Its name makes the cause of an event readable.
    let gap = naming.contact(index, 0, "gap", act.gap);
    let act = Act { gap, ..act }.when_touching(&mut |x| naming.keep(x));
    naming.contact(index, 0, "push", act.push);
    if touch.contact.static_friction > 0.0 {
        // The result is the friction on the second body of the contact.
        let sense = T::from(if turned { -1.0 } else { 1.0 });
        let rub = scale(&frames[0].direction(&act.rub), &sense);
        for (value, axis) in rub.into_iter().zip(["rub_x", "rub_y", "rub_z"]) {
            naming.contact(index, 0, axis, value);
        }
    }
    let mut part = |letter: &str, value: Vector<T>| {
        let mut letters = ["x", "y", "z"].iter();
        value.map(|own| {
            let axis = letters.next().unwrap_or(&"");
            naming.contact(index, 0, &format!("#{letter}{axis}"), own)
        })
    };
    // On the second solid, about the origin of the first.
    let force = frames[0].direction(&part("f", act.load.linear));
    let moment = frames[0].direction(&part("t", act.load.angular));
    let mut loads = Vec::new();
    for (k, sense) in [(1, 1.0), (0, -1.0)] {
        let Some(segment) = seats[k].segment else { continue };
        let pose = &carriers[k].pose;
        let moment = add(&moment, &cross(&sub(origin, &pose.position), &force));
        let own = Spatial {
            angular: times_transposed(&pose.rotation, &moment),
            linear: times_transposed(&pose.rotation, &force),
        };
        let sense = T::from(sense);
        loads.push((
            segment,
            Spatial { angular: scale(&own.angular, &sense), linear: scale(&own.linear, &sense) },
        ));
    }
    loads
}

/// How a port sees the mechanism.
pub(crate) struct Access<T> {
    /// The velocity at the port.
    pub speed: T,
    /// Forces on segments for a unit effort.
    pub loads: Loads<T>,
    /// The velocity on whose motion the effort acts directly.
    pub effort: Option<usize>,
}

/// The velocity at a port and what an effort does there.
pub(crate) fn access<T: Scalar>(
    kind: &PortKind,
    layout: &Layout,
    rates: &[T],
    speeds: &[Spatial<T>],
    moving: &[Option<Moving<T>>],
) -> Access<T> {
    let mut loads = Vec::new();
    let mut effort = None;
    let speed = match kind {
        PortKind::Joint { joint, motion } => {
            let segment = &layout.segments[layout.joints[*joint].start + motion];
            effort = Some(segment.velocity);
            rates[segment.velocity].clone()
        }
        PortKind::Spin { body, axis } => {
            let seat = &layout.seats[*body];
            let axis = seat.frame.direction(&unit(axis).unwrap_or_default());
            let axis = crate::math::constant(axis);
            seat.segment.map_or(T::from(0.0), |segment| {
                loads.push((segment, Spatial { angular: axis.clone(), ..Spatial::zero() }));
                dot(&axis, &speeds[segment].angular)
            })
        }
        PortKind::Push { body, point, direction } => {
            let seat = &layout.seats[*body];
            let direction = crate::math::constant(unit(direction).unwrap_or_default());
            let carrier = carrier(moving, seat);
            let place = place(&carrier, seat, point);
            if let Some(segment) = seat.segment {
                loads.push((segment, carrier.load(&place, &direction)));
            }
            dot(&direction, &carrier.at(&place))
        }
        PortKind::Line { ends } => {
            let seats = ends.map(|(body, _)| layout.seats[body]);
            let carriers = [0, 1].map(|k| carrier(moving, &seats[k]));
            let places = [0, 1].map(|k| place(&carriers[k], &seats[k], &ends[k].1));
            let (direction, _) = crate::loops::between(&places[0], &places[1]);
            for (k, sign) in [(0, -1.0), (1, 1.0)] {
                if let Some(segment) = seats[k].segment {
                    let force = scale(&direction, &T::from(sign));
                    loads.push((segment, carriers[k].load(&places[k], &force)));
                }
            }
            dot(&direction, &sub(&carriers[1].at(&places[1]), &carriers[0].at(&places[0])))
        }
    };
    Access { speed, loads, effort }
}

/// What spring, damping, friction and limits exert along the motions of a
/// segment.
fn effort<T: Scalar>(segment: &Segment, positions: &[T], rates: &[T]) -> Vec<T> {
    let law = &segment.law;
    if segment.motion == Motion::Still {
        return Vec::new();
    }
    if segment.motion == Motion::Ball {
        return ball(segment, law, positions, rates).to_vec();
    }
    let (position, rate) = (&positions[segment.position], &rates[segment.velocity]);
    let creep = if matches!(segment.motion, Motion::Turn(_)) { CREEP.0 } else { CREEP.1 };
    let mut sum = T::from(0.0);
    if law.stiffness > 0.0 {
        sum = sum - T::from(law.stiffness) * (position.clone() - T::from(law.rest));
    }
    sum = sum - resistance(law, rate, &(rate.clone() * rate.clone()), creep);
    if let Some(limits) = &law.limits {
        let (s, b) = (limits.stiffness, limits.braking);
        if limits.lower.is_finite() {
            let gap = position.clone() - T::from(limits.lower);
            sum = sum + push(s, b, &gap, rate);
        }
        if limits.upper.is_finite() {
            let gap = T::from(limits.upper) - position.clone();
            sum = sum - push(s, b, &gap, &-rate.clone());
        }
    }
    vec![sum]
}

/// Damping and dry friction of a part of a velocity. The square of the whole
/// velocity decides about the friction.
fn resistance<T: Scalar>(law: &Law, part: &T, square: &T, creep: f64) -> T {
    let mut sum = T::from(law.damping) * part.clone();
    if law.friction > 0.0 {
        let root = (square.clone() + T::from(creep * creep)).sqrt();
        sum = sum + T::from(law.friction) * part.clone() / root;
    }
    sum
}

fn ball<T: Scalar>(segment: &Segment, law: &Law, positions: &[T], rates: &[T]) -> Vector<T> {
    let q: [T; 4] = std::array::from_fn(|k| positions[segment.position + k].clone());
    let rate: Vector<T> = std::array::from_fn(|k| rates[segment.velocity + k].clone());
    let mut sum = zero();
    if law.stiffness > 0.0 {
        sum = ball_spring(&q, law.stiffness);
    }
    if law.friction > 0.0 || law.damping > 0.0 {
        let square = dot(&rate, &rate);
        let own: Vector<T> = std::array::from_fn(|k| resistance(law, &rate[k], &square, CREEP.0));
        sum = sub(&sum, &own);
    }
    if let Some(limits) = law.limits.filter(|limits| limits.upper < std::f64::consts::PI) {
        // The torque turns the axis of the child back to that of the parent.
        let outer = ball_axis(&q);
        let own = [T::from(0.0), T::from(0.0), T::from(1.0)];
        let across = cross(&own, &outer);
        let sine = (dot(&across, &across) + T::from(1e-24)).sqrt();
        let axis = scale(&across, &(T::from(1.0) / sine.clone()));
        let angle = sine.atan2(outer[2].clone());
        let closing = dot(&axis, &rate);
        let gap = T::from(limits.upper) - angle;
        let force = push(limits.stiffness, limits.braking, &gap, &closing);
        sum = add(&sum, &scale(&axis, &force));
    }
    sum
}

/// Place, turn and their rates in a section of a beam.
struct Bending<T> {
    place: Vector<T>,
    turn: [T; 4],
    speed: Vector<T>,
    spin: Vector<T>,
}

impl<T: Scalar> Bending<T> {
    fn new(first: &Segment, positions: &[T], rates: &[T]) -> Self {
        let (p, v) = (first.position, first.velocity);
        Self {
            place: std::array::from_fn(|k| positions[p + k].clone()),
            turn: std::array::from_fn(|k| positions[p + 3 + k].clone()),
            speed: std::array::from_fn(|k| rates[v + k].clone()),
            spin: std::array::from_fn(|k| rates[v + 3 + k].clone()),
        }
    }
}

/// The sections of all beams: the joint, its first segment and what acts.
fn sections<'a>(
    mechanism: &'a Mechanism,
    layout: &'a Layout,
) -> impl Iterator<Item = (usize, &'a Segment, &'a Elastic)> {
    mechanism.joints.iter().enumerate().filter_map(|(index, own)| {
        let first = layout.segments.get(layout.joints[index].start)?;
        Some((index, first, own.joint.elastic.as_ref()?))
    })
}

/// What acts along all motions of a mechanism.
pub(crate) fn efforts<T: Scalar>(
    mechanism: &Mechanism,
    layout: &Layout,
    (positions, rates): (&[T], &[T]),
    naming: &mut impl Naming<T>,
) -> Vec<T> {
    let mut found = vec![T::from(0.0); layout.velocities];
    for segment in &layout.segments {
        for (place, own) in segment.velocities().zip(effort(segment, positions, rates)) {
            found[place] = own;
        }
    }
    for (joint, first, elastic) in sections(mechanism, layout) {
        let Bending { place, turn, speed, spin } = &Bending::new(first, positions, rates);
        // Both what is kept and what gets a name goes to the same place.
        let naming = std::cell::RefCell::new(&mut *naming);
        let loads = elastic.act(
            &Shifted { place, turn, speed, spin },
            &mut |x| naming.borrow_mut().keep(x),
            &mut |what, x| naming.borrow_mut().section(joint, what, x),
        );
        for (place, own) in (first.velocity..).zip(loads.into_iter().flatten()) {
            found[place] = found[place].clone() + own;
        }
    }
    found
}

/// The energy that the strains of all beams hold.
pub(crate) fn strain_energy(mechanism: &Mechanism, layout: &Layout, positions: &[f64]) -> f64 {
    let still = vec![0.0; layout.velocities];
    let own = |(_, first, elastic): (usize, &Segment, &Elastic)| {
        let Bending { place, turn, .. } = Bending::new(first, positions, &still);
        elastic.energy(&place, &turn)
    };
    sections(mechanism, layout).map(own).sum()
}
