//! Declarations of nets, ports and branches.

use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::module::{
    Branch, BranchId, BranchKind, Direction, ModuleNode, Net, NetId, NodeId, Port,
};
use super::name::{Segment, segments};
use super::nature::DisciplineId;
use super::structure::{RemoteNet, items};
use super::unit::{NetFacts, Symbol, Unit};
use super::value::Range;
use crate::preprocess::ImplicitNets;
use crate::report::{Outcome, Reported, closest};
use crate::source::to_u32;
use crate::syntax::{Kind, Leaf, Node, Place};

/// One port in the head of a module.
#[derive(Clone)]
pub(crate) struct Head<'t> {
    /// The name for connections.
    pub name: Option<&'t str>,
    pub place: Place,
    /// The nets behind it, if they are written there.
    nets: Vec<Node<'t>>,
    /// A complete declaration in the head.
    declared: Option<Leaf<'t>>,
}

/// The ports in the head of a module.
pub(crate) fn heads(module: Node<'_>) -> Vec<Head<'_>> {
    let Some(ports) = module.child(Kind::Ports) else { return Vec::new() };
    let mut result = Vec::new();
    for item in items(ports) {
        let node = item.node;
        if node.kind() == Kind::PortDeclaration {
            for name in node.all(Kind::Declarator).filter_map(Node::name) {
                result.push(Head {
                    name: Some(name.text()),
                    place: name.place(),
                    nets: Vec::new(),
                    declared: Some(name),
                });
            }
        } else if node.kind() == Kind::Port {
            let nets: Vec<Node<'_>> = match node.expressions().next() {
                Some(list) if list.kind() == Kind::Concat => list.expressions().collect(),
                other => other.into_iter().collect(),
            };
            let single = nets.first().filter(|_| node.expressions().count() == nets.len());
            let own = single.and_then(|net| super::name::simple_name(*net));
            let name = node.name().or(own).map(Leaf::text);
            result.push(Head { name, place: node.place(), nets, declared: None });
        }
    }
    result
}

/// What a declaration says about a net.
#[derive(Default)]
struct Statement {
    range: Option<Range>,
    discipline: Option<DisciplineId>,
    direction: Option<Direction>,
    wire: bool,
    ground: bool,
    description: Option<Arc<str>>,
}

impl<'t> Unit<'_, 't> {
    pub fn discipline(&self, name: Leaf<'t>) -> Outcome<DisciplineId> {
        let natures = self.session.natures();
        natures.discipline(name.text()).ok_or_else(|| {
            let message = format!("there is no discipline `{}`", name.text());
            let known = natures.disciplines().iter().map(|discipline| &*discipline.name);
            let help = match closest(name.text(), known) {
                Some(near) => format!("did you mean `{near}`?"),
                None => "the standard ones come from `` `include \"disciplines.vams\" ``".into(),
            };
            self.error_help(name.place(), "unknown-discipline", message, help)
        })
    }

    /// The discipline and the range of a declaration, or nothing if it
    /// belongs to the digital part of the language.
    fn net_type(&mut self, node: Node<'t>) -> Outcome<Statement> {
        let mut result = Statement::default();
        for leaf in node.leaves() {
            match leaf.raw() {
                "wire" | "tri" => result.wire = true,
                "ground" => result.ground = true,
                "input" => result.direction = Some(Direction::Input),
                "output" => result.direction = Some(Direction::Output),
                "inout" => result.direction = Some(Direction::InOut),
                "," | ";" => {}
                // The digital side has looked at the rest.
                _ if self.is_shared() => {}
                other => {
                    return Err(self.session.digital(leaf.place(), &format!("`{other}`")));
                }
            }
        }
        for digital in [Kind::Strength, Kind::Delay] {
            if let Some(node) = node.child(digital).filter(|_| !self.is_shared()) {
                return Err(self.session.digital(node.place(), "the strength or delay of a net"));
            }
        }
        if let Some(name) = node.child(Kind::TypeName).and_then(Node::name) {
            result.discipline = Some(self.discipline(name)?);
        }
        result.range =
            node.child(Kind::Dimension).map(|range| self.dimension(range)).transpose()?;
        Ok(result)
    }

    pub fn nets(&mut self, node: Node<'t>, attributes: &[Node<'t>]) {
        let common = self.net_type(node);
        let [description, _] = self.description(attributes);
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            if self.is_shared() {
                if !declarator.has(".") {
                    let first = declarator.expressions().next();
                    self.shared_net(&common, declarator, name, first);
                }
                continue;
            }
            let Ok(common) = &common else {
                self.failed(name);
                continue;
            };
            let _ = self.net_declarator(common, declarator, name, description.clone());
        }
    }

    /// Declares a net in a program with both parts. The digital side has
    /// checked the declaration and decided whether the net is analog.
    fn shared_net(
        &mut self,
        common: &Outcome<Statement>,
        declarator: Node<'t>,
        name: Leaf<'t>,
        first: Option<Node<'t>>,
    ) {
        let Some(crate::mixed::Known::Continuous(discipline)) = self.known_name(name.text()) else {
            return self.digital_name(name);
        };
        let Ok(common) = common else { return self.failed(name) };
        let dimension = self.dimensions(declarator);
        let own = dimension.ok().and_then(|own| own.first().copied());
        let known = self.scopes[self.scope].symbols.get(name.text()).cloned();
        let result = if let Some((Symbol::Net(id), _)) = known {
            // Each declaration can add something.
            let net = &mut self.module.nets[id.index()];
            net.ground |= common.ground;
            let facts = &mut self.net_facts[id.index()];
            facts.direction = facts.direction.or(common.direction);
            Ok(id)
        } else {
            let statement = Statement {
                range: common.range.or(own),
                discipline,
                direction: common.direction,
                wire: false,
                ground: common.ground,
                description: common.description.clone(),
            };
            self.net(name, statement)
        };
        match (result, first) {
            (Ok(net), Some(value)) => {
                let _ = self.start(net, value);
            }
            (Ok(_), None) => {}
            (Err(Reported), _) => self.failed(name),
        }
    }

    /// Makes a name known whose declaration has an error.
    fn failed(&mut self, name: Leaf<'t>) {
        let place = name.place();
        self.scopes[self.scope].symbols.entry(name.text()).or_insert((Symbol::Failed, place));
    }

    fn net_declarator(
        &mut self,
        common: &Statement,
        declarator: Node<'t>,
        name: Leaf<'t>,
        description: Option<Arc<str>>,
    ) -> Outcome {
        if declarator.has(".") {
            return self.remote_net(common, declarator);
        }
        let result = self.dimensions(declarator).and_then(|dimensions| {
            let range = match (common.range, dimensions.as_slice()) {
                (range, []) => range,
                (None, [range]) => Some(*range),
                _ => {
                    let message = "arrays of buses are not supported";
                    return Err(self.error(declarator.place(), "unsupported", message));
                }
            };
            let discipline = common.discipline;
            let (wire, ground) = (common.wire, common.ground);
            self.net(
                name,
                Statement { range, discipline, direction: None, wire, ground, description },
            )
        });
        let Ok(net) = result else {
            self.failed(name);
            return Err(Reported);
        };
        let Some(value) = declarator.expressions().next() else { return Ok(()) };
        let continuous = self.module.nets[net.index()]
            .discipline
            .is_some_and(|discipline| self.session.natures()[discipline].potential.is_some());
        if !continuous || common.ground {
            return Err(self.session.digital(value.place(), "assigning a value to a net"));
        }
        self.start(net, value)
    }

    /// The potential at which the search for a solution begins.
    fn start(&mut self, net: NetId, value: Node<'t>) -> Outcome {
        let mut values: Vec<Node<'t>> = vec![value];
        let bus = self.module.nets[net.index()].range.is_some();
        if value.kind() == Kind::Pattern {
            values = value.nodes().collect();
        }
        if bus != (value.kind() == Kind::Pattern) || values.len() > self.width(net) {
            let message =
                "a bus needs a list of values such as `'{1, , 3}`, a single net one value";
            return Err(self.error(value.place(), "wrong-size", message));
        }
        for (index, value) in values.into_iter().enumerate() {
            if value.kind() != Kind::Empty {
                let value = self.constant_as(value, super::value::Type::Real)?;
                self.module.nets[net.index()].start[index] = value.real();
            }
        }
        Ok(())
    }

    fn width(&self, net: NetId) -> usize {
        self.module.nets[net.index()].range.map_or(1, Range::len)
    }

    /// `electrical top.other.net;`
    fn remote_net(&mut self, common: &Statement, declarator: Node<'t>) -> Outcome {
        let Some(discipline) = common.discipline.filter(|_| !common.ground && !common.wire) else {
            let message = "only the discipline of a net of another module can be declared";
            return Err(self.error(declarator.place(), "misplaced", message));
        };
        if declarator.nodes().next().is_some() || common.range.is_some() {
            let message = "the range or value of a net belongs into its own module";
            return Err(self.error(declarator.place(), "misplaced", message));
        }
        self.remote_nets.push(RemoteNet { scope: self.scope, declarator, discipline });
        Ok(())
    }

    /// Declares a net, or adds to what other declarations say about it.
    fn net(&mut self, name: Leaf<'t>, new: Statement) -> Outcome<NetId> {
        let text = name.text();
        let existing = self.scopes[self.scope].symbols.get(text).cloned();
        let Some((Symbol::Net(id), first)) = existing else {
            self.session.reserve(new.range.map_or(1, Range::len), name.place())?;
            let id = self.new_net(name, &new, false);
            self.declare(text, Symbol::Net(id), name.place())?;
            return Ok(id);
        };
        let net = &mut self.module.nets[id.index()];
        let facts = &mut self.net_facts[id.index()];
        let again = net.discipline.is_some() && new.discipline.is_some()
            || facts.direction.is_some() && new.direction.is_some()
            || facts.wire && new.wire
            || net.ground && new.ground;
        if again {
            return Err(self.session.duplicate(name.place(), text, first));
        }
        if net.range != new.range {
            let show = |range: Option<Range>| match range {
                Some(range) => format!("the range {range}"),
                None => "no range".into(),
            };
            let message =
                format!("`{text}` has {} here but {} before", show(new.range), show(net.range));
            let error = Diagnostic::error("invalid-range", message);
            let error = self.session.at(error, name.place(), "declared again here");
            return Err(self.session.push(self.session.at(error, first, "first declared here")));
        }
        net.discipline = net.discipline.or(new.discipline);
        net.ground |= new.ground;
        net.description = net.description.take().or(new.description);
        facts.wire |= new.wire;
        facts.direction = facts.direction.or(new.direction);
        self.check_ground(id, name.place())?;
        Ok(id)
    }

    fn new_net(&mut self, name: Leaf<'t>, new: &Statement, implicit: bool) -> NetId {
        let id = NetId::new(self.module.nets.len());
        let length = new.range.map_or(1, Range::len);
        let first = NodeId::new(self.module.nodes.len());
        self.module.nodes.extend((0..to_u32(length)).map(|index| ModuleNode::Net(id, index)));
        self.module.nets.push(Net {
            name: self.full_name(name.text()),
            range: new.range,
            first,
            discipline: new.discipline,
            ground: new.ground,
            start: vec![None; length],
            implicit,
            description: new.description.clone(),
            place: name.place(),
        });
        self.net_facts.push(NetFacts { direction: new.direction, wire: new.wire });
        let _ = self.check_ground(id, name.place());
        id
    }

    fn check_ground(&self, id: NetId, place: Place) -> Outcome {
        let net = &self.module.nets[id.index()];
        let discrete = net.discipline.is_some_and(|discipline| {
            self.session.natures()[discipline].domain == Some(super::nature::Domain::Discrete)
        });
        if net.ground && net.discipline.is_none() {
            let message = format!("the reference node `{}` has no discipline", net.name);
            let help = "declare it before, as in `electrical gnd; ground gnd;`";
            return Err(self.error_help(place, "no-discipline", message, help));
        }
        if net.ground && discrete {
            let message = "the reference node needs a continuous discipline";
            return Err(self.error(place, "invalid-discipline", message));
        }
        Ok(())
    }

    /// Declares the nets that only the connections of an instance name.
    pub fn implicit_nets(&mut self, node: Node<'t>) {
        let mut waiting = vec![node];
        while let Some(node) = waiting.pop() {
            match node.kind() {
                Kind::Concat | Kind::Replicate => waiting.extend(node.expressions()),
                Kind::Name => {
                    let Some(name) = super::name::simple_name(node) else { continue };
                    if self.lookup(name.text()).is_some() {
                        continue;
                    }
                    if self.is_shared() {
                        match self.known_name(name.text()) {
                            Some(crate::mixed::Known::Continuous(discipline)) => {
                                let new = Statement { discipline, ..Statement::default() };
                                let id = self.new_net(name, &new, true);
                                let _ = self.declare(name.text(), Symbol::Net(id), name.place());
                            }
                            _ => self.digital_name(name),
                        }
                        continue;
                    }
                    match self.session.settings(node.place()).implicit_nets {
                        ImplicitNets::Wire => {
                            let id = self.new_net(name, &Statement::default(), true);
                            let _ = self.declare(name.text(), Symbol::Net(id), name.place());
                        }
                        ImplicitNets::Digital(_) => {
                            let what = "the type of nets that `` `default_nettype `` sets";
                            self.session.digital(node.place(), what);
                            self.failed(name);
                        }
                        ImplicitNets::Forbidden => {
                            self.unknown(name);
                            self.failed(name);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn head_ports(&mut self, module: Node<'t>) {
        if let Some(ports) = module.child(Kind::Ports) {
            for item in items(ports) {
                if item.node.kind() == Kind::PortDeclaration {
                    self.port_declaration(item.node, &item.attributes);
                }
            }
        }
    }

    /// `input`, `output` or `inout`
    pub fn port_declaration(&mut self, node: Node<'t>, attributes: &[Node<'t>]) {
        if self.scope != 0 {
            let message = "a port cannot be declared within a block";
            self.error(node.place(), "misplaced", message);
            return;
        }
        let common = self.net_type(node);
        let [description, _] = self.description(attributes);
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            let Ok(common) = &common else {
                self.failed(name);
                continue;
            };
            let wrong = declarator.nodes().next();
            if let Some(wrong) = wrong {
                let message =
                    "the declaration of a port has the range before the name and no value";
                self.error(wrong.place(), "misplaced", message);
            }
            let statement = Statement { description: description.clone(), ..*common };
            if self.is_shared() {
                self.shared_net(&Ok(statement), declarator, name, None);
                continue;
            }
            if self.net(name, statement).is_err() {
                self.failed(name);
            }
        }
    }

    /// Connects the ports of the head with the nets of the module.
    pub fn finish_ports(&mut self, module: Node<'t>, all_connected: bool) {
        let heads = heads(module);
        let mut behind = std::collections::HashSet::new();
        for (index, head) in heads.iter().enumerate() {
            let first = heads[..index].iter().find(|other| other.name == head.name);
            if let (Some(first), Some(name)) = (first, head.name) {
                self.session.duplicate(head.place, name, first.place);
            }
            let port = self.port(head).unwrap_or(Port {
                name: head.name.unwrap_or_default().into(),
                direction: Direction::InOut,
                nodes: Vec::new(),
                bus: false,
                place: head.place,
            });
            behind.extend(port.nodes.iter().copied());
            self.module.ports.push(port);
        }
        if all_connected {
            self.connected = vec![true; self.module.ports.len()];
        }
        for (net, facts) in self.module.nets.iter().zip(&self.net_facts) {
            if facts.direction.is_some() && !behind.contains(&net.first) {
                let message = format!("`{}` is no port in the head of the module", net.name);
                let used = (0..net.range.map_or(1, Range::len))
                    .any(|index| behind.contains(&NodeId::new(net.first.index() + index)));
                if !used {
                    self.error(net.place, "unknown-port", message);
                }
            }
        }
    }

    fn port(&mut self, head: &Head<'t>) -> Outcome<Port> {
        let mut nodes = Vec::new();
        let declared = head
            .declared
            .is_some_and(|name| matches!(self.lookup(name.text()), Some((Symbol::Digital, _))));
        if declared || head.nets.iter().any(|net| self.is_digital_connection(*net)) {
            // The digital side connects it.
            return Ok(Port {
                name: head.name.unwrap_or_default().into(),
                direction: Direction::InOut,
                nodes,
                bus: false,
                place: head.place,
            });
        }
        let mut bus = head.nets.len() > 1;
        if let Some(name) = head.declared {
            let Some((Symbol::Net(id), _)) = self.lookup(name.text()) else { return Err(Reported) };
            let net = &self.module.nets[id.index()];
            bus = net.range.is_some();
            nodes.extend((0..self.width(id)).map(|index| NodeId::new(net.first.index() + index)));
        }
        for net in &head.nets {
            if let Some(name) = super::name::simple_name(*net)
                && self.lookup(name.text()).is_none()
            {
                return Err(self.no_direction(net.place(), name.text()));
            }
            let (list, wide) = self.net_nodes(*net)?;
            nodes.extend(list);
            bus |= wide;
        }
        let mut direction = None;
        for node in &nodes {
            let ModuleNode::Net(net, _) = self.module.nodes[node.index()] else { continue };
            let Some(own) = self.net_facts[net.index()].direction else {
                let name = Arc::clone(&self.module.nets[net.index()].name);
                return Err(self.no_direction(head.place, &name));
            };
            direction = match direction {
                Some(other) if other != own => Some(Direction::InOut),
                _ => Some(own),
            };
        }
        Ok(Port {
            name: head.name.unwrap_or_default().into(),
            direction: direction.unwrap_or(Direction::InOut),
            nodes,
            bus,
            place: head.place,
        })
    }

    fn no_direction(&self, place: Place, name: &str) -> Reported {
        let message = format!("the port `{name}` has no direction");
        let help = "declare it with `inout`, `input` or `output`";
        self.error_help(place, "no-direction", message, help)
    }

    /// `branch (a, b) name;`
    pub fn branches(&mut self, node: Node<'t>) {
        let Some(terminals) = node.child(Kind::Terminals) else { return };
        let names = terminals.expressions().chain(terminals.nodes().flat_map(Node::expressions));
        let remote = names.into_iter().any(|name| {
            let (root, segments) = segments(name);
            root || segments.len() > 1 && self.lookup(segments[0].name.text()).is_none()
                || segments.len() > 1
                    && matches!(
                        self.lookup(segments[0].name.text()),
                        Some((Symbol::Instance(_), _))
                    )
        });
        if remote {
            self.remote_branches.push((self.scope, node));
        } else {
            self.branch(node);
        }
    }

    pub fn branch(&mut self, node: Node<'t>) {
        let Some(terminals) = node.child(Kind::Terminals) else { return };
        let ends = self.terminals(terminals);
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            let result = match &ends {
                Ok(ends) => self.branch_declarator(ends, declarator, name),
                Err(Reported) => Err(Reported),
            };
            if result.is_err() {
                self.failed(name);
            }
        }
    }

    /// The nodes at both ends for each branch of a vector, and whether it is
    /// one.
    fn terminals(&mut self, terminals: Node<'t>) -> Outcome<Ends> {
        if let Some(port) = terminals.child(Kind::PortAccess) {
            let Some(name) = port.expressions().next() else { return Err(Reported) };
            return self.port_ends(name);
        }
        let mut names = terminals.expressions();
        let Some(first) = names.next() else { return Err(Reported) };
        let (mut positive, first_bus) = self.net_nodes(first)?;
        let Some(second) = names.next() else {
            let pairs = positive.into_iter().map(|node| (BranchKind::Own, node, None)).collect();
            return Ok(Ends { pairs, bus: first_bus });
        };
        let (mut negative, second_bus) = self.net_nodes(second)?;
        match (first_bus, second_bus) {
            (true, false) => negative = vec![negative[0]; positive.len()],
            (false, true) => positive = vec![positive[0]; negative.len()],
            _ if positive.len() != negative.len() => {
                let message = format!(
                    "a bus of {} nets cannot form branches with one of {}",
                    positive.len(),
                    negative.len()
                );
                return Err(self.error(terminals.place(), "wrong-size", message));
            }
            _ => {}
        }
        let pairs = positive.into_iter().zip(negative);
        let pairs = pairs.map(|(a, b)| (BranchKind::Own, a, Some(b))).collect();
        Ok(Ends { pairs, bus: first_bus || second_bus })
    }

    /// The ends of the branches through a port.
    pub fn port_ends(&mut self, name: Node<'t>) -> Outcome<Ends> {
        let (nodes, bus) = self.net_nodes(name)?;
        let mut pairs = Vec::new();
        for node in nodes {
            let kind = match self.module.nodes[node.index()] {
                ModuleNode::Remote(instance, inner) => {
                    let world = self.position.as_ref().map(|position| &position.world);
                    let ports = world.map_or(&[][..], |w| &w.unit(instance).module.ports);
                    let index = port_position(ports, inner);
                    let index = index.map(super::module::RemoteBranch::Port);
                    index.map(|port| BranchKind::Remote(instance, port))
                }
                ModuleNode::Net(net, _) => {
                    // The ports may not be known yet.
                    let known = port_position(&self.module.ports, node);
                    let port = self.net_facts[net.index()].direction.is_some();
                    known.or(port.then_some(u32::MAX)).map(BranchKind::Port)
                }
            };
            let Some(kind) = kind else {
                let message = format!("`{}` is no port", name.text());
                return Err(self.error(name.place(), "unknown-port", message));
            };
            pairs.push((kind, node, None));
        }
        Ok(Ends { pairs, bus })
    }

    /// Corrects branches through ports that were declared before the ports
    /// were complete.
    pub fn finish_port_branches(&mut self) {
        for branch in &mut self.module.branches {
            if branch.kind == BranchKind::Port(u32::MAX) {
                let port = port_position(&self.module.ports, branch.positive);
                branch.kind = BranchKind::Port(port.unwrap_or(0));
            }
        }
    }

    fn branch_declarator(&mut self, ends: &Ends, declarator: Node<'t>, name: Leaf<'t>) -> Outcome {
        let mut pairs = ends.pairs.clone();
        let range = match self.dimensions(declarator)?.as_slice() {
            [] if ends.bus => Some(Range { first: 0, last: to_u32(pairs.len() - 1).cast_signed() }),
            [] => None,
            [range] => {
                if !ends.bus {
                    pairs = vec![pairs[0]; range.len()];
                }
                Some(*range)
            }
            _ => {
                let message = "branches can have one range only";
                return Err(self.error(declarator.place(), "invalid-range", message));
            }
        };
        if range.is_some_and(|range| range.len() != pairs.len()) {
            let message = format!("the range must have {} elements", pairs.len());
            return Err(self.error(declarator.place(), "wrong-size", message));
        }
        self.session.reserve(pairs.len(), name.place())?;
        let mut ids = Vec::with_capacity(pairs.len());
        for (index, (kind, positive, negative)) in pairs.into_iter().enumerate() {
            let discipline = self.common_discipline(positive, negative, name.place())?;
            let full = self.full_name(name.text());
            let full = match range {
                Some(range) => format!("{full}[{}]", range.index(index)).into(),
                None => full,
            };
            ids.push(BranchId::new(self.module.branches.len()));
            self.module.branches.push(Branch {
                name: Some(full),
                kind,
                positive,
                negative,
                discipline,
                place: name.place(),
            });
        }
        self.declare(name.text(), Symbol::Branch(ids.into(), range), name.place())
    }

    /// The discipline of a branch between two nodes, which must have
    /// compatible ones.
    pub fn common_discipline(
        &self,
        positive: NodeId,
        negative: Option<NodeId>,
        place: Place,
    ) -> Outcome<DisciplineId> {
        let first = self.node_discipline(positive, place)?;
        let Some(negative) = negative else { return Ok(first) };
        let second = self.node_discipline(negative, place)?;
        let natures = self.session.natures();
        if !natures.compatible(first, second) {
            let message = format!(
                "nets of the disciplines `{}` and `{}` cannot form a branch",
                natures[first].name, natures[second].name
            );
            return Err(self.error(place, "incompatible-disciplines", message));
        }
        Ok(first)
    }

    fn node_discipline(&self, node: NodeId, place: Place) -> Outcome<DisciplineId> {
        let net = match (self.module.nodes[node.index()], &self.position) {
            (ModuleNode::Net(net, _), _) => &self.module.nets[net.index()],
            (ModuleNode::Remote(instance, node), Some(position)) => {
                let module = &position.world.unit(instance).module;
                match module.nodes[node.index()] {
                    ModuleNode::Net(net, _) => &module.nets[net.index()],
                    ModuleNode::Remote(..) => return Err(Reported),
                }
            }
            _ => return Err(Reported),
        };
        net.discipline.ok_or_else(|| {
            let message = format!("the net `{}` has no discipline", net.name);
            let help = format!("declare it, for example with `electrical {};`", net.name);
            self.error_help(place, "no-discipline", message, help)
        })
    }

    /// The elements that an index selects from the branches of a vector.
    pub fn one_branch(
        &mut self,
        ids: &[BranchId],
        range: Option<Range>,
        name: &Segment<'t>,
    ) -> Outcome<BranchId> {
        let (positions, several) = self.select(range, name)?;
        if several {
            let message = format!("`{}` stands for several branches", name.name.text());
            let help = "select one with an index";
            return Err(self.error_help(name.name.place(), "index-range", message, help));
        }
        Ok(ids[positions[0]])
    }
}

/// What the terminals of a branch declaration name.
pub(crate) struct Ends {
    pub pairs: Vec<(BranchKind, NodeId, Option<NodeId>)>,
    pub bus: bool,
}

/// The position of the port that leads to a node.
pub(crate) fn port_position(ports: &[Port], node: NodeId) -> Option<u32> {
    ports.iter().position(|port| port.nodes.contains(&node)).map(to_u32)
}
