//! Instances of modules, and the values they give to parameters.

use std::fmt::Write;

use rustscape_ir::Diagnostic;

use super::declare::sizes;
use super::module::NodeId;
use super::name::segments;
use super::net::{Head, heads};
use super::session::{MIXED_SIGNAL, Session};
use super::structure::items;
use super::unit::{Symbol, Unit};
use super::value::{Range, Value};
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Kind, Leaf, Node, Place};

/// A value that an instance or `defparam` gives to a parameter.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Given {
    pub name: String,
    pub values: Vec<Value>,
    /// The sizes of an array; none for a single value.
    pub sizes: Vec<usize>,
    /// Only the number of values matters: they come from outside the program.
    pub flat: bool,
    /// Whether it depends on no parameter of the module around it.
    pub fixed: bool,
    pub place: Place,
}

/// An instance, or an array of them, within a module.
#[derive(Clone)]
pub(crate) struct Child<'t> {
    pub node: Node<'t>,
    /// The name of the module or paramset.
    pub target: Leaf<'t>,
    /// Its name after those of the blocks around it.
    pub name: String,
    pub range: Option<Range>,
    pub scope: usize,
    pub given: Vec<Given>,
    /// The nets at the ports, once all instances are known.
    pub links: Vec<Link>,
}

/// The nets that are connected to a port.
#[derive(Clone)]
pub(crate) struct Link {
    pub port: usize,
    pub nodes: Vec<NodeId>,
    pub place: Place,
}

/// A value for a parameter somewhere else.
#[derive(Clone)]
pub(crate) struct Defparam<'t> {
    /// Whether the path begins in this module.
    pub own: bool,
    /// The parts of the path with their indices.
    pub path: Vec<String>,
    /// The names of the generate blocks around it, each followed by a point.
    pub block: String,
    pub given: Given,
    pub node: Node<'t>,
}

/// What can be instantiated.
#[derive(Clone)]
pub(crate) enum Target<'t> {
    Module(Node<'t>),
    Paramset(Vec<Node<'t>>),
}

impl<'t> Session<'t> {
    pub fn target(&self, name: Leaf<'t>) -> Outcome<Target<'t>> {
        let text = name.text();
        if let Some(module) = self.library.by_name.get(text) {
            return Ok(Target::Module(*module));
        }
        if let Some(sets) = self.library.paramsets.get(text) {
            return Ok(Target::Paramset(sets.clone()));
        }
        if self.library.primitives.contains_key(text) {
            return Err(self.digital(name.place(), "a digital primitive"));
        }
        if let Some(module) = self.part(name)? {
            return Ok(Target::Module(module));
        }
        let message = format!("there is no module `{text}`");
        let known = self.library.by_name.keys().chain(self.library.paramsets.keys()).copied();
        let parts: &'t super::circuit::Parts = self.parts;
        let known = known.chain(parts.circuits.keys().chain(&parts.others).map(String::as_str));
        Err(match closest(text, known.chain(super::circuit::names())) {
            _ if text.starts_with("foundation.") => {
                let help = "components in Scape can be used if the program is a part of a project \
                            with them, as with `--verilog` of the command line";
                self.error_help(name.place(), "unknown-module", message, help)
            }
            Some(near) => {
                let help = format!("did you mean `{near}`?");
                self.error_help(name.place(), "unknown-module", message, help)
            }
            None => self.error(name.place(), "unknown-module", message),
        })
    }

    /// The port and the expression of each connection of an instance.
    pub fn connections(
        &self,
        instance: Node<'t>,
        module: Node<'t>,
    ) -> Outcome<Vec<(usize, Option<Node<'t>>, Place)>> {
        let heads = heads(module);
        let list: Vec<Node<'t>> = instance.all(Kind::Connection).collect();
        let named = list.iter().filter(|connection| connection.has(".")).count();
        if named > 0 && named < list.len() {
            let message = "connections by name and by order cannot be mixed";
            return Err(self.error(instance.place(), "wrong-arguments", message));
        }
        let mut result: Vec<(usize, Option<Node<'t>>, Place)> = Vec::new();
        for (index, connection) in list.iter().enumerate() {
            let port = match connection.name() {
                Some(name) => self.port_named(&heads, name, module)?,
                None => index,
            };
            if port >= heads.len() {
                let message = format!(
                    "`{}` has {} ports, but {} connections are given",
                    module.name().map_or("", Leaf::text),
                    heads.len(),
                    list.len()
                );
                return Err(self.error(connection.place(), "wrong-arguments", message));
            }
            if result.iter().any(|(other, ..)| *other == port) {
                let message = "the port is connected twice";
                return Err(self.error(connection.place(), "duplicate-value", message));
            }
            result.push((port, connection.expressions().next(), connection.place()));
        }
        Ok(result)
    }

    fn port_named(&self, heads: &[Head<'t>], name: Leaf<'t>, module: Node<'t>) -> Outcome<usize> {
        let circuit = self.is_circuit(module);
        let position = heads.iter().position(|head| {
            let same =
                |own: &str| own == name.text() || circuit && own.eq_ignore_ascii_case(name.text());
            head.name.is_some_and(same)
        });
        position.ok_or_else(|| {
            let module = module.name().map_or("", Leaf::text);
            let message = format!("`{module}` has no port `{}`", name.text());
            match closest(name.text(), heads.iter().filter_map(|head| head.name)) {
                Some(near) => {
                    let help = format!("did you mean `{near}`?");
                    self.error_help(name.place(), "unknown-port", message, help)
                }
                None => self.error(name.place(), "unknown-port", message),
            }
        })
    }

    /// Reports values for parameters that do not exist.
    pub fn unknown_parameters(&self, unit: &Unit<'_, 't>, explicit: usize) {
        for (given, used) in unit.given.iter().zip(&unit.used).take(explicit) {
            if *used {
                continue;
            }
            let name = &given.name;
            let again = unit.given.iter().zip(&unit.used);
            if again.into_iter().any(|(other, used)| *used && other.name == *name) {
                // It was given twice, which has its own message.
                continue;
            }
            let message = format!("`{}` has no parameter `{name}`", unit.module.name);
            let known = unit.module.parameters.iter().map(|parameter| &*parameter.name);
            let known = known.filter(|name| !super::circuit::is_internal(name));
            let error = Diagnostic::error("unknown-parameter", message);
            let mut error = self.at(error, given.place, "");
            if let Some(near) = closest(name, known) {
                error = error.help(format!("did you mean `{near}`?"));
            }
            self.push(error);
        }
    }
}

/// The names of the parameters in the order in which values can be given.
fn parameter_order(node: Node<'_>) -> Vec<&str> {
    let head = node.child(Kind::ModuleParameters).into_iter().flat_map(items);
    head.chain(items(node))
        .filter(|item| item.node.kind() == Kind::Parameter && !item.node.has("localparam"))
        .flat_map(|item| item.node.all(Kind::Declarator).collect::<Vec<_>>())
        .filter_map(|declarator| Some(declarator.name()?.text()))
        .filter(|name| !super::circuit::is_internal(name))
        .collect()
}

/// Whether an expression contains no names.
pub(crate) fn is_fixed(node: Node<'_>) -> bool {
    let mut waiting = vec![node];
    while let Some(node) = waiting.pop() {
        if node.kind() == Kind::Name {
            return false;
        }
        waiting.extend(node.nodes());
    }
    true
}

impl<'t> Unit<'_, 't> {
    /// Instances of a module.
    pub fn instances(&mut self, node: Node<'t>) {
        let Some(name) = node.name() else { return };
        let shared = self.is_shared();
        let place =
            |unit: &Self, name: Leaf<'t>| format!("{}.{}", unit.path, unit.full_name(name.text()));
        if let (true, Some(info)) = (shared, self.mixed()) {
            let analog = |instance: Node<'t>| {
                let Some(name) = instance.name() else { return false };
                let path = place(self, name);
                let first = format!("{path}[");
                info.analog.contains(&path)
                    || instance.child(Kind::Dimension).is_some()
                        && info.analog.iter().any(|own| own.starts_with(&first))
            };
            if !node.all(Kind::Instance).any(analog) {
                // Only the digital side has them.
                for name in node.all(Kind::Instance).filter_map(Node::name) {
                    self.digital_name(name);
                }
                return;
            }
        }
        for digital in [Kind::Strength, Kind::Delay] {
            if shared {
                break;
            }
            if let Some(node) = node.child(digital) {
                self.session.digital(node.place(), "a strength or delay");
            }
        }
        let target = self.session.target(name);
        let given = match (&target, node.child(Kind::ParameterValues)) {
            (Ok(target), Some(values)) => self.parameter_values(target, values),
            _ => Ok(Vec::new()),
        };
        for instance in node.all(Kind::Instance) {
            for connection in instance.all(Kind::Connection) {
                if let Some(expression) = connection.expressions().next() {
                    self.implicit_nets(expression);
                }
            }
            let Some(own) = instance.name() else {
                self.error(instance.place(), "missing-name", "the instance has no name");
                continue;
            };
            let range = match self.dimensions(instance).as_deref() {
                Ok([]) => Ok(None),
                Ok([range]) => Ok(Some(*range)),
                Ok(_) => {
                    let message = "an array of instances can have one range only";
                    Err(self.error(instance.place(), "unsupported", message))
                }
                Err(Reported) => Err(Reported),
            };
            let usable = target.is_ok() && given.is_ok();
            let symbol = match range {
                Ok(range) if usable => Symbol::Instance(range),
                _ => Symbol::Failed,
            };
            let declared = self.declare(own.text(), symbol, own.place());
            if let (Ok(range), Ok(given), true, Ok(())) = (range, &given, usable, declared) {
                self.children.push(Child {
                    node: instance,
                    target: name,
                    name: self.full_name(own.text()).to_string(),
                    range,
                    scope: self.scope,
                    given: given.clone(),
                    links: Vec::new(),
                });
            }
        }
    }

    /// The values after `#`, with the names of their parameters.
    fn parameter_values(&mut self, target: &Target<'t>, node: Node<'t>) -> Outcome<Vec<Given>> {
        let list: Vec<Node<'t>> = node.all(Kind::Connection).collect();
        let named = list.iter().filter(|value| value.has(".")).count();
        if named > 0 && named < list.len() {
            let message = "parameters by name and by order cannot be mixed";
            return Err(self.error(node.place(), "wrong-arguments", message));
        }
        let order = match target {
            Target::Module(node) => parameter_order(*node),
            Target::Paramset(sets) if sets.len() == 1 => parameter_order(sets[0]),
            Target::Paramset(_) if named > 0 || list.is_empty() => Vec::new(),
            Target::Paramset(_) => {
                let message =
                    "values by order are ambiguous, since several paramsets have this name";
                let help = "give the values by name, such as `.l(1u)`";
                return Err(self.error_help(node.place(), "wrong-arguments", message, help));
            }
        };
        let mut result = Vec::new();
        let mut complete = Ok(());
        for (index, connection) in list.iter().enumerate() {
            let Some(value) = connection.expressions().next() else {
                if named == 0 {
                    let message = "a value given by order cannot be left out";
                    return Err(self.error(connection.place(), "wrong-arguments", message));
                }
                continue;
            };
            let name = if named > 0 {
                connection.leaves().find(|leaf| !leaf.is(".")).map(Leaf::text)
            } else {
                order.get(index).copied()
            };
            let Some(name) = name else {
                let message = format!("the number of parameters is only {}", order.len());
                return Err(self.error(connection.place(), "wrong-arguments", message));
            };
            // The digital side knows nothing of the parameters of these parts.
            let part = matches!(target, Target::Module(module) if self.session.is_part(*module));
            let saved = (self.is_shared() && !part).then(|| self.session.saved());
            match self.given_expression(name, value) {
                Ok(given) => result.push(Given { place: connection.place(), ..given }),
                Err(Reported) => match saved {
                    // The parameter takes the value that the digital side has.
                    Some(saved) => self.session.restore(saved),
                    None => complete = Err(Reported),
                },
            }
        }
        complete?;
        self.session.adapted(target, &mut result)?;
        Ok(result)
    }

    /// The constant value or array that is given to a parameter.
    pub fn given_expression(&mut self, name: &str, node: Node<'t>) -> Outcome<Given> {
        let place = node.place();
        let name = name.to_owned();
        let fixed = is_fixed(node);
        let array = super::name::simple_name(node).and_then(|leaf| self.lookup(leaf.text()));
        if let Some((Symbol::Parameter(id), _)) = array {
            let parameter = &self.module.parameters[id.index()];
            let (values, sizes) = (parameter.values.clone(), sizes(&parameter.dimensions));
            return Ok(Given { name, values, sizes, flat: false, fixed: false, place });
        }
        if !matches!(node.kind(), Kind::Pattern | Kind::PatternReplicate) {
            let value = self.constant(node)?;
            return Ok(Given {
                name,
                values: vec![value],
                sizes: Vec::new(),
                flat: false,
                fixed,
                place,
            });
        }
        let (parts, count) = self.pattern_parts(node)?;
        let mut values = Vec::new();
        let mut inner: Option<Vec<usize>> = None;
        for part in &parts {
            let part = self.given_expression("", *part)?;
            if inner.as_ref().is_some_and(|inner| *inner != part.sizes) {
                let message = "the rows of the array have different lengths";
                return Err(self.error(part.place, "wrong-size", message));
            }
            inner = Some(part.sizes);
            values.extend(part.values);
        }
        let mut sizes = vec![parts.len() * count];
        sizes.extend(inner.unwrap_or_default());
        self.check_size(values.len().saturating_mul(count), place)?;
        let values = std::iter::repeat_n(values, count).flatten().collect();
        Ok(Given { name, values, sizes, flat: false, fixed, place })
    }

    /// `defparam a.b.c = value;`
    pub fn defparam(&mut self, node: Node<'t>) {
        for assignment in node.all(Kind::DefparamAssignment) {
            let mut parts = assignment.expressions();
            if let (Some(name), Some(value)) = (parts.next(), parts.next()) {
                let _ = self.defparam_assignment(assignment, name, value);
            }
        }
    }

    fn defparam_assignment(&mut self, node: Node<'t>, name: Node<'t>, value: Node<'t>) -> Outcome {
        let (root, segments) = segments(name);
        let mut path = Vec::new();
        for segment in &segments {
            let mut part = segment.name.text().to_owned();
            for index in &segment.indices {
                let _ = write!(part, "[{}]", self.single_index(*index)?);
            }
            path.push(part);
        }
        let first = segments.first().filter(|_| !root).map_or("", |first| first.name.text());
        let own = match self.lookup(first) {
            Some((Symbol::Failed, _)) => return Err(Reported),
            Some((_, scope)) => {
                let prefix = self.scopes[scope].prefix.trim_end_matches('.');
                if !prefix.is_empty() {
                    path.insert(0, prefix.to_owned());
                }
                true
            }
            None => false,
        };
        let given = self.given_expression("", value)?;
        let given = Given { place: node.place(), ..given };
        let block = self.scopes[self.scope].prefix.clone();
        self.defparams.push(Defparam { own, path, block, given, node });
        Ok(())
    }

    /// Finds the nets at the ports of all instances.
    pub fn link(&mut self, modules: &[Option<Node<'t>>]) {
        for (index, module) in modules.iter().enumerate() {
            let Some(module) = *module else { continue };
            let Child { node, scope, .. } = self.children[index];
            // The mask of connected ports reported mistakes already.
            let Ok(connections) = self.session.connections(node, module) else { continue };
            for (port, expression, place) in connections {
                let Some(expression) = expression else { continue };
                if self.within(scope, |unit| unit.is_digital_connection(expression)) {
                    continue;
                }
                let nodes = self.within(scope, |unit| unit.connected_nodes(expression));
                if let Ok((nodes, _)) = nodes {
                    self.children[index].links.push(Link { port, nodes, place });
                }
            }
        }
    }

    /// The nets of a connection, which may be several in braces.
    fn connected_nodes(&mut self, node: Node<'t>) -> Outcome<(Vec<NodeId>, bool)> {
        match node.kind() {
            Kind::Name => self.net_nodes(node),
            Kind::Concat => {
                let mut nodes = Vec::new();
                for part in node.expressions() {
                    nodes.extend(self.connected_nodes(part)?.0);
                }
                self.check_size(nodes.len(), node.place())?;
                Ok((nodes, true))
            }
            Kind::Replicate => {
                let mut parts = node.expressions();
                let Some(count) = parts.next() else { return Err(Reported) };
                let count = self.count(count)?;
                let mut nodes = Vec::new();
                for part in parts {
                    nodes.extend(self.connected_nodes(part)?.0);
                }
                self.check_size(nodes.len().saturating_mul(count), node.place())?;
                Ok((nodes.repeat(count), true))
            }
            _ => {
                let message = "an analog port can be connected to nets only";
                let help = format!("declare a net for it; {MIXED_SIGNAL}");
                Err(self.error_help(node.place(), "type-mismatch", message, help))
            }
        }
    }

    pub fn check_size(&self, size: usize, place: Place) -> Outcome {
        if size > 1 << 20 {
            return Err(self.error(place, "too-large", "the list has too many elements"));
        }
        self.session.reserve(size, place)
    }

    /// How often `{count{...}}` repeats its values.
    pub fn count(&mut self, node: Node<'t>) -> Outcome<usize> {
        let count = self.constant_integer(node)?;
        match usize::try_from(count) {
            Ok(count) if (1..=1 << 20).contains(&count) => Ok(count),
            _ => {
                let message = format!("the values cannot be repeated {count} times");
                Err(self.error(node.place(), "invalid-value", message))
            }
        }
    }
}
