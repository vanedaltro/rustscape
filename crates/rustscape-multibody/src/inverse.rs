//! Inverse kinematics: positions of joints for a wanted place of a body.

use rustscape_ir::Diagnostic;

use crate::assemble::{Sequence, moved, smallest_step};
use crate::assembled::{Assembled, State};
use crate::dynamics::{frames, poses};
use crate::layout::Seat;
use crate::loops::{Condition, Measure, slopes};
use crate::math::{Frame, Spatial, Vector, rotation_vector, sub, times_transposed};
use crate::mechanism::BodyId;

/// Below these errors, in lengths of the mechanism and in rad, a target counts
/// as reached.
const REACHED: f64 = 1e-10;

/// Other beginnings that are tried if the first one leads nowhere.
const BEGINNINGS: usize = 30;

/// Where a point of a body should be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// The body.
    pub body: BodyId,
    /// The point, in the frame of the body.
    pub point: Vector,
    /// Where it should be, seen from the ground.
    pub place: Vector,
    /// How the body should be turned, seen from the ground, or `None` if that
    /// does not matter.
    pub rotation: Option<crate::math::Matrix>,
}

impl Target {
    /// A place for a point of a body, whatever its orientation.
    #[must_use]
    pub fn place(body: BodyId, point: Vector, place: Vector) -> Self {
        Self { body, point, place, rotation: None }
    }

    /// A place and an orientation for the frame of a body.
    #[must_use]
    pub fn frame(body: BodyId, frame: &Frame) -> Self {
        let (place, rotation) = (frame.position, Some(frame.rotation));
        Self { body, point: [0.0; 3], place, rotation }
    }
}

/// How close inverse kinematics came to its targets.
#[derive(Debug, Clone, PartialEq)]
pub struct Reach {
    /// The positions that were found, with velocities of zero.
    pub state: State,
    /// The largest distance from a wanted place in m.
    pub distance: f64,
    /// The largest angle from a wanted orientation in rad.
    pub angle: f64,
    /// Whether all targets were reached and all loops are closed.
    pub reached: bool,
}

/// One search.
struct Search<'a> {
    own: &'a Assembled,
    targets: &'a [Target],
}

impl Search<'_> {
    /// The errors in relative units and how they change with each velocity.
    fn errors(&self, positions: &[f64]) -> (Vec<f64>, Vec<Vec<f64>>) {
        let layout = &self.own.layout;
        let frames = frames(layout, positions);
        let poses = poses(layout, &frames);
        let (mut errors, mut rows) = (Vec::new(), Vec::new());
        let mut add = |condition: &Condition<f64>, error: f64| {
            let scale = if condition.measure.is_length() { self.own.size } else { 1.0 };
            let row = slopes(layout, (&frames, positions), condition);
            errors.push(error / scale);
            rows.push((0..row.len()).map(|k| row[k] * self.unit(k) / scale).collect());
        };
        for target in self.targets {
            let Seat { segment, frame } = layout.seats[target.body.0];
            let seat = segment.map_or(frame, |segment| poses[segment].then(&frame));
            let place = seat.point(&target.point);
            let missing = sub(&place, &target.place);
            // How the body is turned beyond what is wanted.
            let turned = target.rotation.map(|wanted| {
                let wanted = Frame { rotation: wanted, ..Frame::identity() };
                rotation_vector(&seat.then(&wanted.inverse()).rotation)
            });
            for axis in 0..3 {
                let unit: Vector = std::array::from_fn(|k| if k == axis { 1.0 } else { 0.0 });
                let force = |moment: bool| {
                    let segment = segment?;
                    let pose = &poses[segment];
                    let unit = times_transposed(&pose.rotation, &unit);
                    let load = if moment {
                        Spatial { angular: unit, ..Spatial::zero() }
                    } else {
                        Spatial::pull(&frame.point(&target.point), unit)
                    };
                    Some((segment, load))
                };
                let condition = |measure, moment| {
                    let forces = force(moment).into_iter().collect();
                    Condition { measure, gap: 0.0, forces, efforts: Vec::new() }
                };
                add(&condition(Measure::Along(axis), false), missing[axis]);
                if let Some(turned) = turned {
                    add(&condition(Measure::About(axis), true), turned[axis]);
                }
            }
        }
        for own in &self.own.loops {
            let distances = own.distances(&frames, positions);
            for (condition, distance) in own.conditions(&frames, positions).iter().zip(distances) {
                add(condition, distance);
            }
        }
        (errors, rows)
    }

    /// The size of a relative unit of a velocity.
    fn unit(&self, velocity: usize) -> f64 {
        let own = |s: &&crate::layout::Segment| s.velocity == velocity;
        match self.own.layout.segments.iter().find(own).map(|s| s.motion) {
            Some(motion) if motion.shifts() => self.own.size,
            _ => 1.0,
        }
    }

    /// Moves positions back into the limits of their joints.
    fn within(&self, positions: &mut [f64]) {
        for segment in &self.own.layout.segments {
            if let (Some(limits), true) = (segment.law.limits, segment.motion.sizes() == (1, 1)) {
                let own = &mut positions[segment.position];
                *own = own.max(limits.lower).min(limits.upper);
            }
        }
    }

    /// Velocities that would lead out of the limits.
    fn blocked(&self, positions: &[f64], step: &[f64]) -> Vec<usize> {
        let mut found = Vec::new();
        for segment in &self.own.layout.segments {
            if let (Some(limits), true) = (segment.law.limits, segment.motion.sizes() == (1, 1)) {
                let (own, step) = (positions[segment.position], step[segment.velocity]);
                if own <= limits.lower && step < 0.0 || own >= limits.upper && step > 0.0 {
                    found.push(segment.velocity);
                }
            }
        }
        found
    }

    /// Follows the errors down from a beginning.
    fn descend(&self, begin: &[f64]) -> (Vec<f64>, f64) {
        let size = |list: &[f64]| list.iter().map(|x| x * x).sum::<f64>().sqrt();
        let mut positions = begin.to_vec();
        self.within(&mut positions);
        let (mut errors, mut rows) = self.errors(&positions);
        let (mut error, mut damping) = (size(&errors), 1e-3);
        for _ in 0..300 {
            if error < REACHED || damping > 1e8 {
                break;
            }
            let change: Vec<f64> = errors.iter().map(|x| -x).collect();
            // Beams keep their form.
            let gives = |k: usize| f64::from(u8::from(!self.own.is_elastic(k)));
            let mut ease: Vec<f64> = (0..self.own.layout.velocities).map(gives).collect();
            // A joint at its limit takes no part if it would have to leave it.
            let step = loop {
                let Some(step) = smallest_step(&rows, &change, &ease, damping) else {
                    return (positions, error);
                };
                let blocked = self.blocked(&positions, &step);
                if blocked.iter().all(|k| ease[*k] == 0.0) {
                    break step;
                }
                for k in blocked {
                    ease[k] = 0.0;
                }
            };
            let part = size(&step).max(1.0).recip();
            let step: Vec<f64> =
                step.iter().enumerate().map(|(k, x)| x * part * self.unit(k)).collect();
            let mut next = moved(&self.own.layout, &positions, &step);
            self.within(&mut next);
            let (left, slopes) = self.errors(&next);
            let after = size(&left);
            if after < error {
                let slow = after > (1.0 - 1e-6) * error;
                (positions, errors, rows, error) = (next, left, slopes, after);
                damping = (damping * 0.2).max(1e-12);
                if slow {
                    break;
                }
            } else {
                damping *= 8.0;
            }
        }
        (positions, error)
    }
}

impl Assembled {
    /// Positions of the joints that bring points of bodies to wanted places,
    /// within the limits of the joints. The search begins at the given state
    /// and prefers the nearest positions. Other beginnings are tried only if it
    /// ends too early. Beams keep the form that they have in the state.
    ///
    /// If the targets are out of reach, the result has the positions that come
    /// closest, and [`Reach::reached`] is false.
    ///
    /// ```
    /// use rustscape_multibody::{BodyId, Frame, Joint, MassProperties, Mechanism, Target};
    ///
    /// let mut arm = Mechanism::new("arm");
    /// let rod = MassProperties::cylinder(1.0, 0.02, 0.5);
    /// let (upper, lower) = (arm.body("upper", rod), arm.body("lower", rod));
    /// let hinge = Joint::revolute([0.0, 0.0, 1.0]);
    /// arm.joint("shoulder", BodyId::GROUND, upper, hinge.clone());
    /// arm.joint("elbow", upper, lower, hinge.on_parent(Frame::at([0.5, 0.0, 0.0]))
    ///     .starting_at(&[0.3]));
    /// let arm = arm.assemble().map_err(|mut errors| errors.remove(0))?;
    ///
    /// let target = Target::place(lower, [0.5, 0.0, 0.0], [0.5, 0.5, 0.0]);
    /// let found = arm.inverse_kinematics(&arm.start(), &[target])?;
    /// assert!(found.reached);
    /// // The hand is at a right angle: shoulder 0 and elbow 90 degrees.
    /// assert!(found.state.positions[0].abs() < 1e-9);
    /// assert!((found.state.positions[1] - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    /// # Ok::<(), rustscape_ir::Diagnostic>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length, a target is not finite, or its
    /// body belongs to another mechanism.
    pub fn inverse_kinematics(
        &self,
        near: &State,
        targets: &[Target],
    ) -> Result<Reach, Diagnostic> {
        self.poses(near)?;
        for Target { body, point, place, rotation } in targets {
            let numbers = point.iter().chain(place).chain(rotation.iter().flatten().flatten());
            if body.0 >= self.layout.seats.len() || !numbers.into_iter().all(|x| x.is_finite()) {
                let text = "a target needs a body of this mechanism and finite numbers";
                return Err(Diagnostic::error("invalid-argument", text));
            }
        }
        let search = Search { own: self, targets };
        let (mut best, mut least) = search.descend(&near.positions);
        let mut numbers = Sequence::new();
        for attempt in 1..=BEGINNINGS {
            if least < 10.0 * REACHED {
                break;
            }
            let reach = 0.3 + 2.8 * crate::float(attempt) / crate::float(BEGINNINGS);
            let step: Vec<f64> = (0..self.layout.velocities)
                .map(|k| {
                    let step = reach * numbers.next() * search.unit(k);
                    if self.is_elastic(k) { 0.0 } else { step }
                })
                .collect();
            let begin = moved(&self.layout, &near.positions, &step);
            let (found, error) = search.descend(&begin);
            // A little better is not worth a jump to another position.
            if error < 0.99 * least {
                (best, least) = (found, error);
            }
        }
        Ok(self.reach(best, targets, least < 10.0 * REACHED))
    }

    fn reach(&self, positions: Vec<f64>, targets: &[Target], reached: bool) -> Reach {
        let poses = self.poses_at(&positions);
        let (mut distance, mut angle) = (0.0_f64, 0.0_f64);
        for target in targets {
            let pose = &poses[target.body.0];
            let missing = sub(&pose.point(&target.point), &target.place);
            distance = distance.max(crate::math::length(&missing));
            if let Some(rotation) = target.rotation {
                let wanted = Frame { rotation, ..Frame::identity() };
                let turned = rotation_vector(&pose.then(&wanted.inverse()).rotation);
                angle = angle.max(crate::math::length(&turned));
            }
        }
        let velocities = vec![0.0; self.layout.velocities];
        Reach { state: State { positions, velocities }, distance, angle, reached }
    }
}
