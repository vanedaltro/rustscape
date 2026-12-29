//! Joints and what acts in them.

use std::sync::Arc;

use crate::curve::Curve;
use crate::elastic::Elastic;
use crate::math::{Frame, Vector};

/// How a joint lets two bodies move. Axes belong to the frames of the joint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum JointKind {
    Fixed,
    Revolute(Vector),
    Prismatic(Vector),
    Cylindrical(Vector),
    Universal(Vector, Vector),
    Planar(Vector),
    Spherical,
    Free,
    /// Three shifts without a turn.
    Shifts,
    /// Along a curve that the joint has.
    Curve,
}

impl JointKind {
    /// How many independent motions it allows.
    pub fn freedom(self) -> usize {
        match self {
            Self::Fixed => 0,
            Self::Revolute(_) | Self::Prismatic(_) | Self::Curve => 1,
            Self::Cylindrical(_) | Self::Universal(..) => 2,
            Self::Planar(_) | Self::Spherical | Self::Shifts => 3,
            Self::Free => 6,
        }
    }

    pub fn axes(&self) -> Vec<Vector> {
        match *self {
            Self::Fixed | Self::Spherical | Self::Free | Self::Shifts | Self::Curve => Vec::new(),
            Self::Revolute(a) | Self::Prismatic(a) | Self::Cylindrical(a) | Self::Planar(a) => {
                vec![a]
            }
            Self::Universal(a, b) => vec![a, b],
        }
    }

    /// The motions that follow each other from the parent to the child. The
    /// three turns of a ball count as one.
    pub fn motions(self) -> Vec<Motion> {
        match self {
            Self::Fixed => Vec::new(),
            Self::Revolute(a) => vec![Motion::Turn(a)],
            Self::Prismatic(a) => vec![Motion::Slide(a)],
            Self::Cylindrical(a) => vec![Motion::Slide(a), Motion::Turn(a)],
            Self::Universal(a, b) => vec![Motion::Turn(a), Motion::Turn(b)],
            Self::Planar(normal) => {
                let [x, y] = in_plane(normal);
                vec![Motion::Slide(x), Motion::Slide(y), Motion::Turn(normal)]
            }
            Self::Curve => vec![Motion::Track],
            Self::Spherical => vec![Motion::Ball],
            Self::Shifts => crate::math::identity().map(Motion::Slide).to_vec(),
            Self::Free => {
                let mut all = Self::Shifts.motions();
                all.push(Motion::Ball);
                all
            }
        }
    }
}

/// Two directions at right angles to a third. For the axis z they are x and y.
fn in_plane(normal: Vector) -> [Vector; 2] {
    let m = Frame::along(normal);
    [0, 1].map(|k| [m[0][k], m[1][k], m[2][k]])
}

/// One step of a joint.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Motion {
    /// A turn about an axis.
    Turn(Vector),
    /// A shift along an axis.
    Slide(Vector),
    /// Any turn, described by a quaternion.
    Ball,
    /// Along a curve, without a turn.
    Track,
    /// None, which divides a body in two so that the force between them is
    /// known.
    Still,
}

impl Motion {
    /// How many numbers describe its position and its velocity.
    pub fn sizes(self) -> (usize, usize) {
        match self {
            Self::Ball => (4, 3),
            Self::Still => (0, 0),
            Self::Turn(_) | Self::Slide(_) | Self::Track => (1, 1),
        }
    }

    /// Whether its position is a length.
    pub fn shifts(self) -> bool {
        matches!(self, Self::Slide(_) | Self::Track)
    }
}

/// The ends of the range of a motion, where a stiff stop begins to act.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Lower end in rad or m.
    pub lower: f64,
    /// Upper end in rad or m.
    pub upper: f64,
    /// Stiffness of the stops in N*m/rad or N/m.
    pub stiffness: f64,
    /// How much the stops brake: the factor `d` in the force
    /// `stiffness * depth * (1 + d * speed)`, in s/rad or s/m.
    pub braking: f64,
}

impl Limits {
    /// A range with stiff stops: 1e4 N*m/rad or 1e4 N/m, with a braking of 10.
    #[must_use]
    pub fn new(lower: f64, upper: f64) -> Self {
        Self { lower, upper, stiffness: 1e4, braking: 10.0 }
    }
}

/// Spring, damping, friction and limits of one motion of a joint.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Law {
    /// Stiffness of a spring in N*m/rad or N/m.
    pub stiffness: f64,
    /// Position in rad or m where the spring is relaxed. It is always zero for
    /// the three turns of a ball.
    pub rest: f64,
    /// Viscous damping in N*m*s/rad or N*s/m.
    pub damping: f64,
    /// Dry friction in N*m or N, which hardly depends on the speed.
    pub friction: f64,
    /// The range of the motion. For a ball, `upper` is the largest angle
    /// between the axes z of both sides, and `lower` has no meaning.
    pub limits: Option<Limits>,
}

/// A joint between two bodies: which motions it allows, where it is and what
/// acts in it.
///
/// The motions follow each other from the parent to the child, and all numbers
/// about them have this order:
///
/// | Joint | Motions |
/// |---|---|
/// | [`fixed`](Self::fixed) | none |
/// | [`revolute`](Self::revolute) | a turn |
/// | [`prismatic`](Self::prismatic) | a shift |
/// | [`cylindrical`](Self::cylindrical) | a shift and a turn along the same axis |
/// | [`universal`](Self::universal) | a turn about each of two axes |
/// | [`planar`](Self::planar) | two shifts in the plane, a turn about its normal |
/// | [`spherical`](Self::spherical) | any turn, as one motion |
/// | [`free`](Self::free) | shifts along x, y and z of the parent, then any turn |
/// | [`curve`](Self::curve) | a shift along a curve |
///
/// The position of a turn is an angle in rad and that of a shift a length in m.
/// A ball has a quaternion with the real part first, and its velocity is the
/// angular velocity along the axes of the child.
#[derive(Debug, Clone, PartialEq)]
pub struct Joint {
    pub(crate) kind: JointKind,
    pub(crate) on_parent: Frame,
    pub(crate) on_child: Frame,
    pub(crate) laws: Vec<Law>,
    pub(crate) position: Option<Vec<f64>>,
    pub(crate) exact: bool,
    pub(crate) velocity: Option<Vec<f64>>,
    pub(crate) curve: Option<Arc<Curve>>,
    /// What acts if the joint is a section of a beam.
    pub(crate) elastic: Option<Elastic>,
}

impl Joint {
    fn new(kind: JointKind) -> Self {
        Self {
            kind,
            on_parent: Frame::identity(),
            on_child: Frame::identity(),
            laws: vec![Law::default(); kind.motions().len()],
            position: None,
            exact: false,
            velocity: None,
            curve: None,
            elastic: None,
        }
    }

    /// No motion at all.
    #[must_use]
    pub fn fixed() -> Self {
        Self::new(JointKind::Fixed)
    }

    /// A hinge.
    #[must_use]
    pub fn revolute(axis: Vector) -> Self {
        Self::new(JointKind::Revolute(axis))
    }

    /// A slide.
    #[must_use]
    pub fn prismatic(axis: Vector) -> Self {
        Self::new(JointKind::Prismatic(axis))
    }

    /// A sleeve that slides along an axis and turns about it.
    #[must_use]
    pub fn cylindrical(axis: Vector) -> Self {
        Self::new(JointKind::Cylindrical(axis))
    }

    /// Two hinges in one point, as in a cardan shaft. The first axis is fixed
    /// in the parent and the second one in the child.
    #[must_use]
    pub fn universal(first: Vector, second: Vector) -> Self {
        Self::new(JointKind::Universal(first, second))
    }

    /// A body that slides on a plane and turns about its normal.
    #[must_use]
    pub fn planar(normal: Vector) -> Self {
        Self::new(JointKind::Planar(normal))
    }

    /// A ball in a socket.
    #[must_use]
    pub fn spherical() -> Self {
        Self::new(JointKind::Spherical)
    }

    /// No connection: the child moves freely.
    #[must_use]
    pub fn free() -> Self {
        Self::new(JointKind::Free)
    }

    /// The child moves freely along x, y and z of the parent and does not turn.
    #[must_use]
    pub fn shifts() -> Self {
        Self::new(JointKind::Shifts)
    }

    /// A bead on a wire: the child follows a curve that is fixed to the parent,
    /// without turning. Its position is the parameter of the [`Curve`].
    #[must_use]
    pub fn curve(curve: Curve) -> Self {
        Self { curve: Some(Arc::new(curve)), ..Self::new(JointKind::Curve) }
    }

    /// A section of a beam: all motions, which start at rest.
    pub(crate) fn elastic(elastic: Elastic, on_parent: Frame) -> Self {
        Self { elastic: Some(elastic), on_parent, ..Self::free() }
    }

    /// Where the joint is on the parent. Without it, at the origin.
    #[must_use]
    pub fn on_parent(mut self, frame: Frame) -> Self {
        self.on_parent = frame;
        self
    }

    /// Where the joint is on the child. Without it, at the origin. Both frames
    /// coincide while all positions are zero.
    #[must_use]
    pub fn on_child(mut self, frame: Frame) -> Self {
        self.on_child = frame;
        self
    }

    /// Where the motions should start. In closed mechanisms this is only
    /// approximate: the parts take the nearest position that fits.
    #[must_use]
    pub fn starting_at(mut self, position: &[f64]) -> Self {
        (self.position, self.exact) = (Some(position.to_vec()), false);
        self
    }

    /// Where the motions start exactly. A closed mechanism that cannot be put
    /// together like that is an error.
    #[must_use]
    pub fn starting_exactly_at(mut self, position: &[f64]) -> Self {
        (self.position, self.exact) = (Some(position.to_vec()), true);
        self
    }

    /// The velocities at the start.
    #[must_use]
    pub fn moving_at(mut self, velocity: &[f64]) -> Self {
        self.velocity = Some(velocity.to_vec());
        self
    }

    /// Spring, damping, friction and limits of a motion, counted from zero.
    /// Motions that do not exist are ignored.
    #[must_use]
    pub fn with(mut self, motion: usize, law: Law) -> Self {
        if let Some(own) = self.laws.get_mut(motion) {
            *own = law;
        }
        self
    }

    fn all(mut self, change: impl Fn(&mut Law)) -> Self {
        self.laws.iter_mut().for_each(change);
        self
    }

    /// Viscous damping of all motions, in N*m*s/rad or N*s/m.
    #[must_use]
    pub fn damped(self, damping: f64) -> Self {
        self.all(|law| law.damping = damping)
    }

    /// Dry friction of all motions, in N*m or N.
    #[must_use]
    pub fn rubbing(self, friction: f64) -> Self {
        self.all(|law| law.friction = friction)
    }

    /// A spring in all motions, relaxed at a position.
    #[must_use]
    pub fn sprung(self, stiffness: f64, rest: f64) -> Self {
        self.all(|law| (law.stiffness, law.rest) = (stiffness, rest))
    }

    /// The range of all motions.
    #[must_use]
    pub fn limited(self, limits: Limits) -> Self {
        self.all(|law| law.limits = Some(limits))
    }

    /// How many independent motions the joint allows.
    #[must_use]
    pub fn degrees_of_freedom(&self) -> usize {
        self.kind.freedom()
    }
}
