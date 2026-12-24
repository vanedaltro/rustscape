//! Finding what a name stands for, also in other instances.

use std::rc::Rc;

use super::module::{InstanceId, NodeId};
use super::structure::{StaticModule, static_module};
use super::unit::{Symbol, Unit};
use super::value::Range;
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Element, Kind, Leaf, Node, Place};

/// One part of a name between points.
#[derive(Clone)]
pub(crate) struct Segment<'t> {
    pub name: Leaf<'t>,
    pub indices: Vec<Node<'t>>,
}

/// Where a name was found.
#[derive(Clone)]
pub(crate) enum Location<'t> {
    /// In this module.
    Own,
    /// In another instance.
    Instance(InstanceId),
    /// In a module that no instance uses, which has only parameters.
    Static(Rc<StaticModule<'t>>),
}

pub(crate) struct Found<'t> {
    pub symbol: Symbol,
    pub location: Location<'t>,
    /// The scope that declares it.
    pub scope: usize,
    /// The last part of the name.
    pub last: Segment<'t>,
}

/// The parts of a [`Kind::Name`] and whether it begins with `$root`.
pub(crate) fn segments(node: Node<'_>) -> (bool, Vec<Segment<'_>>) {
    let mut root = false;
    let mut result: Vec<Segment<'_>> = Vec::new();
    for child in node.children() {
        match child {
            Element::Leaf(leaf) if leaf.is("$root") => root = true,
            Element::Leaf(leaf) if leaf.is(".") => {}
            Element::Leaf(name) => result.push(Segment { name, indices: Vec::new() }),
            Element::Node(index) => {
                if let Some(last) = result.last_mut() {
                    last.indices.push(index);
                }
            }
        }
    }
    (root, result)
}

/// The place from which a name goes on after a point.
#[derive(Clone, Copy)]
struct Step {
    /// Nothing stands for this module.
    instance: Option<InstanceId>,
    scope: usize,
}

impl<'t> Unit<'_, 't> {
    /// Reports a name that stands for nothing.
    pub fn unknown(&self, name: Leaf<'t>) -> Reported {
        let text = name.text();
        if let Some(place) = self.later.get(text) {
            let message = format!("`{text}` is used before its declaration");
            let error = rustscape_ir::Diagnostic::error("unknown-name", message);
            let error = self.session.at(error, name.place(), "used here");
            return self.session.push(self.session.at(error, *place, "declared here"));
        }
        let message = format!("the name `{text}` is not declared");
        let mut known: Vec<&str> = Vec::new();
        let mut scope = Some(self.scope);
        while let Some(index) = scope {
            known.extend(self.scopes[index].symbols.keys());
            scope = self.scopes[index].parent;
        }
        match closest(text, known) {
            Some(near) => {
                let help = format!("did you mean `{near}`?");
                self.error_help(name.place(), "unknown-name", message, help)
            }
            None => self.error(name.place(), "unknown-name", message),
        }
    }

    /// Finds what a [`Kind::Name`] stands for.
    pub fn resolve(&mut self, node: Node<'t>) -> Outcome<Found<'t>> {
        let (root, segments) = segments(node);
        self.resolve_segments(root, &segments, node.place())
    }

    pub fn resolve_segments(
        &mut self,
        root: bool,
        segments: &[Segment<'t>],
        place: Place,
    ) -> Outcome<Found<'t>> {
        let [first, rest @ ..] = segments else {
            return Err(self.error(place, "unexpected", "`$root` needs a name after it"));
        };
        let own = if root { None } else { self.lookup(first.name.text()) };
        if let Some((symbol, scope)) = own {
            let inner = matches!(symbol, Symbol::Block(..) | Symbol::Loop(_) | Symbol::Instance(_));
            if rest.is_empty() {
                let location = Location::Own;
                return Ok(Found { symbol, location, scope, last: first.clone() });
            }
            if inner {
                let from = Step { instance: None, scope };
                return self.descend(from, symbol, segments);
            }
            if matches!(symbol, Symbol::Failed) {
                return Err(Reported);
            }
            let message = format!("`{}` has no names within it", first.name.text());
            return Err(self.error(first.name.place(), "unknown-name", message));
        }
        if rest.is_empty() && !root {
            return Err(self.unknown(first.name));
        }
        self.resolve_outside(root, segments)
    }

    /// Finds a name that begins with an instance above this one, or with a
    /// module.
    fn resolve_outside(&mut self, root: bool, segments: &[Segment<'t>]) -> Outcome<Found<'t>> {
        let first = &segments[0];
        let name = first.name.text();
        if self.declaring {
            let message = "the declaration of a parameter cannot refer to another module";
            return Err(self.error(first.name.place(), "misplaced", message));
        }
        if let Some(position) = self.position.clone() {
            let mut above = (!root).then_some(position.instance);
            while let Some(instance) = above {
                if position.world.module_name(instance) == name {
                    let from = Step { instance: Some(instance), scope: 0 };
                    return self.next(from, segments);
                }
                above = position.world.parent(instance);
                let Some(parent) = above else { break };
                let symbol = position.world.unit(parent).scopes[0].symbols.get(name);
                if let Some((
                    symbol @ (Symbol::Block(..) | Symbol::Loop(_) | Symbol::Instance(_)),
                    _,
                )) = symbol
                {
                    let from = Step { instance: Some(parent), scope: 0 };
                    return self.descend(from, symbol.clone(), segments);
                }
            }
            if let Some(top) = position.world.find(name) {
                return self.next(Step { instance: Some(top), scope: 0 }, segments);
            }
        }
        if let (Some(node), [_, last]) = (self.session.library.by_name.get(name), segments) {
            let above = self.above.get(name).cloned();
            let own = self.position.is_none() && *self.module.name == *name;
            let is_static = above.is_none() && !own;
            let module = match above {
                _ if own => Rc::new(self.parameters_by_name()),
                Some(module) => module,
                None => static_module(self.session, *node, first.name.place())?,
            };
            if let Some(id) = module.names.get(last.name.text()) {
                let symbol = Symbol::Parameter(*id);
                if is_static {
                    let used = (node.place(), *id, first.name.place());
                    self.session.static_uses.borrow_mut().insert(used);
                }
                let location = Location::Static(module);
                return Ok(Found { symbol, location, scope: 0, last: last.clone() });
            }
            let message = format!("the module `{name}` is not part of the design");
            let help = "only the parameters of such a module can be used";
            return Err(self.error_help(last.name.place(), "unknown-name", message, help));
        }
        if self.position.is_none() {
            let message = "a declaration cannot refer to another instance";
            return Err(self.error(first.name.place(), "misplaced", message));
        }
        Err(self.unknown(first.name))
    }

    /// The instance with a path.
    pub fn instance_named(
        &mut self,
        root: bool,
        segments: &[Segment<'t>],
        place: Place,
    ) -> Outcome<InstanceId> {
        let own = if root { None } else { self.lookup(segments[0].name.text()) };
        let found = match own {
            Some((symbol @ (Symbol::Block(..) | Symbol::Loop(_) | Symbol::Instance(_)), scope)) => {
                self.descend(Step { instance: None, scope }, symbol, segments)?
            }
            _ => self.resolve_outside(root, segments)?,
        };
        // A path of several parts was followed only up to the last one.
        let found = if segments.len() > 1 {
            let instance = match found.location {
                Location::Instance(instance) => Some(instance),
                _ => None,
            };
            let from = Step { instance, scope: found.scope };
            self.descend(from, found.symbol, std::slice::from_ref(&found.last))?
        } else {
            found
        };
        match (found.symbol, found.location) {
            (Symbol::Instance(None), Location::Instance(instance)) => Ok(instance),
            _ => Err(self.error(place, "unknown-name", "this names no instance")),
        }
    }

    /// Goes on with the second of the segments in a scope.
    fn next(&mut self, from: Step, segments: &[Segment<'t>]) -> Outcome<Found<'t>> {
        let [first, rest @ ..] = segments else { return Err(Reported) };
        let Some(next) = rest.first() else {
            let location = from.instance.map_or(Location::Own, Location::Instance);
            let last = first.clone();
            return Ok(Found { symbol: Symbol::Instance(None), location, scope: from.scope, last });
        };
        let position = self.position.clone();
        let symbols = match (from.instance, &position) {
            (Some(instance), Some(position)) => {
                &position.world.unit(instance).scopes[from.scope].symbols
            }
            _ => &self.scopes[from.scope].symbols,
        };
        let name = next.name.text();
        let Some((symbol, _)) = symbols.get(name) else {
            let message = format!("`{}` has no `{name}`", first.name.text());
            let near = closest(name, symbols.keys().copied());
            return Err(match near {
                Some(near) => {
                    let help = format!("did you mean `{near}`?");
                    self.error_help(next.name.place(), "unknown-name", message, help)
                }
                None => self.error(next.name.place(), "unknown-name", message),
            });
        };
        let symbol = symbol.clone();
        if rest.len() == 1 {
            if matches!(symbol, Symbol::Failed) {
                return Err(Reported);
            }
            let own = position.map(|position| position.instance) == from.instance;
            let location = match from.instance {
                Some(instance) if !own => Location::Instance(instance),
                _ => Location::Own,
            };
            return Ok(Found { symbol, location, scope: from.scope, last: next.clone() });
        }
        self.descend(from, symbol, rest)
    }

    /// Enters the block or instance that the first of the segments names.
    fn descend(
        &mut self,
        from: Step,
        symbol: Symbol,
        segments: &[Segment<'t>],
    ) -> Outcome<Found<'t>> {
        let first = &segments[0];
        let place = first.name.place();
        let name = first.name.text();
        let index = match first.indices.as_slice() {
            [] => None,
            [index] => Some(self.single_index(*index)?),
            _ => return Err(self.error(place, "index-range", "only one index is possible here")),
        };
        let step = match (symbol, index) {
            (Symbol::Block(scope, _), None) => Step { scope, ..from },
            (Symbol::Loop(blocks), Some(index)) => {
                let Some((_, scope)) = blocks.iter().find(|(other, _)| *other == index) else {
                    let message = format!("the loop made no `{name}[{index}]`");
                    return Err(self.error(place, "index-range", message));
                };
                Step { scope: *scope, ..from }
            }
            (Symbol::Instance(range), index) if range.is_some() == index.is_some() => {
                let Some(position) = &self.position else {
                    let message = "a declaration cannot refer to another instance";
                    return Err(self.error(place, "misplaced", message));
                };
                let world = &position.world;
                let prefix = match from.instance {
                    Some(instance) => &world.unit(instance).scopes[from.scope].prefix,
                    None => &self.scopes[from.scope].prefix,
                };
                let base = world.path(from.instance.unwrap_or(position.instance));
                let index = index.map_or(String::new(), |index| format!("[{index}]"));
                let path = format!("{base}.{prefix}{name}{index}");
                let Some(instance) = world.find(&path) else {
                    if self.session.has_errors() {
                        // Its own mistakes kept it out of the design.
                        return Err(Reported);
                    }
                    let message = format!("there is no instance `{path}`");
                    return Err(self.error(place, "unknown-name", message));
                };
                Step { instance: Some(instance), scope: 0 }
            }
            (Symbol::Failed, _) => return Err(Reported),
            (Symbol::Loop(_) | Symbol::Instance(Some(_)), None) => {
                let message = format!("`{name}` stands for several and needs an index");
                return Err(self.error(place, "index-range", message));
            }
            (Symbol::Block(..) | Symbol::Instance(None), Some(_)) => {
                let message = format!("`{name}` is only one and takes no index");
                return Err(self.error(place, "index-range", message));
            }
            _ => {
                let message = format!("`{name}` has no names within it");
                return Err(self.error(place, "unknown-name", message));
            }
        };
        self.next(step, segments)
    }

    /// The constant index of a [`Kind::Index`] that names one element.
    pub fn single_index(&mut self, node: Node<'t>) -> Outcome<i32> {
        let mut values = node.expressions();
        match (values.next(), values.next()) {
            (Some(value), None) => self.constant_integer(value),
            _ => Err(self.error(node.place(), "index-range", "one element is needed here")),
        }
    }

    /// The nodes that a name, an element or a part of a bus stands for, and
    /// whether they are a bus.
    pub fn net_nodes(&mut self, node: Node<'t>) -> Outcome<(Vec<NodeId>, bool)> {
        let found = self.resolve(node)?;
        let net = match found.symbol {
            Symbol::Net(net) => net,
            Symbol::Failed => return Err(Reported),
            _ => {
                let message = format!("`{}` is no net", node.text());
                return Err(self.error(node.place(), "type-mismatch", message));
            }
        };
        let module = match (&found.location, &self.position) {
            (Location::Instance(instance), Some(position)) => {
                &position.world.unit(*instance).module
            }
            _ => &self.module,
        };
        let (range, first) = (module.nets[net.index()].range, module.nets[net.index()].first);
        let (positions, bus) = self.select(range, &found.last)?;
        let nodes = positions.into_iter().map(|index| NodeId::new(first.index() + index));
        let nodes = match found.location {
            Location::Instance(instance) => nodes.map(|node| self.remote(instance, node)).collect(),
            _ => nodes.collect(),
        };
        Ok((nodes, bus))
    }

    /// The node of this module that stands for one of another instance.
    pub fn remote(&mut self, instance: InstanceId, node: NodeId) -> NodeId {
        let next = NodeId::new(self.module.nodes.len());
        let known = *self.remote_nodes.entry((instance, node)).or_insert(next);
        if known == next {
            self.module.nodes.push(super::module::ModuleNode::Remote(instance, node));
        }
        known
    }

    /// The positions that the indices after a name select, and whether they
    /// are several.
    pub fn select(
        &mut self,
        range: Option<Range>,
        name: &Segment<'t>,
    ) -> Outcome<(Vec<usize>, bool)> {
        let text = name.name.text();
        let place = name.name.place();
        let (range, index) = match (range, name.indices.as_slice()) {
            (None, []) => return Ok((vec![0], false)),
            (Some(range), []) => return Ok(((0..range.len()).collect(), true)),
            (Some(range), [index]) => (range, *index),
            (None, _) => {
                let message = format!("`{text}` is no bus and takes no index");
                return Err(self.error(place, "index-range", message));
            }
            (Some(_), _) => {
                let message = format!("`{text}` takes only one index");
                return Err(self.error(place, "index-range", message));
            }
        };
        let outside = |unit: &Self, index: i32| {
            let message = format!("the index {index} is not in the range {range} of `{text}`");
            unit.error(name.indices[0].place(), "index-range", message)
        };
        let values: Vec<Node<'t>> = index.expressions().collect();
        let first = self.constant_integer(values[0])?;
        let Some(second) = values.get(1) else {
            let position = range.position(first).ok_or_else(|| outside(self, first))?;
            return Ok((vec![position], false));
        };
        let second = self.constant_integer(*second)?;
        let falling = range.first > range.last;
        let (from, to) = if index.has(":") {
            (first, second)
        } else {
            // `[base +: width]` and `[base -: width]`
            let width = second.saturating_sub(1);
            if width < 0 {
                let message = "the width must be positive";
                return Err(self.error(index.place(), "index-range", message));
            }
            let other = if index.has("+:") {
                first.saturating_add(width)
            } else {
                first.saturating_sub(width)
            };
            let (low, high) = (first.min(other), first.max(other));
            if falling { (high, low) } else { (low, high) }
        };
        let from = range.position(from).ok_or_else(|| outside(self, from))?;
        let to = range.position(to).ok_or_else(|| outside(self, to))?;
        if from > to {
            let message = format!("the part runs against the direction of the range {range}");
            return Err(self.error(index.place(), "index-range", message));
        }
        Ok(((from..=to).collect(), true))
    }
}

/// Whether a node is a name of one part without indices.
pub(crate) fn simple_name(node: Node<'_>) -> Option<Leaf<'_>> {
    let single = node.kind() == Kind::Name && node.children().count() == 1;
    node.leaves().next().filter(|_| single)
}
