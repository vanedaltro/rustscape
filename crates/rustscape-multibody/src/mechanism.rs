//! The description of a mechanism.

use std::collections::BTreeMap;
use std::ops::Range;

use rustscape_ir::{Diagnostic, Origin};

use crate::contact::{Contact, Shape};
use crate::joint::{Joint, JointKind, Motion};
use crate::mass::MassProperties;
use crate::math::{Frame, Vector, is_turn, length, unit};

/// A body of a mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BodyId(pub(crate) usize);

impl BodyId {
    /// What does not move.
    pub const GROUND: Self = Self(0);
}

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
    Gear { name: String, driven: usize, driver: usize, ratio: f64, offset: f64, origin: Origin },
}

impl Closing {
    pub fn name(&self) -> &str {
        match self {
            Self::Joint(connection) => &connection.name,
            Self::Rod { name, .. } | Self::Gear { name, .. } => name,
        }
    }

    pub fn origin(&self) -> &Origin {
        match self {
            Self::Joint(connection) => &connection.origin,
            Self::Rod { origin, .. } | Self::Gear { origin, .. } => origin,
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Touch {
    pub name: String,
    pub bodies: [usize; 2],
    pub solids: [Solid; 2],
    pub contact: Contact,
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
    pub(crate) joints: Vec<Connection>,
    pub(crate) closings: Vec<Closing>,
    pub(crate) touches: Vec<Touch>,
    pub(crate) ports: Vec<Port>,
    pub(crate) probes: Vec<Probe>,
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
            joints: Vec::new(),
            closings: Vec::new(),
            touches: Vec::new(),
            ports: Vec::new(),
            probes: Vec::new(),
            warnings: Vec::new(),
            origin: Origin::caller(),
            place: None,
        }
    }

    #[track_caller]
    fn here(&self) -> Origin {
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
        let (name, driven) = (name.into(), joint.0);
        self.closings.push(Closing::Gear { name, driven, driver: by.0, ratio, offset, origin });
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
        self.touches.push(Touch { name: name.into(), bodies, solids, contact, origin });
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
        self.probes.push(Probe { name: name.into(), body: body.0, point, origin });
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
        let probes = self.probes.iter().map(|probe| (probe.name.as_str(), &probe.origin));
        bodies.chain(joints).chain(closings).chain(touches).chain(probes).collect()
    }

    /// Everything that is wrong with the description itself.
    pub(crate) fn mistakes(&self) -> Vec<Diagnostic> {
        let mut found = Vec::new();
        if !self.gravity.iter().all(|x| x.is_finite()) {
            found.push(invalid("gravity is not a finite vector", &self.origin));
        }
        self.check_names(&mut found);
        for body in &self.bodies {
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
        self.check_ports(&mut found);
        for probe in &self.probes {
            found.extend(self.missing_body(probe.body, &probe.origin));
            if !probe.point.iter().all(|x| x.is_finite()) {
                found.push(invalid("the point is not finite", &probe.origin));
            }
        }
        found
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
                Closing::Gear { name, driven, driver, ratio, offset, origin } => {
                    for joint in [*driven, *driver] {
                        found.extend(self.missing_joint(joint, origin));
                        if self.joints.get(joint).is_some_and(|j| j.joint.kind.freedom() != 1) {
                            let own = &self.joints[joint].name;
                            let text =
                                format!("`{name}` needs joints with one motion, not `{own}`");
                            found.push(invalid(&text, origin));
                        }
                    }
                    if !(ratio.is_finite() && offset.is_finite()) || driven == driver {
                        let text = format!("`{name}` needs two joints and finite numbers");
                        found.push(invalid(&text, origin));
                    }
                }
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
