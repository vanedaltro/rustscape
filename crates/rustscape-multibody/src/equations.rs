//! A mechanism as a component of the equation model.
//!
//! The equations are those of Newton and Euler for each segment. The velocity,
//! acceleration and load of a segment are variables of their own, which refer
//! only to neighbours in the tree. The matrix that the solver factors is then
//! sparse, and eliminating it from the ends of the tree towards the ground is
//! what the articulated-body algorithm does. Its cost grows linearly with the
//! number of bodies. Motors, springs and closed loops add entries to the same
//! matrix, so everything is solved together.

use std::collections::HashMap;
use std::sync::Arc;

use rustscape_ir::{
    Action, BinaryOp, Component, ComponentBuilder, Diagnostic, DomainBuilder, DomainId, Expr,
    ExprKind, Library, NodeRef, Origin, Priority, Shape, Trigger, UnaryOp,
};
use rustscape_units::Unit;

use crate::assembled::{Assembled, State};
use crate::balance::Balance;
use crate::dynamics::{Naming, Quantity, accelerations, frames, loads, velocities};
use crate::joint::Motion;
use crate::lines::{Hung, hanging, hanging_at_start};
use crate::math::{Frame, Spatial, quaternion_product};
use crate::mechanism::PortKind;
use crate::mooring::{held, left};
use crate::sea::{Seen, flows, remembering};
use crate::symbol::Symbol;
use crate::water::{Water, Wet, afloat, still};
use crate::world::{self, Access};

/// How fast the length of a quaternion returns to one, in 1/s. It has no
/// influence on the orientation.
const NORMALISING: f64 = 1.0;

/// The domains of the ports of a mechanism, in a library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Domains {
    /// A domain with an angular velocity as its first across variable and a
    /// torque as its first through variable.
    pub rotational: DomainId,
    /// The same with a velocity and a force.
    pub translational: DomainId,
}

impl Domains {
    /// Adds two domains to a library that does not have them yet, for programs
    /// without the built-in library.
    ///
    /// # Errors
    ///
    /// Never for a library with the standard units.
    pub fn define(library: &mut Library) -> Result<Self, Diagnostic> {
        let mut add = |name: &str, across: [&str; 2], through: [&str; 2]| {
            let mut domain = DomainBuilder::new(library, name);
            domain.across(across[0], across[1], Shape::SCALAR)?;
            domain.through(through[0], through[1], Shape::SCALAR)?;
            let domain = domain.finish()?;
            Ok::<_, Diagnostic>(library.add_domain(domain))
        };
        Ok(Self {
            rotational: add("rotational", ["w", "rad/s"], ["t", "N*m"])?,
            translational: add("translational", ["v", "m/s"], ["f", "N"])?,
        })
    }
}

/// Where the nodes of ports come from.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Nodes<'a> {
    /// They are added with these domains.
    New(Domains),
    /// The component has them, in the order of the ports.
    Known(&'a [(NodeRef, DomainId)]),
}

/// The same for one port.
#[derive(Debug, Clone, Copy)]
enum Node {
    New(Domains),
    Known(NodeRef, DomainId),
}

impl Nodes<'_> {
    fn at(self, port: usize) -> Node {
        match self {
            Self::New(domains) => Node::New(domains),
            Self::Known(list) => Node::Known(list[port].0, list[port].1),
        }
    }
}

/// The unit and the typical size of a variable.
#[derive(Debug, Clone, Copy)]
struct Kind {
    unit: &'static str,
    nominal: f64,
}

/// Collects the values of all named results, as first guesses.
struct Recorder<'a> {
    names: &'a Names,
    values: HashMap<String, f64>,
}

/// How the parts of a segment and of a contact are called.
struct Names {
    segments: Vec<String>,
    contacts: Vec<String>,
    joints: Vec<String>,
    /// How many points each contact has.
    points: Vec<usize>,
}

const AXES: [&str; 3] = ["x", "y", "z"];

impl Names {
    fn new(own: &Assembled) -> Self {
        let segments = own.layout.segments.iter().map(|segment| {
            let joint = &own.mechanism.joints[segment.joint].name;
            match own.layout.joints[segment.joint].len() {
                1 => joint.clone(),
                _ => format!("{joint}.{}", segment.index + 1),
            }
        });
        let touches = &own.mechanism.touches;
        let count = |touch: &crate::mechanism::Touch| {
            touch.way.as_ref().map_or(0, crate::contact::Way::count)
        };
        Self {
            segments: segments.collect(),
            contacts: touches.iter().map(|touch| touch.name.clone()).collect(),
            points: touches.iter().map(count).collect(),
            joints: own.mechanism.joints.iter().map(|joint| joint.name.clone()).collect(),
        }
    }

    fn section(&self, joint: usize, what: &str) -> String {
        format!("{}.{what}", self.joints[joint])
    }

    /// Names with `#` are internal and do not appear in results.
    fn spatial(&self, segment: usize, what: Quantity) -> [String; 6] {
        let own = &self.segments[segment];
        let [a, b] = match what {
            Quantity::Velocity => ["w", "v"],
            Quantity::Acceleration => ["dw", "dv"],
            Quantity::Load => ["t", "f"],
        };
        std::array::from_fn(|k| format!("{own}.#{}{}", if k < 3 { a } else { b }, AXES[k % 3]))
    }

    fn pose(&self, segment: usize) -> ([String; 3], [[String; 3]; 3]) {
        let own = &self.segments[segment];
        let axis = |i: usize, k: usize| format!("{own}.#r{}{}", AXES[i], AXES[k]);
        (
            std::array::from_fn(|i| format!("{own}.#{}", AXES[i])),
            std::array::from_fn(|i| std::array::from_fn(|k| axis(i, k))),
        )
    }

    fn motion(&self, segment: usize) -> [String; 6] {
        let own = &self.segments[segment];
        std::array::from_fn(|k| format!("{own}.#g{}{}", if k < 3 { "w" } else { "v" }, AXES[k % 3]))
    }

    fn contact(&self, contact: usize, point: usize, what: &str) -> String {
        let own = &self.contacts[contact];
        if self.points[contact] == 1 {
            format!("{own}.{what}")
        } else {
            format!("{own}.{what}{}", point + 1)
        }
    }
}

impl Naming<f64> for Recorder<'_> {
    fn spatial(&mut self, segment: usize, what: Quantity, value: Spatial) -> Spatial {
        self.values.extend(self.names.spatial(segment, what).into_iter().zip(value.to_array()));
        value
    }
    fn pose(&mut self, segment: usize, value: Frame) -> Frame {
        let (place, axes) = self.names.pose(segment);
        self.values.extend(place.into_iter().zip(value.position));
        let entries = axes.into_iter().flatten().zip(value.rotation.into_iter().flatten());
        self.values.extend(entries);
        value
    }
    fn motion(&mut self, segment: usize, value: Spatial) -> Spatial {
        self.values.extend(self.names.motion(segment).into_iter().zip(value.to_array()));
        value
    }
    fn contact(&mut self, contact: usize, point: usize, what: &str, value: f64) -> f64 {
        self.values.insert(self.names.contact(contact, point, what), value);
        value
    }
    fn section(&mut self, joint: usize, what: &'static str, value: f64) -> f64 {
        self.values.insert(self.names.section(joint, what), value);
        value
    }
}

/// Typical sizes in one mechanism.
#[derive(Debug, Clone, Copy)]
struct Sizes {
    length: f64,
    acceleration: f64,
    force: f64,
}

/// Writes equations into a component.
struct Writer<'a, 'l> {
    c: &'a mut ComponentBuilder<'l>,
    library: &'l Library,
    /// Variables that the component has already.
    known: &'a HashMap<String, Expr>,
    /// The variables of the positions.
    places: Vec<Option<Expr>>,
    names: &'a Names,
    /// For each segment, contact and so on, where it was described.
    segments: Vec<Origin>,
    contacts: Vec<Origin>,
    joints: Vec<Origin>,
    first: HashMap<String, f64>,
    /// Segments that only pass on what they get, which need no variables.
    light: Vec<bool>,
    sizes: Sizes,
    failure: Option<Diagnostic>,
}

type Built<T> = Result<T, Diagnostic>;

/// Something in the graph of a component as a plain number.
fn plain(kept: &Expr, origin: &Origin) -> Expr {
    match kept.kind() {
        ExprKind::Kept(id, _, boolean) => {
            Expr::new(ExprKind::Kept(*id, Unit::one(), *boolean), origin.clone())
        }
        _ => kept.clone(),
    }
}

impl Writer<'_, '_> {
    fn atom(&mut self, expr: &Expr, origin: &Origin) -> Built<Symbol> {
        Ok(Symbol::Atom(plain(&self.c.keep(expr)?, origin)))
    }

    /// Declares a variable and gives it as a plain number.
    fn variable(&mut self, name: &str, kind: Kind, origin: &Origin) -> Built<(Expr, Symbol)> {
        self.c.locate(origin);
        let variable = match self.known.get(name) {
            Some(known) => known.clone(),
            None => self.c.variable(name, kind.unit)?,
        };
        self.c.nominal(&variable, kind.nominal)?;
        if let Some(value) = self.first.get(name).filter(|value| value.is_finite()) {
            self.c.initial(&variable, Expr::quantity(*value, kind.unit), Priority::None)?;
        }
        let symbol = self.atom(&variable, origin)?;
        Ok((variable, symbol))
    }

    fn equation(&mut self, left: &Symbol, right: &Symbol, origin: &Origin) -> Built<()> {
        // Adding an expression to the graph also fixes the place of a message.
        let left = self.c.keep(&left.expr())?;
        let right = self.c.keep(&right.expr())?;
        self.c.equation(plain(&left, origin), plain(&right, origin))
    }

    /// Gives an expression a variable of its own, unless it is one already.
    fn define(&mut self, name: &str, kind: Kind, value: &Symbol, origin: &Origin) -> Built<Symbol> {
        if !matches!(value, Symbol::Term(_)) {
            return Ok(value.clone());
        }
        let (_, symbol) = self.variable(name, kind, origin)?;
        self.equation(&symbol, value, origin)?;
        Ok(symbol)
    }

    fn named(&mut self, name: &str, kind: Kind, value: Symbol, origin: &Origin) -> Symbol {
        if self.failure.is_some() {
            return value;
        }
        self.define(name, kind, &value, origin).unwrap_or_else(|error| {
            self.failure = Some(error);
            value
        })
    }

    fn six(
        &mut self,
        names: &[String; 6],
        kinds: [Kind; 2],
        value: Spatial<Symbol>,
        origin: &Origin,
    ) -> Spatial<Symbol> {
        let mut part = |first: usize, kind: Kind, list: [Symbol; 3]| {
            let mut index = first;
            list.map(|own| {
                index += 1;
                self.named(&names[index - 1], kind, own, origin)
            })
        };
        Spatial {
            angular: part(0, kinds[0], value.angular),
            linear: part(3, kinds[1], value.linear),
        }
    }

    /// Warns the first time that a number is above zero.
    fn warn_once(&mut self, wet: &Wet, name: &str, beyond: &Symbol, text: &str) -> Built<()> {
        if matches!(beyond, Symbol::Number(_)) {
            return Ok(());
        }
        // Waves move a body there again and again, but one warning is enough.
        self.c.locate(&wet.origin);
        let far = self.c.discrete(&format!("{}.#{name}", wet.name), "1", 0.0)?;
        let beyond = self.c.keep(&beyond.expr().combine(BinaryOp::Greater, 0.0))?;
        let at_start = beyond.clone().select(1.0, 0.0);
        self.c.clause_from_start(&[
            (Trigger::Start, &[(&far, at_start)]),
            (Trigger::BecomesTrue(beyond), &[(&far, Expr::from(1.0))]),
        ])?;
        let near = far.combine(BinaryOp::Less, 0.5).quiet();
        let near = Expr::new(near.kind().clone(), wet.origin.clone());
        self.c.assert(near, text, Action::Warn)
    }

    /// Makes the states of the masses of a line. Returns them and their
    /// derivatives.
    fn strung(&mut self, wet: &Wet, start: &[f64]) -> Built<(Vec<Symbol>, Vec<Symbol>)> {
        let (mut states, mut slopes) = (Vec::new(), Vec::new());
        for (k, value) in start.iter().enumerate() {
            let (axis, number) = (AXES[k % 3], k / 6 + 1);
            let (name, kind) = if k % 6 < 3 {
                (format!("{}.{axis}{number}", wet.name), LENGTH)
            } else {
                (format!("{}.#v{axis}{number}", wet.name), SPEED[1])
            };
            let (own, symbol) = self.variable(&name, kind, &wet.origin)?;
            self.c.initial(&own, Expr::quantity(*value, kind.unit), Priority::High)?;
            slopes.push(self.atom(&own.der(), &wet.origin)?);
            states.push(symbol);
        }
        Ok((states, slopes))
    }

    fn done(&mut self) -> Built<()> {
        self.failure.take().map_or(Ok(()), Err)
    }

    /// Kinds of a moment and a force, of angular and linear velocity.
    fn load(&self) -> [Kind; 2] {
        let Sizes { length, force, .. } = self.sizes;
        [Kind { unit: "N*m", nominal: length * force }, Kind { unit: "N", nominal: force }]
    }
}

/// How far pulleys may leave their common plane without a warning, as a part of
/// the size of the mechanism.
const UNEVEN: f64 = 1e-3;

const SPEED: [Kind; 2] = [Kind { unit: "rad/s", nominal: 1.0 }, Kind { unit: "m/s", nominal: 1.0 }];
const LENGTH: Kind = Kind { unit: "m", nominal: 1.0 };
const RATIO: Kind = Kind { unit: "1", nominal: 1.0 };

impl Naming<Symbol> for Writer<'_, '_> {
    fn spatial(
        &mut self,
        segment: usize,
        what: Quantity,
        value: Spatial<Symbol>,
    ) -> Spatial<Symbol> {
        if self.light[segment] {
            return value;
        }
        let kinds = match what {
            Quantity::Velocity => SPEED,
            Quantity::Acceleration => {
                let Sizes { length, acceleration, .. } = self.sizes;
                [
                    Kind { unit: "rad/s^2", nominal: acceleration / length },
                    Kind { unit: "m/s^2", nominal: acceleration },
                ]
            }
            Quantity::Load => self.load(),
        };
        let origin = self.segments[segment].clone();
        self.six(&self.names.spatial(segment, what), kinds, value, &origin)
    }

    fn pose(&mut self, segment: usize, value: Frame<Symbol>) -> Frame<Symbol> {
        let origin = self.segments[segment].clone();
        let (place, axes) = self.names.pose(segment);
        let mut place = place.iter();
        let position = value.position.map(|own| {
            let name = place.next().map_or("", String::as_str);
            self.named(name, LENGTH, own, &origin)
        });
        let mut axes = axes.iter().flatten();
        let rotation = value.rotation.map(|row| {
            row.map(|own| {
                let name = axes.next().map_or("", String::as_str);
                self.named(name, RATIO, own, &origin)
            })
        });
        Frame { position, rotation }
    }

    fn motion(&mut self, segment: usize, value: Spatial<Symbol>) -> Spatial<Symbol> {
        let origin = self.segments[segment].clone();
        self.six(&self.names.motion(segment), SPEED, value, &origin)
    }

    fn contact(&mut self, contact: usize, point: usize, what: &str, value: Symbol) -> Symbol {
        let kind = match what.get(..2) {
            Some("ga" | "#p") => LENGTH,
            Some("#r") => RATIO,
            Some("#w") => SPEED[0],
            Some("#v") => SPEED[1],
            Some("#t") => self.load()[0],
            _ => self.load()[1],
        };
        let origin = self.contacts[contact].clone();
        // What was only kept so far gets its variable here.
        let value = if let Symbol::Atom(own) = value { Symbol::Term(own) } else { value };
        self.named(&self.names.contact(contact, point, what), kind, value, &origin)
    }

    fn section(&mut self, joint: usize, what: &'static str, value: Symbol) -> Symbol {
        let kind = self.load()[usize::from(what.starts_with('f'))];
        let origin = self.joints[joint].clone();
        self.named(&self.names.section(joint, what), kind, value, &origin)
    }

    fn keep(&mut self, value: Symbol) -> Symbol {
        let Symbol::Term(expr) = &value else { return value };
        if self.failure.is_some() {
            return value;
        }
        match self.c.keep(expr) {
            Ok(kept) => Symbol::Atom(plain(&kept, kept.origin())),
            Err(error) => {
                self.failure = Some(error);
                value
            }
        }
    }
}

impl Assembled {
    /// First guesses for the variables, from the start without efforts at the
    /// ports.
    fn guesses(&self, names: &Names) -> HashMap<String, f64> {
        let State { positions, velocities: rates } = self.start();
        let layout = &self.layout;
        let gravity = &self.mechanism.gravity;
        let changes = self.forward_dynamics(&self.start(), &vec![0.0; rates.len()]);
        let changes = changes.unwrap_or_else(|_| vec![0.0; rates.len()]);
        let mut naming = Recorder { names, values: HashMap::new() };
        let frames = frames(layout, &positions);
        let speeds = velocities(layout, &frames, (&positions, &rates), &mut naming);
        let needed = world::needed(&self.mechanism, layout);
        let moving = world::moving(layout, &frames, &speeds, &needed, &mut naming);
        let mut outside = vec![Spatial::zero(); layout.segments.len()];
        for (index, touch) in self.mechanism.touches.iter().enumerate() {
            for (segment, load) in world::touch(index, touch, layout, &moving, &mut naming) {
                outside[segment] = outside[segment].plus(&load);
            }
        }
        for (segment, load) in still(&self.mechanism, layout, &moving, &mut |x| x) {
            outside[segment] = outside[segment].plus(&load);
        }
        let mut states = &self.remembered[..];
        for (_, memory, kept) in remembering(self) {
            let (own, rest) = states.split_at(memory.states());
            let place = (&self.mechanism, layout, kept);
            for (segment, load) in memory.act(place, (&speeds, &moving), own, &mut |x| x).loads {
                outside[segment] = outside[segment].plus(&load);
            }
            states = rest;
        }
        for felt in flows(self, &moving, &0.0, &mut |x| x) {
            for (segment, load) in felt.loads {
                outside[segment] = outside[segment].plus(&load);
            }
            let result = |(name, _, value): (String, Seen, f64)| {
                (format!("{}.{name}", felt.wet.name), value)
            };
            naming.values.extend(felt.seen.into_iter().map(result));
        }
        for (name, own) in hanging_at_start(self, &moving, 0.0) {
            for (segment, load) in own.loads {
                outside[segment] = outside[segment].plus(&load);
            }
            let sizes = [("energy", own.energy), ("power", own.taken)];
            naming.values.extend(sizes.map(|(what, value)| (format!("{name}.{what}"), value)));
            for (k, value) in (1..).zip(own.tensions) {
                naming.values.insert(format!("{name}.tension{k}"), value);
            }
        }
        world::efforts(&self.mechanism, layout, (&positions, &rates), &mut naming);
        let states = (&positions[..], &rates[..], &changes[..]);
        let moved = accelerations(layout, &frames, &speeds, states, gravity, &mut naming);
        loads(layout, &frames, &speeds, &moved, &outside, &mut naming);
        naming.values
    }

    fn sizes(&self) -> Sizes {
        let mass: f64 = self.mechanism.bodies.iter().map(|body| body.mass.mass).sum();
        let gravity = crate::math::length(&self.mechanism.gravity);
        let mass = mass + self.layout.water_mass();
        let mass = if mass > 0.0 { mass } else { 1.0 };
        let touches = self.mechanism.touches.iter();
        let stiffest = touches.fold(0.0_f64, |most, touch| most.max(touch.contact.stiffness));
        // A stop from 1 m/s has a large acceleration. Measured with that of
        // gravity, the rounding of velocities would look like an error where
        // friction makes bodies stick.
        let impact = (stiffest / mass).sqrt();
        // So has a section of a beam: at a strain where many materials yield,
        // the plates would have this one.
        let elastic = self.mechanism.beams.iter().fold(0.0_f64, |most, own| {
            let material = &own.beam.material;
            most.max(1e-3 * material.young / (material.density * own.beam.section()))
        });
        let acceleration = if gravity > 0.0 { gravity } else { 1.0 }.max(impact).max(elastic);
        Sizes { length: self.size, acceleration, force: mass * acceleration }
    }

    /// The mechanism as a component of a library.
    ///
    /// The component has a node for each port. Its variables are positions and
    /// velocities of the joints, such as `elbow.q` in rad and `elbow.w`, places
    /// and velocities of observed points, gaps and forces of contacts, the
    /// reactions in closed loops, and efforts at the ports.
    ///
    /// # Errors
    ///
    /// Fails if a domain does not have a velocity and a force of the right
    /// units.
    pub fn component(&self, library: &Library, domains: &Domains) -> Built<Component> {
        self.with_nodes(library, *domains).map(|(component, _)| component)
    }

    /// The component and the nodes of its ports.
    pub(crate) fn with_nodes(
        &self,
        library: &Library,
        domains: Domains,
    ) -> Built<(Component, Vec<NodeRef>)> {
        let mut c = ComponentBuilder::new(library, &self.mechanism.name);
        c.locate(&self.mechanism.origin);
        let nodes = self.write(&mut c, library, Nodes::New(domains), &HashMap::new())?;
        let mut component = c.finish()?;
        component.warnings.extend(self.warnings().iter().cloned());
        Ok((component, nodes))
    }

    /// Adds the equations to a component, which has some of the variables
    /// already.
    pub(crate) fn write<'l>(
        &self,
        c: &mut ComponentBuilder<'l>,
        library: &'l Library,
        given: Nodes,
        known: &HashMap<String, Expr>,
    ) -> Built<Vec<NodeRef>> {
        let mut nodes = Vec::new();
        let names = Names::new(self);
        let mechanism = &self.mechanism;
        c.permit_any_names();
        c.draw_with(Arc::new(self.clone()));
        let joint_of = |segment: &crate::layout::Segment| &mechanism.joints[segment.joint];
        let mut w = Writer {
            c,
            library,
            known,
            places: vec![None; self.layout.positions],
            names: &names,
            segments: self.layout.segments.iter().map(|s| joint_of(s).origin.clone()).collect(),
            contacts: mechanism.touches.iter().map(|touch| touch.origin.clone()).collect(),
            joints: mechanism.joints.iter().map(|joint| joint.origin.clone()).collect(),
            first: self.guesses(&names),
            light: self.layout.light(),
            sizes: self.sizes(),
            failure: None,
        };
        let (positions, rates, changes) = self.states(&mut w)?;
        let layout = &self.layout;
        let frames = frames(layout, &positions);
        let speeds = velocities(layout, &frames, (&positions, &rates), &mut w);
        let needed = world::needed(mechanism, layout);
        let moving = world::moving(layout, &frames, &speeds, &needed, &mut w);
        let mut outside = vec![Spatial::zero(); layout.segments.len()];
        let mut push = |loads: world::Loads<Symbol>| {
            for (segment, load) in loads {
                outside[segment] = outside[segment].plus(&load);
            }
        };
        // What contacts and the water take from the bodies.
        let (pushes, mut taken) = self.touches(&mut w, &speeds, &moving);
        push(pushes);
        let mut efforts = world::efforts(mechanism, layout, (&positions, &rates), &mut w);
        w.done()?;
        let mut balance = self
            .is_balanced()
            .then(|| self.balance(&frames, (&positions, &rates), &speeds, &efforts, &mut w));
        if !mechanism.waters.is_empty() {
            push(still(mechanism, layout, &moving, &mut |x| w.keep(x)));
            w.done()?;
            let (loads, power) = self.memories(&mut w, &speeds, &moving)?;
            push(loads);
            taken = taken + power;
            let (loads, power) = self.streams(&mut w, &moving)?;
            push(loads);
            taken = taken + power;
            let (stored, power) = self.floats(&mut w, &moving)?;
            taken = taken + power;
            let (loads, lines) = self.lines(&mut w, &moving)?;
            push(loads);
            taken = taken + lines.lost;
            if let Some(own) = &mut balance {
                own.stored = own.stored.clone() + stored + lines.stored;
            }
        }
        for (index, port) in mechanism.ports.iter().enumerate() {
            let access = access(&port.kind, self, &rates, &speeds, &moving);
            let Access { speed, loads, effort } = access;
            let (node, value) = self.port(&mut w, port, &speed, given.at(index))?;
            nodes.push(node);
            push(scaled(loads, &value));
            if let Some(effort) = effort {
                efforts[effort] = efforts[effort].clone() + value;
            }
        }
        self.close(&mut w, &frames, &positions, &mut push, &mut efforts)?;
        self.watch_cables(&mut w, &frames)?;
        for (velocity, effort) in self.drives(&mut w, &mut efforts)? {
            taken = taken - effort * rates[velocity].clone();
        }
        if let Some(Balance { stored, lost }) = balance {
            w.done()?;
            w.c.locate(&mechanism.origin);
            w.c.stores(stored.expr() * Expr::quantity(1.0, "J"))?;
            w.c.loses((lost + taken).expr() * Expr::quantity(1.0, "W"))?;
        }
        self.probes(&mut w, &moving)?;
        let gravity = &mechanism.gravity;
        let moved = accelerations(
            layout,
            &frames,
            &speeds,
            (&positions, &rates, &changes),
            gravity,
            &mut w,
        );
        let loads = loads(layout, &frames, &speeds, &moved, &outside, &mut w);
        w.done()?;
        for (segment, load) in layout.segments.iter().zip(&loads) {
            let origin = &joint_of(segment).origin;
            for (own, velocity) in segment.along(&positions, load).iter().zip(segment.velocities())
            {
                w.equation(own, &efforts[velocity], origin)?;
            }
        }
        self.sense(&mut w, &moving, &speeds, &moved)?;
        self.gauges(&mut w, &frames, &loads)?;
        Ok(nodes)
    }

    /// Positions, velocities and accelerations as variables.
    #[allow(clippy::type_complexity)]
    fn states(&self, w: &mut Writer) -> Built<(Vec<Symbol>, Vec<Symbol>, Vec<Symbol>)> {
        let (position_names, velocity_names) = self.names();
        let start = self.start();
        let zero = Symbol::from(0.0);
        let mut positions = vec![zero.clone(); position_names.len()];
        let mut rates = vec![zero.clone(); velocity_names.len()];
        let mut changes = rates.clone();
        for segment in &self.layout.segments {
            let joint = &self.mechanism.joints[segment.joint];
            let origin = &joint.origin;
            let (place, speed) = match segment.motion {
                Motion::Turn(_) => (Kind { unit: "rad", nominal: 1.0 }, SPEED[0]),
                Motion::Slide(_) | Motion::Track => (LENGTH, SPEED[1]),
                Motion::Still => continue,
                Motion::Ball => (RATIO, SPEED[0]),
            };
            // The plates of a beam move little against each other.
            let (place, speed) = match &joint.joint.elastic {
                Some(own) if segment.motion.shifts() => {
                    (Kind { nominal: own.length.abs(), ..place }, speed)
                }
                _ => (place, speed),
            };
            // What follows from the loops must not compete with the rest.
            let leading = segment.velocities().all(|k| self.leading[k]);
            let driven = self.mechanism.driven(&self.layout);
            let priority = if driven.into_iter().any(|(own, _)| own.velocity == segment.velocity) {
                Priority::None
            } else if leading {
                Priority::High
            } else {
                Priority::Low
            };
            let mut slopes = Vec::new();
            for k in segment.positions() {
                let (own, symbol) = w.variable(&position_names[k], place, origin)?;
                let value = Expr::quantity(start.positions[k], place.unit);
                w.c.initial(&own, value, priority)?;
                slopes.push(w.atom(&own.der(), origin)?);
                positions[k] = symbol;
                w.places[k] = Some(own);
            }
            for k in segment.velocities() {
                let (own, symbol) = w.variable(&velocity_names[k], speed, origin)?;
                let value = Expr::quantity(start.velocities[k], speed.unit);
                w.c.initial(&own, value, priority)?;
                changes[k] = w.atom(&own.der(), origin)?;
                rates[k] = symbol;
            }
            let own: Vec<Symbol> = if segment.motion == Motion::Ball {
                let q = std::array::from_fn(|k| positions[segment.position + k].clone());
                let half = |k: usize| Symbol::from(0.5) * rates[segment.velocity + k].clone();
                let turning = quaternion_product(&q, &[zero.clone(), half(0), half(1), half(2)]);
                let square = q.iter().fold(zero.clone(), |sum, x| sum + x.clone() * x.clone());
                let back = Symbol::from(NORMALISING) * (Symbol::from(1.0) - square);
                let parts = turning.into_iter().zip(q);
                parts.map(|(turning, own)| turning + back.clone() * own).collect()
            } else {
                vec![rates[segment.velocity].clone()]
            };
            for (slope, value) in slopes.iter().zip(&own) {
                w.equation(slope, value, origin)?;
            }
        }
        Ok((positions, rates, changes))
    }

    /// Adds a port and returns its node and the effort that enters there.
    fn port(
        &self,
        w: &mut Writer,
        port: &crate::mechanism::Port,
        speed: &Symbol,
        given: Node,
    ) -> Built<(NodeRef, Symbol)> {
        let turns = match &port.kind {
            PortKind::Joint { joint, motion } => {
                let segment = self.layout.joints[*joint].start + motion;
                matches!(self.layout.segments[segment].motion, Motion::Turn(_))
            }
            PortKind::Spin { .. } => true,
            PortKind::Push { .. } | PortKind::Line { .. } => false,
        };
        let letter = if turns { "t" } else { "f" };
        w.c.locate(&port.origin);
        let (node, domain): (NodeRef, DomainId) = match given {
            Node::Known(node, domain) => (node, domain),
            Node::New(domains) => {
                let domain = if turns { domains.rotational } else { domains.translational };
                (w.c.node(&port.name, domain)?, domain)
            }
        };
        let Kind { nominal, .. } = w.load()[usize::from(!turns)];
        let [speed_kind, _] = if turns { SPEED } else { [SPEED[1], SPEED[0]] };
        let effort_unit = if turns { "N*m" } else { "N" };
        let shape = w.library.domain(domain);
        let (Some(across), Some(through)) = (shape.across.first(), shape.through.first()) else {
            let text = format!("the domain `{}` has no flow for a port", shape.name);
            return Err(
                Diagnostic::error("domain-mismatch", text).at(&port.origin, "is connected here")
            );
        };
        let wanted = w.library.units.parse(speed_kind.unit);
        if wanted.is_ok_and(|unit| !unit.is_commensurate(&across.unit)) {
            let (what, domain) = if turns {
                ("turns", "rotational")
            } else {
                ("moves along a line", "translational")
            };
            let text =
                format!("the port `{}` {what}, but its node is of `{}`", port.name, shape.name);
            let help = format!("use `foundation.mechanical.{domain}.{domain}`");
            let error = Diagnostic::error("domain-mismatch", text);
            return Err(error.at(&port.origin, "is connected here").help(help));
        }
        let own = w.c.across(node, &across.name)?;
        let name = format!("{}.{letter}", port.name);
        let mut asked = w.known.get(&name).cloned();
        // Flows count for the component that has their name. One that says what
        // it stores needs all of them as its own.
        let hidden = self.is_balanced().then(|| format!("#{}_{letter}", port.name));
        if hidden.is_some() && asked.is_none() {
            asked = Some(w.c.variable(&name, effort_unit)?);
        }
        let own_name = if let Some(hidden) = hidden {
            hidden
        } else if asked.is_some() {
            format!("{}.#{letter}", port.name)
        } else {
            name
        };
        let effort = w.c.branch(&own_name, &through.name, node, None)?;
        if let Some(asked) = asked {
            w.c.nominal(&asked, nominal)?;
            w.c.equation(asked, effort.clone())?;
        }
        w.c.nominal(&effort, nominal)?;
        // The units of the domain are checked against those of the port.
        let unit = |text: &str| Expr::quantity(1.0, text);
        let seen = w.c.keep(&(own / unit(speed_kind.unit)))?;
        let entered = w.c.keep(&(effort / unit(effort_unit)))?;
        w.equation(&Symbol::Atom(seen), speed, &port.origin)?;
        Ok((node, Symbol::Term(plain(&entered, &port.origin))))
    }

    /// Adds the needed conditions of loops with their reactions.
    fn close(
        &self,
        w: &mut Writer,
        frames: &[Frame<Symbol>],
        positions: &[Symbol],
        push: &mut impl FnMut(world::Loads<Symbol>),
        efforts: &mut [Symbol],
    ) -> Built<()> {
        for (index, own) in self.loops.iter().enumerate() {
            for (c, condition) in own.conditions(frames, positions).into_iter().enumerate() {
                if !self.needed.contains(&(index, c)) {
                    continue;
                }
                let (name, _) = condition.measure.name();
                let turns = matches!(condition.measure, crate::loops::Measure::About(_));
                let gear_turns = condition.efforts.first().is_some_and(|(velocity, _)| {
                    let own = |s: &&crate::layout::Segment| s.velocity == *velocity;
                    let segment = self.layout.segments.iter().find(own);
                    segment.is_some_and(|s| matches!(s.motion, Motion::Turn(_)))
                });
                let force = condition.measure.is_length();
                let kind = w.load()[usize::from(force || !(turns || gear_turns))];
                let name = format!("{}.{name}", own.name);
                let (_, reaction) = w.variable(&name, kind, &own.origin)?;
                push(scaled(condition.forces, &reaction));
                for (velocity, factor) in condition.efforts {
                    let own = Symbol::from(factor) * reaction.clone();
                    efforts[velocity] = efforts[velocity].clone() + own;
                }
                w.equation(&condition.gap, &Symbol::from(0.0), &own.origin)?;
            }
        }
        Ok(())
    }

    /// The forces of all contacts, and the power that they take if the mechanism
    /// has to say it.
    #[inline(never)]
    fn touches(
        &self,
        w: &mut Writer,
        speeds: &[Spatial<Symbol>],
        moving: &[Option<world::Moving<Symbol>>],
    ) -> (world::Loads<Symbol>, Symbol) {
        let mut all = Vec::new();
        for (index, touch) in self.mechanism.touches.iter().enumerate() {
            all.extend(world::touch(index, touch, &self.layout, moving, w));
        }
        let mut taken = Symbol::from(0.0);
        if self.is_balanced() {
            for (segment, load) in &all {
                taken = taken - load.power(&speeds[*segment]);
            }
        }
        (all, taken)
    }

    /// Adds the states of all memories of water. Returns the forces and the power
    /// that they take.
    #[inline(never)]
    fn memories(
        &self,
        w: &mut Writer,
        speeds: &[Spatial<Symbol>],
        moving: &[Option<world::Moving<Symbol>>],
    ) -> Built<(world::Loads<Symbol>, Symbol)> {
        let (mut loads, mut taken) = (Vec::new(), Symbol::from(0.0));
        let mut start = self.remembered.iter();
        for (wet, memory, kept) in remembering(self) {
            let (mut states, mut changes) = (Vec::new(), Vec::new());
            for (k, value) in (1..=memory.states()).zip(&mut start) {
                let kind = w.load()[1];
                let (own, symbol) = w.variable(&format!("{}.x{k}", wet.name), kind, &wet.origin)?;
                w.c.initial(&own, Expr::quantity(*value, kind.unit), Priority::High)?;
                changes.push(w.atom(&own.der(), &wet.origin)?);
                states.push(symbol);
            }
            let place = (&self.mechanism, &self.layout, kept);
            let acts = memory.act(place, (speeds, moving), &states, &mut |x| w.keep(x));
            w.done()?;
            for (change, value) in changes.iter().zip(&acts.changes) {
                w.equation(change, value, &wet.origin)?;
            }
            let kind = Kind { unit: "W", nominal: w.sizes.force };
            let (_, power) = w.variable(&format!("{}.power", wet.name), kind, &wet.origin)?;
            w.equation(&power, &acts.power, &wet.origin)?;
            taken = taken + power;
            loads.extend(acts.loads);
        }
        Ok((loads, taken))
    }

    /// Adds what waves, currents and drag do. Returns the forces and the power that
    /// they take.
    #[inline(never)]
    fn streams(
        &self,
        w: &mut Writer,
        moving: &[Option<world::Moving<Symbol>>],
    ) -> Built<(world::Loads<Symbol>, Symbol)> {
        let (mut loads, mut taken) = (Vec::new(), Symbol::from(0.0));
        let time = Expr::time() / Expr::quantity(1.0, "s");
        let time = w.atom(&time, &self.mechanism.origin)?;
        let felt = flows(self, moving, &time, &mut |x| w.keep(x));
        w.done()?;
        for own in felt {
            for (name, what, value) in own.seen {
                let kind = match what {
                    Seen::Height => LENGTH,
                    Seen::Force => w.load()[1],
                    Seen::Moment => w.load()[0],
                    Seen::Power => Kind { unit: "W", nominal: w.sizes.force },
                };
                let name = format!("{}.{name}", own.wet.name);
                let (_, symbol) = w.variable(&name, kind, &own.wet.origin)?;
                w.equation(&symbol, &value, &own.wet.origin)?;
            }
            taken = taken + own.taken;
            loads.extend(own.loads);
        }
        Ok((loads, taken))
    }

    /// Adds the masses of all mooring lines with their states. Returns the forces on
    /// bodies, and what the lines store and lose.
    #[inline(never)]
    fn lines(
        &self,
        w: &mut Writer,
        moving: &[Option<world::Moving<Symbol>>],
    ) -> Built<(world::Loads<Symbol>, Balance<Symbol>)> {
        let mut sum = Balance { stored: Symbol::from(0.0), lost: Symbol::from(0.0) };
        let mut loads = Vec::new();
        let mut slopes: Vec<Vec<Symbol>> = Vec::new();
        let time = Expr::time() / Expr::quantity(1.0, "s");
        let time = w.atom(&time, &self.mechanism.origin)?;
        // Both what makes the states and what keeps values writes to the component.
        let shared = std::cell::RefCell::new(&mut *w);
        let mut states = |wet: &Wet, hung: &Hung| {
            let mut w = shared.borrow_mut();
            let start = hung.start();
            let made = w.strung(wet, &start).unwrap_or_else(|error| {
                w.failure.get_or_insert(error);
                (start.into_iter().map(Symbol::from).collect(), Vec::new())
            });
            slopes.push(made.1);
            made.0
        };
        let found = hanging(self, moving, &time, &mut states, &mut |x| shared.borrow_mut().keep(x));
        w.done()?;
        for ((wet, own), slopes) in found.into_iter().zip(slopes) {
            for (slope, value) in slopes.iter().zip(&own.changes) {
                w.equation(slope, value, &wet.origin)?;
            }
            let [moment, force] = w.load();
            let watt = Kind { unit: "W", nominal: w.sizes.force };
            let joule = Kind { unit: "J", nominal: moment.nominal };
            let mut result = |name: &str, kind: Kind, value: &Symbol| {
                let (_, own) = w.variable(&format!("{}.{name}", wet.name), kind, &wet.origin)?;
                w.equation(&own, value, &wet.origin)?;
                Ok::<_, Diagnostic>(own)
            };
            // An account does not trouble the solver, but variables with equations do:
            // these two depend on the whole line.
            if matches!(&wet.water, Water::Line(own) if !own.accounted) {
                sum.stored = sum.stored + own.energy;
                sum.lost = sum.lost + own.taken;
            } else {
                sum.stored = sum.stored + result("energy", joule, &own.energy)?;
                sum.lost = sum.lost + result("power", watt, &own.taken)?;
            }
            if matches!(wet.water, Water::Line(_)) {
                for (name, tension) in ["tension1", "tension2"].iter().zip(&own.tensions) {
                    result(name, force, tension)?;
                }
            }
            loads.extend(own.loads);
        }
        Ok((loads, sum))
    }

    /// Adds the energy that each buoyancy and each mooring without a motion of its
    /// own stores. Returns their sum, and the power that the damping of moorings
    /// takes.
    #[inline(never)]
    fn floats(
        &self,
        w: &mut Writer,
        moving: &[Option<world::Moving<Symbol>>],
    ) -> Built<(Symbol, Symbol)> {
        let (mut sum, mut taken) = (Symbol::from(0.0), Symbol::from(0.0));
        let pose = |segment: usize| Some(moving[segment].as_ref()?.pose.clone());
        for wet in &self.mechanism.waters {
            if let Some((_, own)) = held(wet, &self.layout, moving, &mut |x| w.keep(x)) {
                w.done()?;
                let kind = Kind { unit: "J", nominal: w.load()[0].nominal };
                let name = format!("{}.energy", wet.name);
                let (_, energy) = w.variable(&name, kind, &wet.origin)?;
                w.equation(&energy, &own.energy, &wet.origin)?;
                let kind = Kind { unit: "W", nominal: w.sizes.force };
                let (_, power) = w.variable(&format!("{}.power", wet.name), kind, &wet.origin)?;
                w.equation(&power, &own.taken, &wet.origin)?;
                (sum, taken) = (sum + energy, taken + power);
                if let (Some(beyond), Some(text)) = (own.beyond, left(&self.mechanism, wet)) {
                    w.warn_once(wet, "far", &beyond, &text)?;
                }
            }
            let Water::Buoyancy(own) = &wet.water else { continue };
            let place = afloat(own, &self.layout, &pose);
            for (k, (beyond, text)) in own.limits(&self.mechanism, &place).into_iter().enumerate() {
                w.warn_once(wet, &format!("far{k}"), &beyond, &text)?;
            }
            let energy = own.energy(&place);
            let kind = Kind { unit: "J", nominal: w.load()[0].nominal };
            let (_, symbol) = w.variable(&format!("{}.energy", wet.name), kind, &wet.origin)?;
            w.equation(&symbol, &energy, &wet.origin)?;
            sum = sum + symbol;
        }
        Ok((sum, taken))
    }

    /// Warns when the pulleys of a cable leave their common plane, since its
    /// length is measured along this plane.
    fn watch_cables(&self, w: &mut Writer, positions: &[Frame<Symbol>]) -> Built<()> {
        for own in &self.loops {
            // Whether they can leave it at all: joints that are turned and moved
            // in some way tell, even if the loops do not allow that.
            let start = self.start().positions;
            let leaves = [0.1, 0.23].into_iter().any(|step| {
                let moved = start.iter().enumerate();
                let moved = moved.map(|(k, x)| x + step * (1.0 + (crate::float(k)).sin()));
                let moved: Vec<f64> = moved.collect();
                own.unevenness(&frames(&self.layout, &moved)) > 1e-6 * self.size
            });
            let heights = if leaves { own.heights(positions) } else { Vec::new() };
            let Some((first, others)) = heights.split_first() else { continue };
            let largest = Expr::from(UNEVEN * self.size);
            let mut all: Option<Expr> = None;
            for height in others {
                let apart = height.clone() - first.clone();
                if matches!(apart, Symbol::Number(_)) {
                    continue;
                }
                let near = apart.expr().apply(UnaryOp::Abs).combine(BinaryOp::LessEqual, &largest);
                all = Some(match all {
                    Some(all) => all.combine(BinaryOp::And, near),
                    None => near,
                });
            }
            let Some(all) = all else { continue };
            let text = format!(
                "the pulleys and ends of `{}` leave their common plane by more than {:.1e} m; \
                 its length and its tension are wrong from here on",
                own.name,
                UNEVEN * self.size
            );
            let all = Expr::new(all.kind().clone(), own.origin.clone());
            w.c.assert(all, &text, Action::Warn)?;
        }
        Ok(())
    }

    /// Makes motions follow the given ones, with the efforts that this takes,
    /// which are returned with their velocities.
    fn drives(&self, w: &mut Writer, efforts: &mut [Symbol]) -> Built<Vec<(usize, Symbol)>> {
        let mut found = Vec::new();
        for (segment, drive) in self.mechanism.driven(&self.layout) {
            let name = &self.mechanism.joints[drive.joint].name;
            let several = self.layout.joints[drive.joint].len() > 1;
            let number = if several { (drive.motion + 1).to_string() } else { String::new() };
            let kind = w.load()[usize::from(segment.motion.shifts())];
            let (_, effort) = w.variable(&format!("{name}.effort{number}"), kind, &drive.origin)?;
            let own = &mut efforts[segment.velocity];
            *own = own.clone() + effort.clone();
            found.push((segment.velocity, effort));
            let Some(place) = w.places[segment.position].clone() else { continue };
            w.c.equation(Expr::new(place.kind().clone(), drive.origin.clone()), &drive.value)?;
        }
        Ok(found)
    }

    /// Adds the accelerations of points.
    fn sense(
        &self,
        w: &mut Writer,
        moving: &[Option<world::Moving<Symbol>>],
        speeds: &[Spatial<Symbol>],
        moved: &[Spatial<Symbol>],
    ) -> Built<()> {
        let kind = Kind { unit: "m/s^2", nominal: w.sizes.acceleration };
        for probe in self.mechanism.probes.iter().filter(|probe| probe.accelerates) {
            let seat = &self.layout.seats[probe.body];
            let point = seat.frame.point(&probe.point);
            let gravity = &self.mechanism.gravity;
            let values = world::accelerated(moving, (speeds, moved), seat.segment, &point, gravity);
            for (value, axis) in values.iter().zip(AXES) {
                let name = format!("{}.a{axis}", probe.name);
                let (_, symbol) = w.variable(&name, kind, &probe.origin)?;
                w.equation(&symbol, value, &probe.origin)?;
            }
        }
        Ok(())
    }

    /// Adds what joints transmit.
    fn gauges(
        &self,
        w: &mut Writer,
        frames: &[Frame<Symbol>],
        loads: &[Spatial<Symbol>],
    ) -> Built<()> {
        for gauge in &self.mechanism.gauges {
            let first = self.layout.joints[gauge.joint].start;
            let own = &self.mechanism.joints[gauge.joint];
            let place = self.layout.seats[own.parent].frame.then(&own.joint.on_parent);
            let load = frames[first].force_outward(&loads[first]);
            let load = place.inverse().lift().force_outward(&load);
            let [torque, force] = w.load();
            for (kind, letter, values) in [(force, "f", load.linear), (torque, "t", load.angular)] {
                for (value, axis) in values.iter().zip(AXES) {
                    let name = format!("{}.{letter}{axis}", gauge.name);
                    let (_, symbol) = w.variable(&name, kind, &gauge.origin)?;
                    w.equation(&symbol, value, &gauge.origin)?;
                }
            }
        }
        Ok(())
    }

    /// Adds the places and velocities of observed points.
    fn probes(&self, w: &mut Writer, moving: &[Option<world::Moving<Symbol>>]) -> Built<()> {
        for probe in &self.mechanism.probes {
            let seat = &self.layout.seats[probe.body];
            let (place, speed) = world::observed(moving, seat, &probe.point);
            for (kind, letter, values) in [(LENGTH, "", place), (SPEED[1], "v", speed)] {
                for (value, axis) in values.iter().zip(AXES) {
                    let name = format!("{}.{letter}{axis}", probe.name);
                    let (_, symbol) = w.variable(&name, kind, &probe.origin)?;
                    w.equation(&symbol, value, &probe.origin)?;
                }
            }
        }
        Ok(())
    }
}

fn access(
    kind: &PortKind,
    own: &Assembled,
    rates: &[Symbol],
    speeds: &[Spatial<Symbol>],
    moving: &[Option<world::Moving<Symbol>>],
) -> Access<Symbol> {
    world::access(kind, &own.layout, rates, speeds, moving)
}

fn scaled(loads: world::Loads<Symbol>, by: &Symbol) -> world::Loads<Symbol> {
    let times = |load: Spatial<Symbol>| Spatial {
        angular: load.angular.map(|x| x * by.clone()),
        linear: load.linear.map(|x| x * by.clone()),
    };
    loads.into_iter().map(|(segment, load)| (segment, times(load))).collect()
}
