//! The description of a mechanism.

use std::collections::BTreeMap;
use std::ops::Range;

use rustscape_ir::{Diagnostic, Expr, Origin};

use crate::beam::Beam;
use crate::cable::Cable;
use crate::contact::{Contact, Shape, Way};
use crate::curve::Curve;
use crate::joint::{Joint, JointKind, Motion};
use crate::kept::Kept;
use crate::layout::{Layout, Segment};
use crate::mass::MassProperties;
use crate::math::{Frame, Vector, is_turn, length, unit};
use crate::water::Wet;

/// A body of a mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub(crate) usize);

impl BodyId {
    /// What does not move.
    pub const GROUND: Self = Self(0);
}

/// A beam of a mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BeamId(pub(crate) usize);

/// A joint of a mechanism that is not a closing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JointId(pub(crate) usize);

/// A shape at a place on a body, for contact and for pictures.
#[derive(Debug, Clone, PartialEq)]
pub struct Solid {
    /// The shape.
    pub shape: Shape,
    /// Where it is on the body.
    pub frame: Frame,
}

impl From<Shape> for Solid {
    fn from(shape: Shape) -> Self {
        Self { shape, frame: Frame::identity() }
    }
}

impl Shape {
    /// This shape at a place on a body.
    #[must_use]
    pub fn at(self, frame: Frame) -> Solid {
        Solid { shape: self, frame }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Body {
    pub name: String,
    pub mass: MassProperties,
    pub looks: Vec<(Solid, [f64; 4])>,
    pub origin: Origin,
}

/// A beam with its plates and sections, which follow each other from its start
/// to its end.
#[derive(Debug, Clone)]
pub(crate) struct Chain {
    pub name: String,
    pub beam: Beam,
    /// The first body and the first joint.
    pub body: usize,
    pub joint: usize,
    pub origin: Origin,
}

impl Chain {
    /// The joints of its sections.
    pub fn joints(&self) -> Range<usize> {
        part(self.joint, self.beam.count())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Connection {
    pub name: String,
    pub parent: usize,
    pub child: usize,
    pub joint: Joint,
    pub origin: Origin,
}

/// What closes a loop.
#[derive(Debug, Clone)]
pub(crate) enum Closing {
    /// A joint between two bodies that are connected already.
    Joint(Box<Connection>),
    /// A rod of fixed length with a ball at each end.
    Rod { name: String, ends: [(usize, Vector); 2], length: f64, origin: Origin },
    /// One motion follows another: `driven = ratio * driver + offset`.
    /// Each motion is given by its joint and its number there; the driven one
    /// comes first.
    Gear { name: String, motions: [(usize, usize); 2], ratio: f64, offset: f64, origin: Origin },
    /// A cable that stays taut.
    Cable { name: String, cable: Box<Cable>, origin: Origin },
}

impl Closing {
    pub fn name(&self) -> &str {
        match self {
            Self::Joint(connection) => &connection.name,
            Self::Rod { name, .. } | Self::Gear { name, .. } | Self::Cable { name, .. } => name,
        }
    }

    pub fn origin(&self) -> &Origin {
        match self {
            Self::Joint(connection) => &connection.origin,
            Self::Rod { origin, .. } | Self::Gear { origin, .. } | Self::Cable { origin, .. } => {
                origin
            }
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Touch {
    pub name: String,
    pub bodies: [usize; 2],
    pub solids: [Solid; 2],
    pub contact: Contact,
    /// How the shapes touch, once the mechanism is put together.
    pub way: Option<Way>,
    pub origin: Origin,
}

/// Where a one-dimensional port acts.
#[derive(Debug, Clone)]
pub(crate) enum PortKind {
    /// Between the two bodies of a joint, on one of its motions.
    Joint { joint: usize, motion: usize },
    /// On a body, about an axis of the body.
    Spin { body: usize, axis: Vector },
    /// On a point of a body, in a direction that does not turn.
    Push { body: usize, point: Vector, direction: Vector },
    /// Between two points, along the line through them.
    Line { ends: [(usize, Vector); 2] },
}

#[derive(Debug, Clone)]
pub(crate) struct Port {
    pub name: String,
    pub kind: PortKind,
    pub origin: Origin,
}

#[derive(Debug, Clone)]
pub(crate) struct Probe {
    pub name: String,
    pub body: usize,
    pub point: Vector,
    /// Whether the acceleration is wanted as well.
    pub accelerates: bool,
    pub origin: Origin,
}

/// Records the force in a joint.
#[derive(Debug, Clone)]
pub(crate) struct Gauge {
    pub name: String,
    pub joint: usize,
    pub origin: Origin,
}

/// A motion that is given.
#[derive(Debug, Clone)]
pub(crate) struct Drive {
    pub joint: usize,
    pub motion: usize,
    pub value: Expr,
    /// Position and velocity at the start, as far as they are known.
    pub start: Option<[f64; 2]>,
    pub origin: Origin,
}

/// Rigid bodies with joints, contacts and ports, described step by step.
///
/// Mistakes are reported together by [`assemble`](Self::assemble).
///
/// ```
/// use rustscape_multibody::{BodyId, Frame, Joint, MassProperties, Mechanism};
///
/// let mut pendulum = Mechanism::new("pendulum");
/// let bob = pendulum.body("bob", MassProperties::sphere(1.0, 0.02));
/// let hinge = Joint::revolute([0.0, 1.0, 0.0])
///     .on_child(Frame::at([0.0, 0.0, 0.5]))
///     .starting_at(&[0.1]);
/// pendulum.joint("hinge", BodyId::GROUND, bob, hinge);
/// let assembled = pendulum.assemble().map_err(|mut errors| errors.remove(0))?;
///
/// assert_eq!(assembled.degrees_of_freedom(), 1);
/// let start = assembled.start();
/// // m g l sin(q) / (I + m l^2)
/// let expected = -9.80665 * 0.5 * 0.1_f64.sin() / (0.4 * 0.0004 + 0.25);
/// let rate = assembled.forward_dynamics(&start, &[0.0])?;
/// assert!((rate[0] - expected).abs() < 1e-12);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone)]
pub struct Mechanism {
    pub(crate) name: String,
    pub(crate) gravity: Vector,
    pub(crate) bodies: Vec<Body>,
    pub(crate) beams: Vec<Chain>,
    pub(crate) joints: Vec<Connection>,
    pub(crate) closings: Vec<Closing>,
    pub(crate) touches: Vec<Touch>,
    pub(crate) waters: Kept<Wet>,
    pub(crate) ports: Vec<Port>,
    pub(crate) probes: Vec<Probe>,
    pub(crate) gauges: Vec<Gauge>,
    pub(crate) drives: Vec<Drive>,
    pub(crate) warnings: Vec<Diagnostic>,
    pub(crate) origin: Origin,
    /// The place of everything that is added, instead of the calling line.
    pub(crate) place: Option<Origin>,
}

impl Mechanism {
    /// A mechanism with nothing but the ground. Gravity is 9.80665 m/s^2
    /// against z.
    #[must_use]
    #[track_caller]
    pub fn new(name: &str) -> Self {
        let ground = Body {
            name: "ground".into(),
            mass: MassProperties::NONE,
            looks: Vec::new(),
            origin: Origin::caller(),
        };
        Self {
            name: name.into(),
            gravity: [0.0, 0.0, -9.80665],
            bodies: vec![ground],
            beams: Vec::new(),
            joints: Vec::new(),
            closings: Vec::new(),
            touches: Vec::new(),
            waters: Kept::new(),
            ports: Vec::new(),
            probes: Vec::new(),
            gauges: Vec::new(),
            drives: Vec::new(),
            warnings: Vec::new(),
            origin: Origin::caller(),
            place: None,
        }
    }

    #[track_caller]
    pub(crate) fn here(&self) -> Origin {
        // A closure would hide the caller.
        match &self.place {
            Some(place) => place.clone(),
            None => Origin::caller(),
        }
    }

    /// Its name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Sets the acceleration of free fall in m/s^2.
    pub fn set_gravity(&mut self, gravity: Vector) {
        self.gravity = gravity;
    }

    /// Adds a body.
    #[track_caller]
    pub fn body(&mut self, name: &str, mass: MassProperties) -> BodyId {
        let origin = self.here();
        self.bodies.push(Body { name: name.into(), mass, looks: Vec::new(), origin });
        BodyId(self.bodies.len() - 1)
    }

    /// Adds a beam that stretches, bends and twists. At the start it is
    /// straight and without any load.
    ///
    /// It becomes a chain of plates, which are bodies: the first one has the
    /// name of the beam, and the others `<name>_plate1` and so on.
    /// [`on_beam`](Self::on_beam) gives the plate at a place, which can have
    /// joints, ports and everything else that bodies have. One joint has to
    /// lead to one of the plates. The sections between them are joints with the
    /// names `<name>_1` and so on. The results of a section are its force `fx`,
    /// `fy`, `fz` and its torque `tx`, `ty`, `tz` in the middle, along its own
    /// axes: what the side of the end exerts on the side of the start.
    #[track_caller]
    pub fn beam(&mut self, name: &str, beam: Beam) -> BeamId {
        let origin = self.here();
        let outer = self.place.replace(origin.clone());
        let (body, joint) = (self.bodies.len(), self.joints.len());
        for k in 0..=beam.count() {
            let own = if k == 0 { name.into() } else { format!("{name}_plate{k}") };
            let plate = self.body(&own, beam.plate(k));
            for solid in beam.look(k) {
                self.show(plate, solid, beam.color);
            }
            if k > 0 {
                let section = Joint::elastic(beam.elastic(1.0), beam.step(1.0));
                self.joint(&format!("{name}_{k}"), BodyId(plate.0 - 1), plate, section);
            }
        }
        self.place = outer;
        self.beams.push(Chain { name: name.into(), beam, body, joint, origin });
        BeamId(self.beams.len() - 1)
    }

    /// The plate of a beam that is nearest to a place, and this place on the
    /// plate. The place is given in m along the axes of the straight beam,
    /// which begins at its origin and lies along x.
    ///
    /// Between two plates, what is fixed there moves with the nearer one.
    #[must_use]
    pub fn on_beam(&self, beam: BeamId, place: Vector) -> (BodyId, Vector) {
        let Some(own) = self.beams.get(beam.0) else { return (BodyId(usize::MAX), place) };
        let (number, at) = own.beam.nearest(place[0]);
        (BodyId(own.body + number), [place[0] - at, place[1], place[2]])
    }

    /// The sections of a beam from its start to its end. They can start with
    /// strains or velocities, but stay sections. Each joint leads away from the
    /// plate that holds the beam: before this plate, its motions are those of
    /// the plate nearer to the start as seen from the next one.
    pub fn sections(&self, beam: BeamId) -> impl Iterator<Item = JointId> + use<> {
        let own = self.beams.get(beam.0);
        own.map_or(0..0, Chain::joints).map(JointId)
    }

    /// The beam with a name.
    #[must_use]
    pub fn find_beam(&self, name: &str) -> Option<BeamId> {
        self.beams.iter().position(|own| own.name == name).map(BeamId)
    }

    /// The beam that a body is a plate of, with the number of the plate.
    pub(crate) fn plate(&self, body: usize) -> Option<(&Chain, usize)> {
        let own = |own: &&Chain| part(own.body, own.beam.count() + 1).contains(&body);
        self.beams.iter().find(own).map(|own| (own, body - own.body))
    }

    /// What messages call a body. Users do not know the plates of a beam.
    pub(crate) fn called(&self, body: usize) -> String {
        match self.plate(body) {
            Some((own, 0)) => format!("the start of the beam `{}`", own.name),
            Some((own, k)) if k == own.beam.count() => {
                format!("the end of the beam `{}`", own.name)
            }
            Some((own, k)) => {
                let place = own.beam.section() * crate::float(k);
                format!("the beam `{}` at {} m", own.name, crate::short(place))
            }
            None => format!("the body `{}`", self.bodies[body].name),
        }
    }

    /// Warnings for places that are far outside of the beam to which they
    /// belong. They move with its nearest plate like something rigid, which is
    /// rarely what was meant.
    pub(crate) fn places_beside_beams(&self) -> Vec<Diagnostic> {
        let mut places: Vec<(usize, Vector, &str, &Origin)> = Vec::new();
        let sections = |joint: usize| self.beams.iter().any(|own| own.joints().contains(&joint));
        let joints = self.joints.iter().enumerate().filter(|(k, _)| !sections(*k));
        let closing = self.closings.iter().filter_map(|own| match own {
            Closing::Joint(own) => Some(&**own),
            _ => None,
        });
        for own in joints.map(|(_, own)| own).chain(closing) {
            let ends = [(own.parent, &own.joint.on_parent), (own.child, &own.joint.on_child)];
            let ends = ends.map(|(body, at)| (body, at.position, own.name.as_str(), &own.origin));
            places.extend(ends);
        }
        for own in &self.closings {
            let (name, origin) = (own.name(), own.origin());
            match own {
                Closing::Rod { ends, .. } => {
                    places.extend(ends.map(|(body, point)| (body, point, name, origin)));
                }
                Closing::Cable { cable, .. } => {
                    let all = cable.supports.iter();
                    places.extend(all.map(|own| (own.body, own.centre, name, origin)));
                }
                Closing::Joint(_) | Closing::Gear { .. } => {}
            }
        }
        for own in &self.touches {
            let solids = own.bodies.into_iter().zip(&own.solids);
            let place = |(body, solid): (usize, &Solid)| {
                (body, solid.frame.position, own.name.as_str(), &own.origin)
            };
            places.extend(solids.map(place));
        }
        for own in &self.ports {
            let mut add = |(body, at)| places.push((body, at, own.name.as_str(), &own.origin));
            match &own.kind {
                PortKind::Push { body, point, .. } => add((*body, *point)),
                PortKind::Line { ends } => ends.iter().copied().for_each(add),
                PortKind::Joint { .. } | PortKind::Spin { .. } => {}
            }
        }
        let probes = self.probes.iter();
        places.extend(probes.map(|own| (own.body, own.point, own.name.as_str(), &own.origin)));
        places.into_iter().filter_map(|own| self.beside_beam(own)).collect()
    }

    fn beside_beam(
        &self,
        (body, at, name, origin): (usize, Vector, &str, &Origin),
    ) -> Option<Diagnostic> {
        let (own, number) = self.plate(body)?;
        let size = own.beam.section() * crate::float(own.beam.count());
        let along = at[0] + own.beam.section() * crate::float(number);
        let beyond = (along - size).max(-along).max(0.0);
        // A tool can stand out a little.
        if beyond <= 0.1 * size && at[1].hypot(at[2]) <= size {
            return None;
        }
        let place = [along, at[1], at[2]].map(crate::short);
        let text = format!(
            "`{name}` is at [{}] m on the beam `{}`, which is only {} m long",
            place.join(", "),
            own.name,
            crate::short(size)
        );
        let help = "it moves with the nearest place of the beam as if both were rigid; \
            check the units, or add a body for what stands out";
        Some(Diagnostic::warning("beside-beam", text).at(origin, "given here").help(help))
    }

    /// Turns the sections of beams such that all lead away from the plate to
    /// which a joint leads.
    pub(crate) fn hang_beams(&mut self) {
        for own in &self.beams {
            let plates = part(own.body, own.beam.count() + 1);
            let inner = own.joints();
            let mut others = self.joints.iter().enumerate();
            let first =
                others.find(|(k, joint)| !inner.contains(k) && plates.contains(&joint.child));
            let Some(first) = first.map(|(_, joint)| joint.child) else { continue };
            for (k, joint) in own.joints().enumerate() {
                let (start, end) = (own.body + k, own.body + k + 1);
                let side = if end <= first { -1.0 } else { 1.0 };
                let section = &mut self.joints[joint];
                (section.parent, section.child) =
                    if side < 0.0 { (end, start) } else { (start, end) };
                section.joint.on_parent = own.beam.step(side);
                section.joint.elastic = Some(own.beam.elastic(side));
            }
        }
    }

    /// Shows a shape on a body in exported motions, with a colour of red,
    /// green, blue and opacity from 0 to 1. It has no influence on the motion.
    pub fn show(&mut self, body: BodyId, solid: impl Into<Solid>, color: [f64; 4]) {
        if let Some(body) = self.bodies.get_mut(body.0) {
            body.looks.push((solid.into(), color));
        }
    }

    /// Connects a body to one that is nearer to the ground. Each body needs
    /// exactly one such joint; others that it has are added with
    /// [`close`](Self::close).
    #[track_caller]
    pub fn joint(&mut self, name: &str, parent: BodyId, child: BodyId, joint: Joint) -> JointId {
        let origin = self.here();
        let (parent, child) = (parent.0, child.0);
        self.joints.push(Connection { name: name.into(), parent, child, joint, origin });
        JointId(self.joints.len() - 1)
    }

    /// Closes a loop: adds a joint between two bodies that are connected
    /// already. Springs, damping, limits, a start and ports are possible only
    /// in the other joints.
    #[track_caller]
    pub fn close(&mut self, name: &str, a: BodyId, b: BodyId, joint: Joint) {
        let origin = self.here();
        let connection = Connection { name: name.into(), parent: a.0, child: b.0, joint, origin };
        self.closings.push(Closing::Joint(Box::new(connection)));
    }

    /// Keeps the distance between two points, like a light rod with a ball at
    /// each end.
    #[track_caller]
    pub fn rod(&mut self, name: &str, a: (BodyId, Vector), b: (BodyId, Vector), length: f64) {
        let origin = self.here();
        let ends = [a, b].map(|(body, point)| (body.0, point));
        self.closings.push(Closing::Rod { name: name.into(), ends, length, origin });
    }

    /// Makes a joint with one motion follow another one, like gears or a belt:
    /// `joint = ratio * by + offset`.
    #[track_caller]
    pub fn gear(&mut self, name: &str, joint: JointId, by: JointId, ratio: f64, offset: f64) {
        let origin = self.here();
        let motions = [(joint.0, 0), (by.0, 0)];
        self.closings.push(Closing::Gear { name: name.into(), motions, ratio, offset, origin });
    }

    /// Adds a screw: a joint along and about one axis in which the child moves
    /// by `lead` for each turn. A right-handed thread has a lead above zero.
    /// Its first motion is the shift and its second one the turn. The thread
    /// itself is called `<name>_thread`, and its load is the force along the
    /// axis.
    #[track_caller]
    pub fn screw(
        &mut self,
        name: &str,
        parent: BodyId,
        child: BodyId,
        joint: Joint,
        lead: f64,
    ) -> JointId {
        let origin = self.here();
        let own = self.joint(name, parent, child, joint);
        let (motions, name) = ([(own.0, 0), (own.0, 1)], format!("{name}_thread"));
        let ratio = lead / std::f64::consts::TAU;
        self.closings.push(Closing::Gear { name, motions, ratio, offset: 0.0, origin });
        own
    }

    /// Lets a rack move along with a pinion: the position of the sliding joint
    /// is `radius` times the angle of the turning one, plus `offset`. Its load
    /// is the force on the rack. Below zero, the pinion is on the other side.
    #[track_caller]
    pub fn rack(&mut self, name: &str, slide: JointId, pinion: JointId, radius: f64, offset: f64) {
        let origin = self.here();
        let motions = [(slide.0, 0), (pinion.0, 0)];
        let name = name.into();
        self.closings.push(Closing::Gear { name, motions, ratio: radius, offset, origin });
    }

    /// Lays a belt around two pulleys whose axes keep their distance, so that
    /// both have the same speed at their rims. Their radii are above zero. A
    /// crossed belt turns them in opposite directions.
    #[track_caller]
    pub fn belt(&mut self, name: &str, driven: (JointId, f64), by: (JointId, f64), crossed: bool) {
        let origin = self.here();
        let motions = [(driven.0.0, 0), (by.0.0, 0)];
        // Checked with the other numbers.
        let size = if by.1 > 0.0 && driven.1 > 0.0 { by.1 / driven.1 } else { f64::NAN };
        let ratio = if crossed { -size } else { size };
        let name = name.into();
        self.closings.push(Closing::Gear { name, motions, ratio, offset: 0.0, origin });
    }

    /// Adds a taut cable that runs over pulleys. Its tension is in the results.
    #[track_caller]
    pub fn cable(&mut self, name: &str, cable: Cable) {
        let origin = self.here();
        self.closings.push(Closing::Cable { name: name.into(), cable: Box::new(cable), origin });
    }

    /// Keeps a point of a body on a curve that is fixed to another body, while
    /// the body turns freely. This adds a joint with this name along the curve,
    /// which is returned, a massless body `<name>_bead` on it, and the ball
    /// `<name>_hold` that keeps the point there.
    #[track_caller]
    pub fn follow(
        &mut self,
        name: &str,
        track: BodyId,
        (body, point): (BodyId, Vector),
        curve: Curve,
        start: f64,
    ) -> JointId {
        let origin = self.here();
        let outer = self.place.replace(origin);
        let bead = self.body(&format!("{name}_bead"), MassProperties::NONE);
        let along = Joint::curve(curve).starting_at(&[start]);
        let joint = self.joint(name, track, bead, along);
        let ball = Joint::spherical().on_child(Frame::at(point));
        self.close(&format!("{name}_hold"), bead, body, ball);
        self.place = outer;
        joint
    }

    /// Makes a motion of a joint, counted from zero, follow a given one,
    /// whatever effort that takes. The effort on the child is in the results as
    /// `<joint>.effort`, or with the number of the motion if there are several.
    ///
    /// `value` is an angle or a length and may depend on time. Its velocity and
    /// acceleration must not jump more than the mechanism can bear: a corner
    /// in it is an impact.
    ///
    /// ```
    /// use rustscape_ir::Expr;
    /// use rustscape_multibody::{BodyId, Joint, MassProperties, Mechanism};
    ///
    /// let mut m = Mechanism::new("wiper");
    /// let blade = m.body("blade", MassProperties::block(0.4, [0.6, 0.02, 0.01]));
    /// let hinge = m.joint("hinge", BodyId::GROUND, blade, Joint::revolute([0.0, 0.0, 1.0]));
    /// let phase = Expr::time() * Expr::quantity(3.0, "rad/s");
    /// let angle = Expr::quantity(40.0, "deg") * phase.apply(rustscape_ir::UnaryOp::Sin);
    /// m.drive(hinge, 0, angle);
    /// ```
    #[track_caller]
    pub fn drive(&mut self, joint: JointId, motion: usize, value: impl Into<Expr>) {
        let value = value.into();
        let start = crate::drive::start(&value);
        self.drive_from(joint, motion, value, start);
    }

    /// The same for a value whose start is known already.
    #[track_caller]
    pub(crate) fn drive_from(
        &mut self,
        joint: JointId,
        motion: usize,
        value: Expr,
        start: Option<[f64; 2]>,
    ) {
        let origin = self.here();
        self.drives.push(Drive { joint: joint.0, motion, value, start, origin });
    }

    /// Lets two bodies touch each other.
    #[track_caller]
    pub fn contact(
        &mut self,
        name: &str,
        a: (BodyId, impl Into<Solid>),
        b: (BodyId, impl Into<Solid>),
        contact: Contact,
    ) {
        let origin = self.here();
        let (bodies, solids) = ([a.0.0, b.0.0], [a.1.into(), b.1.into()]);
        self.touches.push(Touch { name: name.into(), bodies, solids, contact, way: None, origin });
    }

    /// Adds a one-dimensional port with the name of a joint that has one
    /// motion. A torque or force that enters the mechanism there acts on the
    /// child, and the opposite one on the parent.
    #[track_caller]
    pub fn port(&mut self, joint: JointId) {
        let name = self.joints.get(joint.0).map_or_else(String::new, |own| own.name.clone());
        self.port_on(&name, joint, 0);
    }

    /// Adds a port to one motion of a joint, counted from zero.
    #[track_caller]
    pub fn port_on(&mut self, name: &str, joint: JointId, motion: usize) {
        self.add_port(name, PortKind::Joint { joint: joint.0, motion }, self.here());
    }

    /// Adds a rotational port to a body, about an axis that turns with the
    /// body. The torque comes from the ground.
    #[track_caller]
    pub fn spin_port(&mut self, name: &str, body: BodyId, axis: Vector) {
        self.add_port(name, PortKind::Spin { body: body.0, axis }, self.here());
    }

    /// Adds a translational port to a point of a body, in a direction that is
    /// fixed to the ground. The force comes from the ground.
    #[track_caller]
    pub fn push_port(&mut self, name: &str, (body, point): (BodyId, Vector), direction: Vector) {
        let kind = PortKind::Push { body: body.0, point, direction };
        self.add_port(name, kind, self.here());
    }

    /// Adds a translational port between two points, such as the ends of a
    /// hydraulic cylinder. Its velocity is the rate at which their distance
    /// grows, and a force that enters pushes them apart.
    #[track_caller]
    pub fn line_port(&mut self, name: &str, a: (BodyId, Vector), b: (BodyId, Vector)) {
        let ends = [a, b].map(|(body, point)| (body.0, point));
        self.add_port(name, PortKind::Line { ends }, self.here());
    }

    fn add_port(&mut self, name: &str, kind: PortKind, origin: Origin) {
        self.ports.push(Port { name: name.into(), kind, origin });
    }

    /// Records place and velocity of a point of a body, along the axes of the
    /// ground, as the variables `name.x` to `name.vz`.
    #[track_caller]
    pub fn observe(&mut self, name: &str, body: BodyId, point: Vector) {
        let origin = self.here();
        let accelerates = false;
        self.probes.push(Probe { name: name.into(), body: body.0, point, accelerates, origin });
    }

    /// Records also the acceleration of the point, as `name.ax` to `name.az`.
    /// It is that of the motion; at rest it is zero.
    #[track_caller]
    pub fn sense(&mut self, name: &str, body: BodyId, point: Vector) {
        let origin = self.here();
        let accelerates = true;
        self.probes.push(Probe { name: name.into(), body: body.0, point, accelerates, origin });
    }

    /// Records the force and the torque that the parent of a joint exerts on
    /// the child through it, as `name.fx` to `name.tz`. They act at the place of
    /// the joint on the parent and are given along the axes that the joint has
    /// there. What springs, motors and drives do in the joint is part of them.
    #[track_caller]
    pub fn sense_force(&mut self, name: &str, joint: JointId) {
        let origin = self.here();
        self.gauges.push(Gauge { name: name.into(), joint: joint.0, origin });
    }

    /// The body with a name.
    #[must_use]
    pub fn find_body(&self, name: &str) -> Option<BodyId> {
        self.bodies.iter().position(|body| body.name == name).map(BodyId)
    }

    /// The joint with a name.
    #[must_use]
    pub fn find_joint(&self, name: &str) -> Option<JointId> {
        self.joints.iter().position(|joint| joint.name == name).map(JointId)
    }

    /// The description of a joint.
    #[must_use]
    pub fn joint_of(&self, joint: JointId) -> Option<&Joint> {
        self.joints.get(joint.0).map(|own| &own.joint)
    }

    /// Changes a joint, such as its start or its damping.
    pub fn joint_mut(&mut self, joint: JointId) -> Option<&mut Joint> {
        self.joints.get_mut(joint.0).map(|own| &mut own.joint)
    }

    /// The segments that drives move, with their drives.
    pub(crate) fn driven<'a>(
        &'a self,
        layout: &'a Layout,
    ) -> impl Iterator<Item = (&'a Segment, &'a Drive)> {
        let segment = |drive: &Drive| layout.joints[drive.joint].start + drive.motion;
        self.drives.iter().map(move |drive| (&layout.segments[segment(drive)], drive))
    }

    /// The names of the joints, in the order in which they were added.
    pub fn joints(&self) -> impl Iterator<Item = (JointId, &str)> {
        self.joints.iter().enumerate().map(|(k, joint)| (JointId(k), joint.name.as_str()))
    }

    /// The names and mass properties of the bodies without the ground, in the
    /// order in which they were added.
    pub fn bodies(&self) -> impl Iterator<Item = (BodyId, &str, &MassProperties)> {
        let own = self.bodies.iter().enumerate().skip(1);
        own.map(|(k, body)| (BodyId(k), body.name.as_str(), &body.mass))
    }

    /// What is probably wrong, such as parts of a file that were left out.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// All names with the places where they were given.
    fn names(&self) -> Vec<(&str, &Origin)> {
        let bodies = self.bodies.iter().map(|body| (body.name.as_str(), &body.origin));
        let joints = self.joints.iter().map(|joint| (joint.name.as_str(), &joint.origin));
        let closings = self.closings.iter().map(|own| (own.name(), own.origin()));
        let touches = self.touches.iter().map(|touch| (touch.name.as_str(), &touch.origin));
        let waters = self.waters.iter().map(|own| (own.name.as_str(), &own.origin));
        let probes = self.probes.iter().map(|probe| (probe.name.as_str(), &probe.origin));
        let gauges = self.gauges.iter().map(|own| (own.name.as_str(), &own.origin));
        let acting = closings.chain(touches).chain(waters);
        bodies.chain(joints).chain(acting).chain(probes).chain(gauges).collect()
    }

    /// Everything that is wrong with the description itself.
    pub(crate) fn mistakes(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        if !self.gravity.iter().all(|x| x.is_finite()) {
            found.push(invalid("gravity is not a finite vector", &self.origin));
        }
        self.check_names(&mut found);
        for own in &self.beams {
            let text = |problem| format!("the beam `{}` is impossible: {problem}", own.name);
            found.extend(own.beam.problem().map(|own_text| invalid(&text(own_text), &own.origin)));
            found.extend(self.replaced_sections(own));
        }
        for (index, body) in self.bodies.iter().enumerate() {
            // A beam reports its own problems.
            let plate = |own: &Chain| part(own.body, own.beam.count() + 1).contains(&index);
            if self.beams.iter().any(|own| plate(own) && own.beam.problem().is_some()) {
                continue;
            }
            let own = body.mass.problem();
            found.extend(own.map(|text| {
                invalid(&format!("the body `{}` is impossible: {text}", body.name), &body.origin)
            }));
            for (solid, color) in &body.looks {
                found.extend(self.solid_problem(solid, &body.origin));
                if !color.iter().all(|part| (0.0..=1.0).contains(part)) {
                    let text = format!("a colour of `{}` is not between 0 and 1", body.name);
                    found.push(invalid(&text, &body.origin));
                }
            }
        }
        for connection in &self.joints {
            self.check_connection(connection, &mut found);
            check_joint(connection, &mut found);
        }
        self.check_closings(&mut found);
        for touch in &self.touches {
            for (body, solid) in touch.bodies.into_iter().zip(&touch.solids) {
                found.extend(self.missing_body(body, &touch.origin));
                found.extend(self.solid_problem(solid, &touch.origin));
            }
            found.extend(touch.contact.problem().map(|text| {
                invalid(&format!("the contact `{}`: {text}", touch.name), &touch.origin)
            }));
        }
        if self.waters.is_missing() {
            let text = "this build of the engine has no parts for water";
            let help = "build it with the feature `water`; in a browser, the page loads an engine \
                        that has them";
            found
                .push(Diagnostic::error("not-in-this-build", text).at(&self.origin, "").help(help));
        }
        self.check_waters(&mut found);
        self.check_ports(&mut found);
        self.check_drives(&mut found);
        for probe in &self.probes {
            found.extend(self.missing_body(probe.body, &probe.origin));
            if !probe.point.iter().all(|x| x.is_finite()) {
                found.push(invalid("the point is not finite", &probe.origin));
            }
        }
        found
    }

    /// Sections of a beam that became other joints. What acts in a section needs
    /// all its motions.
    fn replaced_sections(&self, own: &Chain) -> impl Iterator<Item = Diagnostic> {
        let section = Joint::elastic(own.beam.elastic(1.0), own.beam.step(1.0));
        let same = move |joint: &Joint| {
            // Impossible beams have undefined numbers, and are reported anyway.
            joint.kind == section.kind
                && joint.elastic.is_some()
                && joint.on_child == section.on_child
                && (joint.on_parent == section.on_parent || !section.on_parent.is_finite())
        };
        self.joints[own.joints()].iter().filter(move |joint| !same(&joint.joint)).map(|joint| {
            let text = format!("`{}` is a section of the beam `{}`", joint.name, own.name);
            let help = "it can have another start, but not become another joint";
            invalid(&format!("{text} and was replaced"), &joint.origin).help(help)
        })
    }

    fn check_names(&self, found: &mut Vec<Diagnostic>) {
        // A port may have the name of its joint.
        let mut known: BTreeMap<&str, &Origin> = BTreeMap::new();
        let ports = self.ports.iter().map(|port| (port.name.as_str(), &port.origin));
        let mut ports_known: BTreeMap<&str, &Origin> = BTreeMap::new();
        let all = self.names().into_iter().map(|own| (own, false));
        for ((name, origin), port) in all.chain(ports.map(|own| (own, true))) {
            if !is_name(name) {
                let text = format!("`{name}` is not a valid name");
                let help = "use letters, digits and `_`, not starting with a digit";
                found.push(
                    Diagnostic::error("invalid-name", text).at(origin, "given here").help(help),
                );
            }
            let list = if port { &mut ports_known } else { &mut known };
            if let Some(first) = list.insert(name, origin) {
                let text = format!("`{name}` is used twice");
                found.push(
                    Diagnostic::error("duplicate-name", text)
                        .at(first, "first used here")
                        .at(origin, "used again here"),
                );
            }
        }
    }

    fn missing_body(&self, body: usize, origin: &Origin) -> Option<Diagnostic> {
        let text = "this body belongs to another mechanism";
        (body >= self.bodies.len()).then(|| invalid(text, origin))
    }

    fn missing_joint(&self, joint: usize, origin: &Origin) -> Option<Diagnostic> {
        let text = "this joint belongs to another mechanism";
        (joint >= self.joints.len()).then(|| invalid(text, origin))
    }

    fn solid_problem(&self, solid: &Solid, origin: &Origin) -> Option<Diagnostic> {
        if !solid.frame.is_finite() {
            return Some(invalid("the place of a shape is not finite", origin));
        }
        solid.shape.problem().map(|text| {
            Diagnostic::error("invalid-shape", format!("{text}, in `{}`", self.name))
                .at(origin, "given here")
        })
    }

    fn check_connection(&self, own: &Connection, found: &mut Vec<Diagnostic>) {
        let Connection { name, parent, child, joint, origin } = own;
        found.extend(self.missing_body(*parent, origin));
        found.extend(self.missing_body(*child, origin));
        if parent == child {
            found.push(invalid(&format!("`{name}` connects a body to itself"), origin));
        }
        if !(joint.on_parent.is_finite() && joint.on_child.is_finite()) {
            found.push(invalid(&format!("the place of `{name}` is not finite"), origin));
        }
        let axes: Vec<Option<Vector>> = joint.kind.axes().iter().map(unit).collect();
        if axes.iter().any(Option::is_none) {
            found.push(invalid(&format!("an axis of `{name}` has no direction"), origin));
        }
        if let [Some(a), Some(b)] = axes[..]
            && length(&crate::math::cross(&a, &b)) < 1e-6
        {
            let text = format!("the two axes of `{name}` are parallel");
            found.push(invalid(&text, origin).help("a revolute joint turns about one axis"));
        }
    }

    fn check_closings(&self, found: &mut Vec<Diagnostic>) {
        for closing in &self.closings {
            match closing {
                Closing::Joint(own) => {
                    self.check_connection(own, found);
                    let plain = own.joint.laws.iter().all(|law| *law == crate::Law::default())
                        && own.joint.position.is_none()
                        && own.joint.velocity.is_none();
                    if !plain {
                        let text = format!("`{}` closes a loop and has a law or a start", own.name);
                        let help = "give it to one of the other joints, or cut the loop elsewhere";
                        found.push(invalid(&text, &own.origin).help(help));
                    }
                    if own.joint.kind == JointKind::Curve {
                        let text = format!("`{}` cannot close a loop", own.name);
                        let help = "use `follow` to keep a point on a curve";
                        found.push(invalid(&text, &own.origin).help(help));
                    }
                    if own.joint.kind == JointKind::Free {
                        let text = format!("`{}` is free and closes nothing", own.name);
                        found.push(invalid(&text, &own.origin));
                    }
                }
                Closing::Rod { name, ends, length, origin } => {
                    for (body, point) in ends {
                        found.extend(self.missing_body(*body, origin));
                        if !point.iter().all(|x| x.is_finite()) {
                            found.push(invalid("the point is not finite", origin));
                        }
                    }
                    if !(*length > 0.0 && length.is_finite()) {
                        found.push(invalid(
                            &format!("the length of `{name}` is not positive"),
                            origin,
                        ));
                    }
                }
                Closing::Cable { name, cable, origin } => {
                    for support in &cable.supports {
                        found.extend(self.missing_body(support.body, origin));
                    }
                    for (joint, _) in &cable.drums {
                        found.extend(self.missing_joint(*joint, origin));
                        let kind = self.joints.get(*joint).map(|own| own.joint.kind);
                        if kind.is_some_and(|kind| !matches!(kind, JointKind::Revolute(_))) {
                            let text = format!("a drum of `{name}` is not in a revolute joint");
                            found.push(invalid(&text, origin));
                        }
                    }
                    found.extend(
                        cable
                            .problem()
                            .map(|text| invalid(&format!("the cable `{name}` {text}"), origin)),
                    );
                }
                Closing::Gear { name, motions, ratio, offset, origin } => {
                    let screw = motions[0].0 == motions[1].0 && motions[0] != motions[1];
                    if screw
                        && let Some(own) = self.joints.get(motions[0].0)
                        && !matches!(own.joint.kind, JointKind::Cylindrical(_))
                    {
                        let text = format!("the screw `{}` needs a cylindrical joint", own.name);
                        found.push(invalid(&text, origin));
                    }
                    for (joint, _) in motions {
                        let joint = *joint;
                        found.extend(self.missing_joint(joint, origin));
                        if motions[0].0 != motions[1].0
                            && self.joints.get(joint).is_some_and(|j| j.joint.kind.freedom() != 1)
                        {
                            let own = &self.joints[joint].name;
                            let text =
                                format!("`{name}` needs joints with one motion, not `{own}`");
                            found.push(invalid(&text, origin));
                        }
                    }
                    if !(ratio.is_finite() && offset.is_finite()) || motions[0] == motions[1] {
                        let text = format!("`{name}` needs two joints and finite numbers");
                        found.push(invalid(&text, origin));
                    }
                }
            }
        }
    }

    /// Drives and sensors in joints.
    fn check_drives(&self, found: &mut Vec<Diagnostic>) {
        for gauge in &self.gauges {
            found.extend(self.missing_joint(gauge.joint, &gauge.origin));
        }
        for (index, drive) in self.drives.iter().enumerate() {
            found.extend(self.missing_joint(drive.joint, &drive.origin));
            let Some(own) = self.joints.get(drive.joint) else { continue };
            let motions = own.joint.kind.motions();
            if motions.get(drive.motion).is_none_or(|motion| motion.sizes().1 != 1) {
                let text = format!("`{}` has no single motion {} to drive", own.name, drive.motion);
                found.push(invalid(&text, &drive.origin).help("count motions from zero"));
            }
            let same = |other: &&Drive| (other.joint, other.motion) == (drive.joint, drive.motion);
            if let Some(first) = self.drives[..index].iter().find(same) {
                let text = format!("a motion of `{}` is given twice", own.name);
                let error = Diagnostic::error("invalid-mechanism", text);
                found.push(error.at(&first.origin, "first here").at(&drive.origin, "and here"));
            }
            if drive.start.is_some_and(|start| !start.iter().all(|x| x.is_finite())) {
                let text = format!("the motion of `{}` is not finite at the start", own.name);
                found.push(invalid(&text, &drive.origin));
            }
        }
    }

    fn check_ports(&self, found: &mut Vec<Diagnostic>) {
        for Port { name, kind, origin } in &self.ports {
            let directed = |v: &Vector| unit(v).is_some();
            let finite = |v: &Vector| v.iter().all(|x| x.is_finite());
            let good = match kind {
                PortKind::Joint { joint, motion } => {
                    found.extend(self.missing_joint(*joint, origin));
                    let Some(own) = self.joints.get(*joint) else { continue };
                    let motions = own.joint.kind.motions();
                    let single = motions.get(*motion).is_some_and(|m| m.sizes().1 == 1);
                    if !single {
                        let text =
                            format!("`{}` has no single motion {motion} for a port", own.name);
                        let help = "count motions from zero; a ball has none, use `spin_port`";
                        found.push(invalid(&text, origin).help(help));
                    }
                    true
                }
                PortKind::Spin { body, axis } => {
                    found.extend(self.missing_body(*body, origin));
                    directed(axis)
                }
                PortKind::Push { body, point, direction } => {
                    found.extend(self.missing_body(*body, origin));
                    finite(point) && directed(direction)
                }
                PortKind::Line { ends } => {
                    for (body, _) in ends {
                        found.extend(self.missing_body(*body, origin));
                    }
                    ends.iter().all(|(_, point)| finite(point)) && ends[0].0 != ends[1].0
                }
            };
            if !good {
                let text = format!("the port `{name}` has no point, axis or direction to act on");
                found.push(invalid(&text, origin));
            }
        }
    }
}

pub(crate) fn invalid(text: &str, origin: &Origin) -> Diagnostic {
    Diagnostic::error("invalid-mechanism", text).at(origin, "given here")
}

/// Whether other languages can use this as a name.
pub(crate) fn is_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Which numbers of a list belong to something.
pub(crate) fn part(first: usize, count: usize) -> Range<usize> {
    first..first + count
}

/// What is wrong with the numbers of a joint.
fn check_joint(own: &Connection, found: &mut Vec<Diagnostic>) {
    let Connection { name, joint, origin, child, .. } = own;
    if *child == BodyId::GROUND.0 {
        let text = format!("`{name}` has the ground as its child");
        found.push(invalid(&text, origin).help("exchange parent and child"));
    }
    if let Some(problem) = joint.curve.as_ref().and_then(|curve| curve.problem()) {
        found.push(invalid(&format!("the curve of `{name}` {problem}"), origin));
    }
    let sizes: Vec<(usize, usize)> = joint.kind.motions().into_iter().map(Motion::sizes).collect();
    let count = |own: &Option<Vec<f64>>, wanted: usize, what: &str| {
        let given = own.as_ref()?;
        let fits = given.len() == wanted && given.iter().all(|x| x.is_finite());
        let text = format!("`{name}` needs {wanted} finite numbers as its {what}");
        (!fits).then(|| invalid(&text, origin))
    };
    found.extend(count(&joint.position, sizes.iter().map(|s| s.0).sum(), "start"));
    if let (Some(own), Some(Motion::Ball)) = (&joint.position, joint.kind.motions().last())
        && own.len() >= 4
        && !is_turn(&own[own.len() - 4..])
    {
        let text = format!("the quaternion at the start of `{name}` has no usable length");
        found.push(invalid(&text, origin).help("`1, 0, 0, 0` is no turn"));
    }
    found.extend(count(&joint.velocity, sizes.iter().map(|s| s.1).sum(), "velocity"));
    for law in &joint.laws {
        let mut parts = vec![law.stiffness, law.damping, law.friction];
        parts.extend(law.limits.iter().flat_map(|l| [l.stiffness, l.braking]));
        if !(parts.iter().all(|x| *x >= 0.0 && x.is_finite()) && law.rest.is_finite()) {
            let text = format!("stiffness, damping and friction of `{name}` must not be negative");
            found.push(invalid(&text, origin));
        }
        if law.limits.is_some_and(|l| l.lower.is_nan() || l.upper.is_nan() || l.lower > l.upper) {
            let text = format!("the lower limit of `{name}` is above the upper one");
            found.push(invalid(&text, origin));
        }
    }
}
