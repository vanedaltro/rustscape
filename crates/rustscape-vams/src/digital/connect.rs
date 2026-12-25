//! The last steps: connections of instances, and the code of everything.

use rustscape_digital::{
    Bit, Bits, Driver, Op, Part, Process, ProcessKind, Program, Resolution, ScopeKind, SignalKind,
    Source, Strength,
};

use super::select::{Thing, plain};
use super::{Direction, Elaborator, Inner, Joint, Port, Symbol, Type, Work};
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Kind, Node};

/// The strengths of zeros and ones.
pub(super) type Strengths = (Strength, Strength);

/// The unit of times in a program with an analog part, as a power of ten: an
/// analog event can happen at any time.
const FINEST: i32 = -15;

pub(super) const STRONG: Strengths = (Strength::Strong, Strength::Strong);

/// Something at one side of a connection.
#[derive(Clone, Copy)]
pub(super) enum Side<'t> {
    Expression(usize, Node<'t>),
    /// A net or variable of an instance.
    Thing(usize, Thing),
}

/// A connection that needs a driver, since both sides are not the same nets.
pub(super) struct Link<'t> {
    pub from: Side<'t>,
    /// The bits of nets that get the value, the lowest one first.
    pub to: Vec<u32>,
    /// The part of the value that belongs to this instance of an array: how
    /// many bits all have, and the first of this one.
    pub slice: Option<(u32, u32)>,
}

/// What is behind a port: the side, its nets if it has any, its bits and its
/// direction.
pub(super) type Behind<'t> = (Side<'t>, Option<Vec<u32>>, u32, Direction);

impl<'t> Elaborator<'_, 't> {
    /// Joins nets, and writes the code of the design.
    pub(super) fn finish(&mut self) -> Outcome<Program> {
        let modules = self.scopes.iter().filter(|scope| scope.kind == ScopeKind::Module);
        let precision = modules.map(|scope| scope.timescale.1).min().unwrap_or(-9);
        self.tick = if self.mixed.is_some() { FINEST.min(precision) } else { precision };
        self.out.program.tick = self.tick;
        let mut work = std::mem::take(&mut self.work);
        let mut links = Vec::new();
        if self.mixed.is_some() {
            self.resolve_disciplines(&work);
            self.default_times(precision);
        }
        for work in &work {
            if let Work::Instance(joint) = work {
                let _ = self.connect(joint, &mut links);
            }
            if let Work::Gate(scope, node, instance) | Work::Primitive(scope, node, instance, _) =
                work
                && self.mixed.is_some()
            {
                let definition =
                    if let Work::Primitive(.., own) = work { Some(*own) } else { None };
                let _ = self.cross_gate(*scope, (*node, *instance), definition, &mut links);
            }
        }
        // The converters add their own.
        work.append(&mut self.work);
        self.join_received();
        self.number_signals();
        self.list_items();
        for link in links {
            let _ = self.link(&link);
        }
        for work in &work {
            if self.session.aborted.get() {
                return Err(Reported);
            }
            let _ = self.write(work);
        }
        // Those that nothing calls can have mistakes, too.
        for scope in 0..self.scopes.len() {
            if matches!(self.scopes[scope].kind, ScopeKind::Task | ScopeKind::Function) {
                self.routine_number(scope);
            }
        }
        self.finish_routines()?;
        if self.mixed.is_none() {
            return Ok(self.take_program());
        }
        // The analog side may ask for more.
        Ok(Program::default())
    }

    /// The program, once nothing is added.
    pub(super) fn take_program(&mut self) -> Program {
        self.single_drivers();
        std::mem::take(&mut self.out.program)
    }

    /// Lets `%t` show times as without an analog part, although they are
    /// counted in smaller steps.
    fn default_times(&mut self, precision: i32) {
        let entry = self.code(|own| {
            own.push_number(i64::from(precision));
            own.push_number(0);
            own.push(Bits::zero(8));
            own.push_number(20);
            own.op(Op::TimeFormat);
            Ok(())
        });
        if let Ok(entry) = entry {
            self.out.program.processes.push(Process { kind: ProcessKind::Setup, entry });
        }
    }

    // --- Instances

    /// The connection of each port: nothing for one without.
    pub(super) fn connections(
        &self,
        joint: &Joint<'t>,
    ) -> Outcome<Vec<(Port<'t>, Option<Node<'t>>)>> {
        let ports = &self.scopes[joint.inner].ports;
        let mut result: Vec<_> = ports.iter().map(|port| (port.clone(), None)).collect();
        let given: Vec<Node<'t>> = joint.node.all(Kind::Connection).collect();
        let named = given.iter().filter(|one| one.has(".")).count();
        if named == 0 {
            // `()` is a list with nothing in it.
            let nothing = given.len() == 1 && given[0].children().count() == 0;
            if given.len() > ports.len() && !nothing {
                let message = format!(
                    "`{}` has {} ports, but there are {} connections",
                    self.scopes[joint.inner].definition,
                    ports.len(),
                    given.len()
                );
                return Err(self.error(joint.node.place(), "wrong-arguments", message));
            }
            for (place, one) in result.iter_mut().zip(&given) {
                place.1 = one.expressions().next();
            }
            return Ok(result);
        }
        if named < given.len() {
            let message = "all connections have a name, or none";
            return Err(self.error(joint.node.place(), "wrong-arguments", message));
        }
        let mut seen = std::collections::HashSet::new();
        let circuit = self.session.is_circuit(self.scopes[joint.inner].node);
        for one in given {
            let name = one.name().ok_or(Reported)?;
            let same =
                |own: &str| own == name.text() || circuit && own.eq_ignore_ascii_case(name.text());
            let Some(index) = ports.iter().position(|port| port.name.is_some_and(same)) else {
                let message = format!(
                    "`{}` has no port `{}`",
                    self.scopes[joint.inner].definition,
                    name.text()
                );
                let near = closest(name.text(), ports.iter().filter_map(|port| port.name));
                return Err(match near {
                    Some(near) => {
                        let help = format!("did you mean `{near}`?");
                        self.error_help(name.place(), "unknown-port", message, help)
                    }
                    None => self.error(name.place(), "unknown-port", message),
                });
            };
            if !seen.insert(index) {
                let message = format!("the port `{}` is connected twice", name.text());
                return Err(self.error(name.place(), "duplicate-value", message));
            }
            result[index].1 = one.expressions().next();
        }
        Ok(result)
    }

    fn connect(&mut self, joint: &Joint<'t>, links: &mut Vec<Link<'t>>) -> Outcome {
        for (port, outer) in self.connections(joint)? {
            let _ = self.connect_port(joint, &port, outer, links);
        }
        Ok(())
    }

    /// Finds what is behind a port.
    pub(super) fn inside(&mut self, scope: usize, port: &Port<'t>) -> Outcome<Option<Behind<'t>>> {
        let thing = |own: &Self, name: &str| match own.scopes[scope].names.get(name) {
            Some((Symbol::Net(net), _)) => Ok(Thing::Net(*net)),
            Some((Symbol::Variable(variable), _)) => Ok(Thing::Variable(*variable)),
            _ => Err(Reported),
        };
        match port.inner {
            Inner::None => Ok(None),
            Inner::Name(name) => {
                let thing = thing(self, name)?;
                let direction = self.direction_of(thing).ok_or(Reported)?;
                let (bits, width) = match thing {
                    Thing::Net(net) => {
                        let own = &self.nets[net];
                        let bits = own.first..own.first + own.shape.width;
                        (Some(bits.collect()), own.shape.kind().width())
                    }
                    Thing::Variable(variable) => {
                        (None, self.variables[variable].shape.kind().width())
                    }
                };
                Ok(Some((Side::Thing(scope, thing), bits, width, direction)))
            }
            Inner::Expression(node) => {
                let mut names = vec![plain(node)];
                let mut direction = None;
                while let Some(node) = names.pop() {
                    if node.kind() == Kind::Concat {
                        names.extend(node.expressions());
                    } else if let Some(name) = node.name() {
                        let own = self.direction_of(thing(self, name.text())?);
                        if own.is_none() || direction.is_some_and(|known| Some(known) != own) {
                            let message = "all parts of a port need the same direction";
                            return Err(self.error(node.place(), "no-direction", message));
                        }
                        direction = own;
                    }
                }
                let bits = self.net_bits(scope, node)?;
                let width = self.kind(scope, node)?.width();
                let direction = direction.ok_or(Reported)?;
                Ok(Some((Side::Expression(scope, node), bits, width, direction)))
            }
        }
    }

    fn connect_port(
        &mut self,
        joint: &Joint<'t>,
        port: &Port<'t>,
        outer: Option<Node<'t>>,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        let Some(behind) = self.inside(joint.inner, port)? else { return Ok(()) };
        if self.cross_port(joint, port, &behind, outer, links)? {
            return Ok(());
        }
        let (inside, inner, width, direction) = behind;
        let Some(outer) = outer else {
            if let (Some(bits), Direction::Input) = (inner, direction) {
                self.unconnected(joint, bits);
            }
            return Ok(());
        };
        let own_width = self.kind(joint.outer, outer)?.width();
        // Each instance of an array gets its part, or all get the same.
        let slice = joint.element.and_then(|(position, count)| {
            (own_width != width && u64::from(own_width) == u64::from(width) * u64::from(count))
                .then_some((own_width, position * width))
        });
        if slice.is_none() && own_width != width {
            let message = format!(
                "the port `{}` has {width} bits, but {own_width} are connected",
                port.name.unwrap_or("without a name")
            );
            self.warning(outer.place(), "wrong-size", &message, "");
        }
        let mut nets = self.net_bits(joint.outer, outer)?;
        if let (Some(nets), Some((_, first))) = (&mut nets, slice) {
            *nets = nets[first as usize..(first + width) as usize].to_vec();
        }
        if let (Some(inner), Some(nets)) = (&inner, &nets) {
            let same = inner.len() == nets.len() || direction == Direction::Both;
            if same && self.can_join(inner) && self.can_join(nets) {
                for (near, inner) in nets.iter().zip(inner) {
                    self.fits_number(*near, *inner, outer.place())?;
                    self.join(*near, *inner);
                }
                return Ok(());
            }
        }
        match (direction, inner, nets) {
            (Direction::Input, Some(inner), _) => {
                links.push(Link { from: Side::Expression(joint.outer, outer), to: inner, slice });
                Ok(())
            }
            (Direction::Output, _, Some(nets)) => {
                links.push(Link { from: inside, to: nets, slice: None });
                Ok(())
            }
            (Direction::Both, Some(_), Some(_)) => {
                let what = "an `inout` port of a net with a delay";
                Err(self.refuse(outer.place(), what, "12.3.9"))
            }
            _ => {
                let message = format!(
                    "the port `{}` is an output, so a net must be connected",
                    port.name.unwrap_or_default()
                );
                Err(self.error_help(
                    outer.place(),
                    "invalid-target",
                    message,
                    "a `reg` gets its values only from procedures; declare a `wire`",
                ))
            }
        }
    }

    /// Only simple nets can become nets with real numbers.
    fn fits_number(&self, first: u32, second: u32, place: crate::syntax::Place) -> Outcome {
        let real = [first, second].map(|bit| self.reals.contains_key(&bit));
        let bits = match real {
            [true, false] => second,
            [false, true] => first,
            _ => return Ok(()),
        };
        if self.kinds[bits as usize] == rustscape_digital::NetKind::Wire {
            return Ok(());
        }
        let message = "a net with a real number can only be connected with `wire`, `tri` or \
            another such net";
        Err(self.error(place, "type-mismatch", message))
    }

    /// What `unconnected_drive` does with an input without a connection.
    fn unconnected(&mut self, joint: &Joint<'t>, bits: Vec<u32>) {
        let place = self.scopes[joint.inner].node.place();
        if let Some(high) = self.session.settings(place).unconnected {
            self.pulled.push((bits, high));
        }
    }

    /// Writes the driver for a connection.
    fn link(&mut self, link: &Link<'t>) -> Outcome {
        let targets = self.driven_parts(&link.to);
        let width = super::emit::position(link.to.len());
        let target = self.driven_type(&link.to);
        let (entry, inputs) = self.reads(|own| {
            own.code(|own| match link.from {
                Side::Expression(scope, node) => match link.slice {
                    Some((all, first)) => {
                        own.assigned(scope, node, Type::Bits { width: all, signed: false })?;
                        own.op(Op::Slice { offset: first, width });
                        Ok(())
                    }
                    None => own.assigned(scope, node, target),
                },
                Side::Thing(scope, thing) => {
                    let (shape, name) = match thing {
                        Thing::Net(net) => (own.nets[net].shape, own.scopes[scope].node),
                        Thing::Variable(variable) => {
                            (own.variables[variable].shape, own.scopes[scope].node)
                        }
                    };
                    let selected = own.selected(scope, name, thing, shape, Vec::new(), &[])?;
                    let kind = own.load(scope, &selected)?;
                    own.adapt(kind, target);
                    Ok(())
                }
            })
        })?;
        self.driver(
            Source::Code(entry),
            inputs,
            targets,
            STRONG,
            rustscape_digital::Delay::default(),
        );
        Ok(())
    }

    // --- Drivers and processes

    pub(super) fn driver(
        &mut self,
        source: Source,
        inputs: Vec<Part>,
        targets: Vec<Part>,
        strength: Strengths,
        delay: rustscape_digital::Delay,
    ) {
        let driver = Driver { source, inputs, targets, strength, delay };
        self.out.program.drivers.push(driver);
    }

    /// Writes code of its own that nothing runs into.
    pub(super) fn code(&mut self, inner: impl FnOnce(&mut Self) -> Outcome) -> Outcome<u32> {
        let entry = self.here();
        let result = inner(self);
        self.op(Op::End);
        result.map(|()| entry)
    }

    fn write(&mut self, work: &Work<'t>) -> Outcome {
        match work {
            Work::Assign(scope, node) => self.assign(*scope, *node),
            Work::NetValue(scope, net, node, declarator) => {
                self.net_value(*scope, *net, *node, *declarator)
            }
            Work::First(scope, variable, declarator) => {
                self.first_value(*scope, *variable, *declarator)
            }
            Work::Process(scope, node) => self.process(*scope, *node),
            Work::Gate(scope, node, instance) => self.gate(*scope, *node, *instance),
            Work::Primitive(scope, node, instance, definition) => {
                self.primitive(*scope, *node, *instance, *definition)
            }
            Work::Instance(_) => Ok(()),
        }
    }

    /// The strengths in parentheses.
    pub(super) fn strengths(&self, node: Option<Node<'t>>) -> Outcome<Strengths> {
        let Some(node) = node else { return Ok(STRONG) };
        let mut result = (None, None);
        for leaf in node.leaves() {
            let raw = leaf.raw();
            let Some(name) = raw.strip_suffix(['0', '1']) else { continue };
            let strength = match name {
                "supply" => Strength::Supply,
                "strong" => Strength::Strong,
                "pull" => Strength::Pull,
                "weak" => Strength::Weak,
                _ => Strength::None,
            };
            let place = if raw.ends_with('0') { &mut result.0 } else { &mut result.1 };
            if place.replace(strength).is_some() {
                let message = "one strength is for zeros and one for ones";
                return Err(self.error(leaf.place(), "unexpected", message));
            }
        }
        match result {
            (Some(Strength::None), Some(Strength::None)) => {
                Err(self.error(node.place(), "invalid-value", "one strength must drive the net"))
            }
            (Some(zero), Some(one)) => Ok((zero, one)),
            _ => {
                let message = "one strength is for zeros and one for ones";
                Err(self.error(node.place(), "unexpected", message))
            }
        }
    }

    fn assign(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let strength = self.strengths(node.child(Kind::Strength))?;
        let delay = self.driver_delay(scope, node.child(Kind::Delay), 3)?;
        let parts: Vec<Node<'t>> = node.expressions().collect();
        let mut result = Ok(());
        for pair in parts.as_chunks::<2>().0 {
            let written = self.assign_one(scope, pair[0], pair[1], strength, delay);
            result = result.and(written);
        }
        result
    }

    fn assign_one(
        &mut self,
        scope: usize,
        place: Node<'t>,
        value: Node<'t>,
        strength: Strengths,
        delay: rustscape_digital::Delay,
    ) -> Outcome {
        let Some(bits) = self.net_bits(scope, place)? else {
            let target = plain(place);
            let variable = target.kind() == Kind::Name
                && matches!(self.find(scope, target)?.symbol, Symbol::Variable(_));
            let message = format!("`{}` cannot be assigned here", target.text());
            let help = if variable {
                "`assign` needs nets; a `reg` gets its values in procedures"
            } else {
                "`assign` needs nets, or bits of them with constant indices"
            };
            return Err(self.error_help(place.place(), "invalid-target", message, help));
        };
        self.drive_bits(scope, &bits, value, strength, delay)
    }

    fn drive_bits(
        &mut self,
        scope: usize,
        bits: &[u32],
        value: Node<'t>,
        strength: Strengths,
        delay: rustscape_digital::Delay,
    ) -> Outcome {
        self.origin(value.place());
        self.only_bits(bits, true, value.place())?;
        let targets = self.driven_parts(bits);
        let target = self.driven_type(bits);
        let (entry, inputs) =
            self.reads(|own| own.code(|own| own.assigned(scope, value, target)))?;
        self.driver(Source::Code(entry), inputs, targets, strength, delay);
        Ok(())
    }

    fn net_value(
        &mut self,
        scope: usize,
        net: usize,
        node: Node<'t>,
        declarator: Node<'t>,
    ) -> Outcome {
        let value = declarator.expressions().next().ok_or(Reported)?;
        let own = &self.nets[net];
        if !own.dimensions.is_empty() {
            let message = "an array of nets cannot have a value here";
            return Err(self.error(value.place(), "misplaced", message));
        }
        let bits: Vec<u32> = (own.first..own.first + own.shape.width).collect();
        let strength = node
            .child(Kind::Strength)
            .filter(|size| !size.has("small") && !size.has("medium") && !size.has("large"));
        let strength = self.strengths(strength)?;
        let delay = self.driver_delay(scope, node.child(Kind::Delay), 3)?;
        self.drive_bits(scope, &bits, value, strength, delay)
    }

    fn first_value(&mut self, scope: usize, variable: usize, declarator: Node<'t>) -> Outcome {
        let value = declarator.expressions().next().ok_or(Reported)?;
        let own = &self.variables[variable];
        if !own.dimensions.is_empty() {
            let message = "an array cannot have a first value";
            return Err(self.error(value.place(), "misplaced", message));
        }
        let (kind, signal) = (own.shape.kind(), own.signal);
        self.origin(declarator.place());
        let entry = self.code(|own| {
            own.assigned(scope, value, kind)?;
            let variable = rustscape_digital::Variable::Signal(signal);
            own.op(Op::Store { variable, element: false, part: None });
            Ok(())
        })?;
        self.out.program.processes.push(Process { kind: ProcessKind::Setup, entry });
        Ok(())
    }

    fn process(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let always = node.kind() == Kind::Always;
        let body = node.nodes().rfind(super::statement::is_statement).ok_or(Reported)?;
        self.origin(node.place());
        let before = self.in_procedure(true);
        let entry = self.code(|own| {
            let begin = own.here();
            let result = own.statement(scope, body);
            if always {
                own.op(Op::Jump(begin));
            }
            result
        });
        self.in_procedure(before);
        let entry = entry?;
        self.out.reads.clear();
        let kind = if always { ProcessKind::Always } else { ProcessKind::Initial };
        self.out.program.processes.push(Process { kind, entry });
        Ok(())
    }

    /// Reports each `uwire` with several drivers, and writes those that pull
    /// unconnected inputs.
    fn single_drivers(&mut self) {
        for (bits, high) in std::mem::take(&mut self.pulled) {
            let targets = self.driven_parts(&bits);
            if self.driven_type(&bits) == Type::Real {
                // Without a driver, the value is zero.
                continue;
            }
            let value = if high { Bit::One } else { Bit::Zero };
            let width = super::emit::position(bits.len());
            let entry = self.code(|own| {
                own.push(Bits::filled(width, value));
                Ok(())
            });
            let pull = (Strength::Pull, Strength::Pull);
            if let Ok(entry) = entry {
                let delay = rustscape_digital::Delay::default();
                self.driver(Source::Code(entry), Vec::new(), targets, pull, delay);
            }
        }
        let program = &self.out.program;
        let mut seen = std::collections::HashSet::new();
        let mut wrong = std::collections::BTreeSet::new();
        let mut real = std::collections::HashSet::new();
        for part in program.drivers.iter().flat_map(|driver| &driver.targets) {
            if let SignalKind::RealNet { resolution: Resolution::Single, .. } =
                &program.signals[part.signal as usize].kind
                && !real.insert(part.signal)
            {
                wrong.insert(part.signal);
            }
            let SignalKind::Net { kinds, .. } = &program.signals[part.signal as usize].kind else {
                continue;
            };
            for (first, count, kind) in kinds {
                if *kind != rustscape_digital::NetKind::Single {
                    continue;
                }
                for bit in part.offset..part.offset + part.width {
                    if (*first..first + count).contains(&bit) && !seen.insert((part.signal, bit)) {
                        wrong.insert(part.signal);
                    }
                }
            }
        }
        for signal in wrong {
            let first = self.net_signals.iter().find(|(_, own)| **own == signal);
            let net =
                first.and_then(|(first, _)| self.nets.iter().rfind(|net| net.first <= *first));
            let Some(net) = net else { continue };
            let place = self.scopes[net.scope].names[net.name].1;
            if net.shape.is_real() {
                let message = format!("the net `{}` has several drivers", net.name);
                let help = "say what they make together, such as `(* resolution = \"sum\" *)` \
                    before its declaration; there are also `average`, `min` and `max`";
                self.error_help(place, "several-drivers", message, help);
                continue;
            }
            let message = format!("the `uwire` net `{}` has several drivers", net.name);
            self.error(place, "several-drivers", message);
        }
    }
}
