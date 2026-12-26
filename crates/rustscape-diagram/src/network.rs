//! Parts and connections of a component.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{
    ChildId, Component, ComponentId, ExprId, Library, Node, NodeId, NodeRef, Op, Port, VariableKind,
};
use rustscape_lang::model::Project;

use crate::hints::{Hints, stem};
use crate::picture::{Block, BlockKind, BlockPort, Carrier, Diagram, End, Role, Side, Wire};

/// A node of a part or of the component, or a member of a bundle.
type Point = (Option<usize>, NodeRef);

/// A node without a choice of its members.
type Whole = (Option<usize>, usize);

fn point_of(port: &Port) -> Point {
    (port.child.map(ChildId::index), port.node)
}

fn whole((part, at): &Point) -> Whole {
    (*part, at.node.index())
}

/// The part of a signal and its name there.
type Source = (Option<usize>, String);

/// Points that are joined.
#[derive(Default)]
struct Nets {
    /// The position of each point, and another point of its net.
    points: BTreeMap<Point, usize>,
    parents: Vec<usize>,
}

impl Nets {
    fn point(&mut self, point: Point) -> usize {
        let next = self.parents.len();
        let position = *self.points.entry(point).or_insert(next);
        if position == next {
            self.parents.push(next);
        }
        position
    }

    fn root(&mut self, mut position: usize) -> usize {
        while self.parents[position] != position {
            self.parents[position] = self.parents[self.parents[position]];
            position = self.parents[position];
        }
        position
    }

    fn join(&mut self, a: Point, b: Point) {
        let (a, b) = (self.point(a), self.point(b));
        let (a, b) = (self.root(a), self.root(b));
        self.parents[a.max(b)] = a.min(b);
    }

    /// The points of each net, in the order in which they were first joined.
    fn list(mut self) -> Vec<Vec<Point>> {
        let mut found: BTreeMap<usize, Vec<Point>> = BTreeMap::new();
        for (point, position) in std::mem::take(&mut self.points) {
            found.entry(self.root(position)).or_default().push(point);
        }
        found.into_values().collect()
    }
}

struct Builder<'a> {
    project: &'a Project,
    library: &'a Library,
    component: &'a Component,
    hints: Hints,
    blocks: Vec<Block>,
    wires: Vec<Wire>,
}

/// Which part an atom belongs to and which variable it is there; `None` for
/// the component itself. Variables further inside have the names of the parts
/// in front.
fn variable(
    library: &Library,
    component: &Component,
    op: &Op,
) -> Option<(Option<usize>, String, VariableKind)> {
    match op {
        Op::Variable(id) => {
            let own = component.variables.get(id.index())?;
            Some((None, own.name.clone(), own.kind))
        }
        Op::Member(child, inner) => {
            let own = component.children.get(child.index())?;
            let (deeper, name, kind) = variable(library, library.component(own.component), inner)?;
            let deeper = deeper.and_then(|position| {
                let part = library.component(own.component).children.get(position)?;
                Some(format!("{}.{name}", part.name))
            });
            Some((Some(child.index()), deeper.unwrap_or(name), kind))
        }
        _ => None,
    }
}

/// The number of parts in a picture with some levels.
pub fn count(library: &Library, id: ComponentId, levels: usize) -> usize {
    fn below(
        library: &Library,
        id: ComponentId,
        levels: usize,
        known: &mut BTreeMap<(usize, usize), usize>,
    ) -> usize {
        if let Some(count) = known.get(&(id.index(), levels)) {
            return *count;
        }
        let mut count = 0_usize;
        for child in &library.component(id).children {
            let inside =
                if levels > 1 { below(library, child.component, levels - 1, known) } else { 0 };
            count = count.saturating_add(1).saturating_add(inside);
        }
        known.insert((id.index(), levels), count);
        count
    }
    below(library, id, levels, &mut BTreeMap::new())
}

/// The parts and connections of a component. With `all`, its own connection
/// points are also there if nothing is connected to them.
pub fn diagram(
    project: &Project,
    library: &Library,
    id: ComponentId,
    levels: usize,
    all: bool,
) -> Diagram {
    let component = library.component(id);
    let hints = Hints::new(project, &component.name);
    let (blocks, wires) = (Vec::new(), Vec::new());
    let mut builder = Builder { project, library, component, hints, blocks, wires };
    builder.parts(levels);
    if builder.hints.mechanism {
        builder.mechanism();
    }
    builder.nodes();
    builder.signals();
    if all {
        builder.own_ports();
    }
    Diagram { name: component.name.clone(), blocks: builder.blocks, wires: builder.wires }
}

impl Builder<'_> {
    fn parts(&mut self, levels: usize) {
        let mut known: BTreeMap<&str, Hints> = BTreeMap::new();
        for child in &self.component.children {
            let own = self.library.component(child.component);
            let hints =
                known.entry(&own.name).or_insert_with(|| Hints::new(self.project, &own.name));
            let mut ports = Vec::new();
            for node in &own.nodes {
                ports.push(self.node_port(hints, node, ports.len()));
            }
            for variable in &own.variables {
                let output = hints.outputs.iter().any(|name| name == stem(&variable.name));
                let input = variable.kind == VariableKind::Input;
                if input || output {
                    ports.push(signal_port(
                        hints,
                        &variable.name,
                        input,
                        if input { Role::Input } else { Role::Output },
                    ));
                }
            }
            let composite = !own.children.is_empty() || hints.mechanism;
            let inside = (composite && levels > 1).then(|| {
                Box::new(diagram(self.project, self.library, child.component, levels - 1, false))
            });
            self.blocks.push(Block {
                name: child.name.clone(),
                component: own.name.clone(),
                kind: BlockKind::Part,
                ports,
                composite,
                inside,
                place: self.hints.places.get(&child.name).copied(),
                turn: self.hints.turn(&child.name),
            });
        }
    }

    /// Bodies and joints.
    fn mechanism(&mut self) {
        let (mut blocks, mut wires) = (std::mem::take(&mut self.blocks), Vec::new());
        let project = self.project;
        let name = self.component.name.clone();
        let hints = self.hints.clone();
        crate::mechanism::draw(
            (project, &hints),
            &name,
            &mut blocks,
            &mut wires,
            |blocks, name| {
                std::mem::swap(&mut self.blocks, blocks);
                let position = self.component.nodes.iter().position(|node| node.name == name);
                let end = position.and_then(|position| {
                    let node = NodeId::from_index(u32::try_from(position).ok()?);
                    Some(self.end((None, NodeRef { node, member: None }), false))
                });
                std::mem::swap(&mut self.blocks, blocks);
                end
            },
        );
        self.blocks = blocks;
        self.wires.extend(wires);
    }

    /// The port for a node. Without a hint, the first is at the left and the
    /// next at the right.
    fn node_port(&self, hints: &Hints, node: &Node, position: usize) -> BlockPort {
        let usual = if position.is_multiple_of(2) { Side::Left } else { Side::Right };
        BlockPort {
            name: node.name.clone(),
            label: hints.label(&node.name),
            side: hints.side(&node.name).unwrap_or(usual),
            carrier: Carrier::Domain(self.library.domain(node.domain).name.clone()),
            role: Role::Node,
        }
    }

    /// A block for something of the component itself that others connect to.
    fn own_block(
        &mut self,
        name: &str,
        side: Side,
        (carrier, role): (Carrier, Role),
        kind: BlockKind,
    ) -> End {
        let known = self.blocks.iter().position(|b| b.kind == BlockKind::Port && b.name == name);
        let block = known.filter(|_| kind == BlockKind::Port).unwrap_or(self.blocks.len());
        if block == self.blocks.len() {
            // What is at the left of the component is left of all parts, so its
            // wire begins at the right.
            let side = if side == Side::Left { Side::Right } else { Side::Left };
            let port =
                BlockPort { name: name.to_owned(), label: String::new(), side, carrier, role };
            self.blocks.push(Block {
                name: name.to_owned(),
                component: String::new(),
                kind,
                ports: vec![port],
                composite: false,
                inside: None,
                place: self.hints.places.get(name).copied().filter(|_| kind == BlockKind::Port),
                turn: if kind == BlockKind::Port { self.hints.turn(name) } else { 0 },
            });
        }
        End { block, port: 0 }
    }

    fn nodes(&mut self) {
        let mut nets = Nets::default();
        let mut incident: HashMap<Whole, Vec<usize>> = HashMap::new();
        for (position, connection) in self.component.connections.iter().enumerate() {
            let [a, b] = connection.ports.map(|port| point_of(&port));
            nets.join(a, b);
            for end in [a, b] {
                incident.entry(whole(&end)).or_default().push(position);
            }
        }
        let grounds: BTreeSet<Point> =
            self.component.grounds.iter().map(|(port, _)| point_of(port)).collect();
        for ground in &grounds {
            nets.point(*ground);
        }
        let mut done: BTreeSet<Vec<Whole>> = BTreeSet::new();
        for net in nets.list() {
            let grounded = net.iter().any(|point| grounds.contains(point));
            // A connection of bundles is one for each member, but one wire.
            let bundle = net.iter().all(|(_, at)| at.member.is_some());
            if bundle && !grounded && self.is_whole(&net, &incident) {
                if done.insert(net.iter().map(whole).collect()) {
                    let ends = net.iter().map(|point| self.end(*point, false)).collect();
                    self.wire(ends);
                }
                continue;
            }
            let mut ends: Vec<End> = net.iter().map(|point| self.end(*point, true)).collect();
            if grounded && let Some(first) = ends.first() {
                let carrier = self.blocks[first.block].ports[first.port].carrier.clone();
                ends.push(self.own_block(
                    "*",
                    Side::Right,
                    (carrier, Role::Node),
                    BlockKind::Reference,
                ));
            }
            self.wire(ends);
        }
    }

    /// Adds a wire. Ends at one port, such as at two members of a bundle that
    /// are joined, count once.
    fn wire(&mut self, mut ends: Vec<End>) {
        ends.sort_unstable();
        ends.dedup();
        if let Some(first) = ends.first() {
            let carrier = self.blocks[first.block].ports[first.port].carrier.clone();
            self.wires.push(Wire { carrier, ends });
        }
    }

    /// The node that a point belongs to.
    fn node(&self, (part, at): Point) -> Option<&Node> {
        let component = match part {
            Some(part) => self.library.component(self.component.children.get(part)?.component),
            None => self.component,
        };
        component.nodes.get(at.node.index())
    }

    /// Whether the nodes of a net are joined in the same way with all their
    /// members.
    fn is_whole(&self, net: &[Point], incident: &HashMap<Whole, Vec<usize>>) -> bool {
        let mut joined: BTreeMap<u32, BTreeSet<[Whole; 2]>> = BTreeMap::new();
        for point in net {
            for position in incident.get(&whole(point)).into_iter().flatten() {
                let ends = self.component.connections[*position].ports.map(|port| point_of(&port));
                let [Some(a), Some(b)] = ends.map(|(_, at)| at.member) else { return false };
                if a != b {
                    return false;
                }
                let mut nodes = ends.map(|end| whole(&end));
                nodes.sort_unstable();
                joined.entry(a).or_default().insert(nodes);
            }
        }
        let count = |point: &Point| {
            self.node(*point).map_or(0, |node| self.library.domain(node.domain).members.len())
        };
        let mut all = joined.values();
        let first = all.next();
        net.iter().all(|point| count(point) == joined.len())
            && all.all(|other| Some(other) == first)
    }

    /// The end of a wire at a node, or at a member of it if `exact`.
    fn end(&mut self, point: Point, exact: bool) -> End {
        let (part, at) = point;
        let Some(node) = self.node(point) else { return End { block: 0, port: 0 } };
        let members = &self.library.domain(node.domain).members;
        let member = at.member.filter(|_| exact).and_then(|k| members.get(k as usize));
        let name = member.map_or_else(|| node.name.clone(), |m| format!("{}.{}", node.name, m.0));
        let domain = self.library.domain(member.map_or(node.domain, |member| member.1));
        let carrier = Carrier::Domain(domain.name.clone());
        let Some(block) = part else {
            let position = self.component.nodes.iter().position(|own| std::ptr::eq(own, node));
            let even = position.is_none_or(|position| position.is_multiple_of(2));
            let usual = if even { Side::Left } else { Side::Right };
            let side = self.hints.side(&node.name).unwrap_or(usual);
            return self.own_block(&name, side, (carrier, Role::Node), BlockKind::Port);
        };
        let ports = &self.blocks[block].ports;
        if let Some(port) = ports.iter().position(|port| port.name == name) {
            return End { block, port };
        }
        let whole = ports.iter().find(|port| port.name == node.name);
        let side = whole.map_or(Side::Left, |port| port.side);
        self.port(block, BlockPort { label: name.clone(), name, side, carrier, role: Role::Node })
    }

    /// Adds blocks for all connection points of the component that have none.
    fn own_ports(&mut self) {
        let component = self.component;
        for position in 0..component.nodes.len() {
            if let Ok(position) = u32::try_from(position) {
                let node = NodeId::from_index(position);
                self.end((None, NodeRef { node, member: None }), false);
            }
        }
        for variable in &component.variables {
            let input = variable.kind == VariableKind::Input;
            if input || self.hints.outputs.iter().any(|name| name == stem(&variable.name)) {
                self.signal_end(None, &variable.name, input);
            }
        }
    }

    fn port(&mut self, block: usize, port: BlockPort) -> End {
        let ports = &mut self.blocks[block].ports;
        ports.push(port);
        End { block, port: ports.len() - 1 }
    }

    /// The end of a wire at a signal, whose port may be deep inside a part.
    fn signal_end(&mut self, part: Option<usize>, name: &str, input: bool) -> End {
        let Some(block) = part else {
            let usual = if input { Side::Left } else { Side::Right };
            let side = self.hints.side(name).unwrap_or(usual);
            let role = if input { Role::Input } else { Role::Output };
            return self.own_block(name, side, (Carrier::Signal, role), BlockKind::Port);
        };
        let known = self.blocks[block].ports.iter().position(|port| port.name == name);
        known.map_or_else(
            || self.port(block, signal_port(&Hints::default(), name, input, Role::Inner)),
            |port| End { block, port },
        )
    }

    fn signals(&mut self) {
        let (library, component) = (self.library, self.component);
        let of = |atom: ExprId| variable(library, component, component.graph.op(atom));
        let supplied: HashMap<ExprId, usize> =
            component.supplied.iter().enumerate().map(|(k, (id, _))| (*id, k)).collect();
        // Users of each source, by the part and the name of the source.
        let mut users: Vec<(Source, Vec<End>)> = Vec::new();
        for equation in &component.equations {
            let atoms: Vec<ExprId> = component
                .graph
                .reachable(&[equation.residual])
                .into_iter()
                .filter(|id| of(*id).is_some())
                .collect();
            let own_output = |atom: &ExprId| {
                of(*atom).is_some_and(|(part, name, _)| {
                    part.is_none() && self.hints.outputs.iter().any(|own| own == stem(&name))
                })
            };
            let foreign = |atom: &ExprId| of(*atom).is_some_and(|(part, ..)| part.is_some());
            // The one that is given a value, and those the value comes from.
            let target = atoms.iter().find(|atom| supplied.contains_key(atom)).or_else(|| {
                atoms.iter().find(|atom| own_output(atom) && atoms.iter().any(foreign))
            });
            let Some((part, name, _)) = target.and_then(|target| of(*target)) else { continue };
            let target = target.copied();
            let input = part.is_some();
            let end = self.signal_end(part, &name, input);
            for atom in atoms.into_iter().filter(|atom| Some(*atom) != target) {
                let Some((part, name, kind)) = of(atom) else { continue };
                let shown = part.is_some() || kind == VariableKind::Input;
                if !shown {
                    continue;
                }
                let source = (part, name);
                match users.iter_mut().find(|(other, _)| *other == source) {
                    Some((_, ends)) => ends.push(end),
                    None => users.push((source, vec![end])),
                }
            }
        }
        for ((part, name), ends) in users {
            let source = self.signal_end(part, &name, part.is_none());
            let mut all = vec![source];
            for end in ends {
                if !all.contains(&end) {
                    all.push(end);
                }
            }
            self.wires.push(Wire { carrier: Carrier::Signal, ends: all });
        }
    }
}

fn signal_port(hints: &Hints, name: &str, input: bool, role: Role) -> BlockPort {
    let usual = if input { Side::Left } else { Side::Right };
    BlockPort {
        name: name.to_owned(),
        label: hints.label(name),
        side: hints.side(name).unwrap_or(usual),
        carrier: Carrier::Signal,
        role,
    }
}
