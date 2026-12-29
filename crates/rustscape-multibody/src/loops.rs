//! Conditions that close loops.

use rustscape_ir::Origin;

use crate::assemble::wanted;
use crate::cable::Path;
use crate::dynamics::frames;
use crate::joint::JointKind;
use crate::layout::{Layout, Seat};
use crate::math::{
    Frame, Scalar, Spatial, Vector, column, constant, cross, dot, length, rotation_vector, scale,
    sub, times_transposed, unit,
};
use crate::mechanism::{Closing, Mechanism};

/// What one condition is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Measure {
    /// A distance along x, y or z of the first body's side of the joint.
    Along(usize),
    /// A turn about one of these axes.
    About(usize),
    /// The motion of a gear.
    Motion,
    /// The length of a cable.
    Tension,
}

impl Measure {
    /// The end of the name of the reaction, and how messages call it.
    pub fn name(self) -> (&'static str, &'static str) {
        match self {
            Self::Along(0) => ("fx", "force along x"),
            Self::Along(1) => ("fy", "force along y"),
            Self::Along(_) => ("fz", "force along z"),
            Self::About(0) => ("tx", "torque about x"),
            Self::About(1) => ("ty", "torque about y"),
            Self::About(_) => ("tz", "torque about z"),
            Self::Motion => ("load", "load"),
            Self::Tension => ("tension", "tension"),
        }
    }

    /// Whether its gap is always a length.
    pub fn is_length(self) -> bool {
        matches!(self, Self::Along(_) | Self::Tension)
    }
}

/// A condition `gap = 0` and the force that keeps it.
#[derive(Debug, Clone)]
pub(crate) struct Condition<T> {
    pub measure: Measure,
    pub gap: T,
    /// The force on each segment for a reaction of one, in its own frame.
    pub forces: Vec<(usize, Spatial<T>)>,
    /// The same for motions that it acts on directly.
    pub efforts: Vec<(usize, f64)>,
}

/// Which equations a closing joint has.
#[derive(Debug, Clone)]
enum Rule {
    /// Distances along these axes, and whether all turns or only those that
    /// tilt the axis z are prevented.
    Joint {
        along: &'static [usize],
        about: About,
    },
    /// The angle between two axes stays the same.
    Universal {
        first: Vector,
        second: Vector,
        level: f64,
    },
    Rod {
        length: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum About {
    Nothing,
    Tilt,
    Everything,
}

#[derive(Debug, Clone)]
enum Link {
    /// Between two sides that are fixed to segments.
    Sides {
        sides: Box<[Seat; 2]>,
        rule: Rule,
    },
    Gear {
        driven: usize,
        driver: usize,
        velocities: [usize; 2],
        ratio: f64,
        offset: f64,
    },
    Cable(Box<Path>),
}

/// A closing in terms of segments.
#[derive(Debug, Clone)]
pub(crate) struct Loop {
    pub name: String,
    pub origin: Origin,
    link: Link,
    /// For both sides, the segments that lead there from where the paths part.
    paths: [Vec<usize>; 2],
}

fn rule(kind: JointKind) -> Rule {
    let joint = |along, about| Rule::Joint { along, about };
    match kind {
        JointKind::Fixed => joint(&[0, 1, 2], About::Everything),
        JointKind::Revolute(_) => joint(&[0, 1, 2], About::Tilt),
        JointKind::Prismatic(_) => joint(&[0, 1], About::Everything),
        JointKind::Cylindrical(_) => joint(&[0, 1], About::Tilt),
        JointKind::Planar(_) => joint(&[2], About::Tilt),
        JointKind::Spherical => joint(&[0, 1, 2], About::Nothing),
        JointKind::Shifts => joint(&[], About::Everything),
        JointKind::Free | JointKind::Curve => joint(&[], About::Nothing),
        JointKind::Universal(a, b) => {
            let [first, second] = [a, b].map(|axis| unit(&axis).unwrap_or_default());
            Rule::Universal { first, second, level: dot(&first, &second) }
        }
    }
}

impl Loop {
    pub fn all(mechanism: &Mechanism, layout: &Layout) -> Vec<Self> {
        let (positions, _) = wanted(mechanism, layout);
        let frames = frames(layout, &positions);
        let new = |closing| Self::new(closing, layout, &frames, &positions);
        mechanism.closings.iter().map(new).collect()
    }

    fn new(closing: &Closing, layout: &Layout, frames: &[Frame], positions: &[f64]) -> Self {
        let link = match closing {
            Closing::Joint(own) => {
                let kind = own.joint.kind;
                // The axis of the joint becomes the axis z of both sides.
                let turn = match kind {
                    JointKind::Revolute(a)
                    | JointKind::Prismatic(a)
                    | JointKind::Cylindrical(a)
                    | JointKind::Planar(a) => Frame::along(unit(&a).unwrap_or([0.0, 0.0, 1.0])),
                    _ => Frame::identity().rotation,
                };
                let turn = Frame { rotation: turn, ..Frame::identity() };
                let side = |body: usize, frame: &Frame| {
                    let Seat { segment, frame: seat } = layout.seats[body];
                    Seat { segment, frame: seat.then(frame).then(&turn) }
                };
                let joint = &own.joint;
                let sides = [side(own.parent, &joint.on_parent), side(own.child, &joint.on_child)];
                Link::Sides { sides: Box::new(sides), rule: rule(kind) }
            }
            Closing::Rod { ends, length, .. } => {
                let sides = ends.map(|(body, point)| {
                    let Seat { segment, frame } = layout.seats[body];
                    Seat { segment, frame: frame.then(&Frame::at(point)) }
                });
                Link::Sides { sides: Box::new(sides), rule: Rule::Rod { length: *length } }
            }
            Closing::Cable { cable, .. } => {
                Link::Cable(Box::new(Path::new(cable, layout, frames, positions)))
            }
            Closing::Gear { motions, ratio, offset, .. } => {
                let [a, b] = motions.map(|(joint, motion)| layout.joints[joint].start + motion);
                let [a, b] = [a, b].map(|segment| &layout.segments[segment]);
                Link::Gear {
                    driven: a.position,
                    driver: b.position,
                    velocities: [a.velocity, b.velocity],
                    ratio: *ratio,
                    offset: *offset,
                }
            }
        };
        let paths = if let Link::Sides { sides, .. } = &link {
            let [a, b] = [0, 1].map(|k| layout.path(sides[k].segment));
            let shared = a.iter().zip(&b).take_while(|(a, b)| a == b).count();
            [a[shared..].to_vec(), b[shared..].to_vec()]
        } else {
            [Vec::new(), Vec::new()]
        };
        Self { name: closing.name().to_owned(), origin: closing.origin().clone(), link, paths }
    }

    /// The second side as the first one sees it.
    fn relative<T: Scalar>(&self, sides: &[Seat; 2], frames: &[Frame<T>]) -> Frame<T> {
        let [a, b] = [0, 1].map(|k| {
            let path = self.paths[k].iter();
            let last = path.fold(None, |outer: Option<Frame<T>>, segment| {
                let own = &frames[*segment];
                Some(outer.map_or_else(|| own.clone(), |outer| outer.then(own)))
            });
            let seat = sides[k].frame.lift();
            last.map_or(seat.clone(), |last| last.then(&seat))
        });
        a.inverse().then(&b)
    }

    /// The conditions for frames relative to parents and positions.
    pub fn conditions<T: Scalar>(&self, frames: &[Frame<T>], positions: &[T]) -> Vec<Condition<T>> {
        let (sides, rule) = match &self.link {
            Link::Cable(path) => return vec![path.condition(frames, positions)],
            Link::Sides { sides, rule } => (sides, rule),
            Link::Gear { driven, driver, velocities, ratio, offset } => {
                let follower = T::from(*ratio) * positions[*driver].clone() + T::from(*offset);
                return vec![Condition {
                    measure: Measure::Motion,
                    gap: positions[*driven].clone() - follower,
                    forces: Vec::new(),
                    efforts: vec![(velocities[0], 1.0), (velocities[1], -ratio)],
                }];
            }
        };
        let relative = self.relative(sides, frames);
        let condition = |measure, gap, force: Spatial<T>| {
            // The force acts on the second side where that is, and the opposite
            // one on the first side at the same place.
            let there = Spatial {
                angular: times_transposed(&relative.rotation, &force.angular),
                linear: times_transposed(&relative.rotation, &force.linear),
            };
            let turned =
                crate::math::add(&force.angular, &cross(&relative.position, &force.linear));
            let here = Spatial { angular: turned, linear: force.linear };
            let here = Spatial::zero().minus(&here);
            let mut forces = Vec::new();
            for (seat, force) in sides.iter().zip([here, there]) {
                if let Some(segment) = seat.segment {
                    forces.push((segment, seat.frame.lift().force_outward(&force)));
                }
            }
            Condition { measure, gap, forces, efforts: Vec::new() }
        };
        let axis = |k: usize| -> Vector<T> {
            std::array::from_fn(|i| T::from(if i == k { 1.0 } else { 0.0 }))
        };
        let moment = |angular| Spatial { angular, ..Spatial::zero() };
        let along = |k: usize| {
            let force = Spatial { linear: axis(k), ..Spatial::zero() };
            condition(Measure::Along(k), relative.position[k].clone(), force)
        };
        match rule {
            Rule::Joint { along: list, about } => {
                let mut found: Vec<_> = list.iter().map(|k| along(*k)).collect();
                // The product of axis i of the first side and axis k of the
                // second one vanishes; it changes by turns about the third.
                let pairs: &[(usize, usize, usize)] = match about {
                    About::Nothing => &[],
                    About::Tilt => &[(1, 2, 0), (0, 2, 1)],
                    About::Everything => &[(1, 2, 0), (0, 2, 1), (0, 1, 2)],
                };
                found.extend(pairs.iter().map(|&(i, k, about)| {
                    let turned = column(&relative.rotation, k);
                    let force = moment(cross(&turned, &axis(i)));
                    condition(Measure::About(about), relative.rotation[i][k].clone(), force)
                }));
                found
            }
            Rule::Universal { first, second, level } => {
                let turned = relative.direction(&constant(*second));
                let first = constant(*first);
                let gap = dot(&first, &turned) - T::from(*level);
                let mut found: Vec<_> = (0..3).map(along).collect();
                found.push(condition(Measure::About(2), gap, moment(cross(&turned, &first))));
                found
            }
            Rule::Rod { length } => {
                let place = &relative.position;
                // Along the rod, and with the size of a length.
                let gap = (dot(place, place) - T::from(length * length)) * T::from(0.5 / length);
                let force =
                    Spatial { linear: scale(place, &T::from(length.recip())), ..Spatial::zero() };
                vec![condition(Measure::Along(0), gap, force)]
            }
        }
    }

    /// How far the conditions are from being met: distances in m and angles in
    /// rad, in their order. Unlike the gaps, angles count up to half a turn.
    pub fn distances(&self, frames: &[Frame], positions: &[f64]) -> Vec<f64> {
        let mut found: Vec<f64> =
            self.conditions(frames, positions).into_iter().map(|c| c.gap).collect();
        let Link::Sides { sides, rule: Rule::Joint { along, about } } = &self.link else {
            return found;
        };
        let rotation = self.relative(sides, frames).rotation;
        found.truncate(along.len());
        match about {
            About::Nothing => {}
            About::Everything => {
                let [x, y, z] = rotation_vector(&rotation);
                found.extend([-x, y, -z]);
            }
            About::Tilt => {
                let [x, y, z] = column(&rotation, 2);
                let sine = x.hypot(y);
                let factor = if sine > 1e-9 { sine.atan2(z) / sine } else { 1.0 };
                let opposite = sine <= 1e-9 && z < 0.0;
                found
                    .extend([y * factor, if opposite { std::f64::consts::PI } else { x * factor }]);
            }
        }
        found
    }

    /// Whether the supports of a cable leave no way for it.
    pub fn is_crowded(&self) -> bool {
        matches!(&self.link, Link::Cable(path) if path.is_crowded())
    }

    /// How far the pulleys of a cable are from lying in one plane.
    pub fn unevenness(&self, frames: &[Frame]) -> f64 {
        if let Link::Cable(path) = &self.link { path.unevenness(frames) } else { 0.0 }
    }

    /// How high the supports of a cable with pulleys are above their plane.
    pub fn heights<T: Scalar>(&self, frames: &[Frame<T>]) -> Vec<T> {
        if let Link::Cable(path) = &self.link { path.heights(frames) } else { Vec::new() }
    }

    /// The largest distance and the largest angle that are left.
    pub fn remaining(&self, frames: &[Frame], positions: &[f64]) -> (f64, f64) {
        let measures = self.conditions(frames, positions).into_iter().map(|c| c.measure);
        let mut squares = (0.0, 0.0);
        for (measure, distance) in measures.zip(self.distances(frames, positions)) {
            match measure {
                Measure::About(_) => squares.1 += distance * distance,
                _ => squares.0 += distance * distance,
            }
        }
        if let Link::Sides { sides, rule: Rule::Rod { length: own } } = &self.link {
            let place = self.relative(sides, frames).position;
            return ((length(&place) - own).abs(), 0.0);
        }
        (squares.0.sqrt(), squares.1.sqrt())
    }
}

/// How fast the gap of a condition grows with each velocity.
pub(crate) fn slopes(
    layout: &Layout,
    (frames, positions): (&[Frame], &[f64]),
    condition: &Condition<f64>,
) -> Vec<f64> {
    let mut found = vec![0.0; layout.velocities];
    for (velocity, factor) in &condition.efforts {
        found[*velocity] += factor;
    }
    for (start, force) in &condition.forces {
        let (mut next, mut force) = (Some(*start), *force);
        while let Some(index) = next {
            let segment = &layout.segments[index];
            for (k, part) in segment.velocities().zip(segment.along(positions, &force)) {
                found[k] += part;
            }
            force = frames[index].force_outward(&force);
            next = segment.parent;
        }
    }
    found
}

/// Rows of a matrix that do not depend on each other, the clearest first.
pub(crate) fn independent(rows: &[Vec<f64>], tolerance: f64) -> Vec<usize> {
    let size = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    // Takes away what a row has along a unit vector.
    let strip = |row: &mut Vec<f64>, direction: &Vec<f64>| {
        let part: f64 = row.iter().zip(direction).map(|(a, b)| a * b).sum();
        row.iter_mut().zip(direction).for_each(|(r, d)| *r -= part * d);
    };
    let largest = rows.iter().fold(0.0_f64, |most, row| most.max(size(row)));
    let mut open: Vec<(usize, Vec<f64>)> = rows.iter().cloned().enumerate().collect();
    let (mut chosen, mut directions) = (Vec::new(), Vec::new());
    loop {
        let mut best: Option<(usize, f64)> = None;
        for (place, (_, rest)) in open.iter().enumerate() {
            let left = size(rest);
            // The first of several equal ones, whatever rounding says.
            if best.is_none_or(|(_, most)| left > most * (1.0 + 1e-9)) {
                best = Some((place, left));
            }
        }
        let Some((place, _)) = best else { return chosen };
        let (index, mut own) = open.remove(place);
        // Once more, because rounding leaves something the first time.
        for known in &directions {
            strip(&mut own, known);
        }
        let left = size(&own);
        if left.is_nan() || left <= tolerance * largest {
            return chosen;
        }
        for x in &mut own {
            *x /= left;
        }
        for (_, row) in &mut open {
            strip(row, &own);
        }
        chosen.push(index);
        directions.push(own);
    }
}

/// The line between two points and its length, in the frame of the ground.
pub(crate) fn between<T: Scalar>(a: &Vector<T>, b: &Vector<T>) -> (Vector<T>, T) {
    let way = sub(b, a);
    let size = dot(&way, &way).sqrt();
    (scale(&way, &(T::from(1.0) / size.clone())), size)
}
