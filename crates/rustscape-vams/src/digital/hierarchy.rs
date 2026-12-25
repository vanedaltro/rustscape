//! Scopes: instances, generated blocks, named blocks and routines.

use std::collections::{BTreeMap, HashMap};

use rustscape_digital::{Bits, ScopeKind, Value};

use super::literal::WHOLE;
use super::{Constant, Elaborator, Inner, MOST_LEVELS, Port, Scope, Symbol, Work};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node};

/// Passes of one loop that generates something.
const MOST_PASSES: usize = 1 << 20;

fn exponent(seconds: f64) -> i32 {
    #[expect(clippy::cast_possible_truncation, reason = "a power of ten between 1 fs and 100 s")]
    let result = seconds.log10().round() as i32;
    result
}

/// The nodes that belong directly to a module or block, those in `generate`
/// included.
fn items(node: Node<'_>) -> Vec<Node<'_>> {
    let mut result = Vec::new();
    let mut waiting: Vec<Node<'_>> = node.nodes().rev().collect();
    while let Some(node) = waiting.pop() {
        if node.kind() == Kind::Generate {
            waiting.extend(node.nodes().rev());
        } else {
            result.push(node);
        }
    }
    result
}

/// The name of a block: the one after the colon.
pub(super) fn block_name(node: Node<'_>) -> Option<Leaf<'_>> {
    if matches!(node.kind(), Kind::Block | Kind::Fork) { node.name() } else { None }
}

impl<'t> Elaborator<'_, 't> {
    /// Adds a scope below another one.
    pub(super) fn scope(
        &mut self,
        parent: usize,
        name: String,
        kind: ScopeKind,
        node: Node<'t>,
    ) -> Outcome<usize> {
        let length = self.scopes[parent].path.len() + name.len();
        self.session.reserve(24 + length / 8, node.place())?;
        if let Some(first) = self.scopes[parent].children.get(&name) {
            let first = self.scopes[*first].node;
            let place = |node: Node<'t>| node.name().map_or(node.place(), Leaf::place);
            return Err(self.session.duplicate(place(node), &name, place(first)));
        }
        let number = self.scopes.len();
        let level = self.deeper(parent, node)?;
        let above = &self.scopes[parent];
        let routine = matches!(kind, ScopeKind::Task | ScopeKind::Function);
        let scope = Scope {
            path: format!("{}.{name}", above.path),
            name: name.clone(),
            parent: Some(parent),
            module: above.module,
            kind,
            definition: "",
            names: HashMap::new(),
            children: HashMap::new(),
            timescale: above.timescale,
            routine: if routine { Some(number) } else { above.routine },
            automatic: if routine { node.has("automatic") } else { above.automatic },
            ports: Vec::new(),
            locals: Vec::new(),
            node,
            level,
        };
        self.scopes.push(scope);
        self.scopes[parent].children.insert(name, number);
        Ok(number)
    }

    /// Builds an uppermost module and all below it.
    pub(super) fn top(&mut self, node: Node<'t>) {
        let Some(name) = node.name() else { return };
        let text = name.text().to_owned();
        let scope = Scope {
            name: text.clone(),
            path: text,
            parent: None,
            module: 0,
            kind: ScopeKind::Module,
            definition: "",
            names: HashMap::new(),
            children: HashMap::new(),
            timescale: (0, 0),
            routine: None,
            automatic: false,
            ports: Vec::new(),
            locals: Vec::new(),
            node,
            level: 0,
        };
        self.scopes.push(scope);
        self.module(self.scopes.len() - 1, node);
    }

    /// Fills the scope of an instance.
    pub(super) fn module(&mut self, scope: usize, node: Node<'t>) {
        let (unit, precision) =
            self.session.settings(node.place()).timescale.unwrap_or((1e-9, 1e-9));
        let own = &mut self.scopes[scope];
        own.module = scope;
        own.definition = node.name().map_or("", Leaf::text);
        own.timescale = (exponent(unit), exponent(precision));
        if node.has("connectmodule") && !self.converting() {
            self.session.digital(node.place(), "`connectmodule`");
            return;
        }
        let head = node.child(Kind::ModuleParameters).into_iter().flat_map(Node::nodes);
        let ports = node.child(Kind::Ports);
        let declared = ports.into_iter().flat_map(|ports| ports.all(Kind::PortDeclaration));
        let mut nodes: Vec<Node<'t>> = head.chain(declared).chain(items(node)).collect();
        if self.session.is_part(node) {
            // Its parameters and variables belong to the analog side alone.
            let own = nodes.iter().filter(|node| node.kind() == Kind::Parameter);
            let names = own.flat_map(|node| node.all(Kind::Declarator)).filter_map(Node::name);
            let path = &self.scopes[scope].path;
            self.used.extend(names.map(|name| format!("{path}.{}", name.text())));
            nodes
                .retain(|node| !matches!(node.kind(), Kind::Parameter | Kind::VariableDeclaration));
        }
        if let Some(ports) = ports {
            self.scopes[scope].ports = port_list(ports);
        }
        self.contents(scope, &nodes);
        self.check_ports(scope);
    }

    /// Every port in the head needs a direction.
    fn check_ports(&self, scope: usize) {
        for port in &self.scopes[scope].ports {
            let Inner::Name(name) = port.inner else { continue };
            let direction = match self.scopes[scope].names.get(name) {
                Some((Symbol::Net(net), _)) => self.nets[*net].direction,
                Some((Symbol::Variable(variable), _)) => self.variables[*variable].direction,
                Some((Symbol::Analog(_), _)) => continue,
                _ => None,
            };
            if direction.is_none() {
                let message = format!("the port `{name}` has no direction");
                let help = "declare it with `input`, `output` or `inout`";
                self.error_help(port.place, "no-direction", message, help);
            }
        }
    }

    /// Everything within a module or generated block, in the order in which
    /// names become known.
    fn contents(&mut self, scope: usize, nodes: &[Node<'t>]) {
        for node in nodes {
            if matches!(node.kind(), Kind::Function | Kind::Task)
                && let Some(name) = node.name()
            {
                let _ = self.declare(scope, name, Symbol::Routine(*node));
            }
        }
        self.parameters(scope, nodes);
        self.declarations(scope, nodes);
        for node in nodes {
            if matches!(node.kind(), Kind::Function | Kind::Task) {
                let _ = self.routine_scope(scope, *node);
            }
        }
        let mut constructs = 0;
        for node in nodes {
            if self.session.aborted.get() {
                return;
            }
            let _ = self.item(scope, *node, &mut constructs);
        }
    }

    fn item(&mut self, scope: usize, node: Node<'t>, constructs: &mut usize) -> Outcome {
        match node.kind() {
            Kind::ContinuousAssign => {
                for target in node.expressions().step_by(2) {
                    self.implicit_nets(scope, target)?;
                }
                self.work.push(Work::Assign(scope, node));
            }
            Kind::Initial | Kind::Always => {
                self.blocks(scope, node);
                self.work.push(Work::Process(scope, node));
            }
            Kind::GateInstantiation => self.gates(scope, node)?,
            Kind::Instantiation => self.instantiation(scope, node)?,
            Kind::Block => {
                *constructs += 1;
                self.refuse(node.place(), "a generated block without a condition or loop", "12.4");
            }
            Kind::If | Kind::Case | Kind::For => {
                *constructs += 1;
                self.generate(scope, node, *constructs)?;
            }
            Kind::Specify => {
                self.refuse(node.place(), "`specify`, which describes delays of paths", "14");
            }
            Kind::Analog | Kind::AnalogFunction | Kind::BranchDeclaration
                if self.mixed.is_some() =>
            {
                self.analog_part(scope, node);
            }
            Kind::Analog | Kind::AnalogFunction | Kind::BranchDeclaration => {
                self.session.digital(node.place(), "an analog part");
            }
            _ => {}
        }
        Ok(())
    }

    // --- Generated blocks

    /// The scope of a generated block, which has a name also if none is
    /// written.
    fn generated(
        &mut self,
        scope: usize,
        node: Node<'t>,
        construct: usize,
        index: Option<(Leaf<'t>, i64)>,
    ) -> Outcome {
        let name = block_name(node).map(|name| name.text().to_owned());
        let mut name = name.unwrap_or_else(|| {
            // A name that is taken gets zeros in front of the number.
            let mut zeros = String::new();
            loop {
                let name = format!("genblk{zeros}{construct}");
                if !self.scopes[scope].names.contains_key(name.as_str()) {
                    return name;
                }
                zeros.push('0');
            }
        });
        if let Some(own) = block_name(node)
            && !self.scopes[scope].names.contains_key(own.text())
        {
            self.declare(scope, own, Symbol::Scope)?;
        }
        if let Some((_, index)) = index {
            name = format!("{name}[{index}]");
        }
        let inner = self.scope(scope, name, ScopeKind::Generate, node)?;
        if let Some((genvar, index)) = index {
            self.declare(inner, genvar, Symbol::Parameter(number(index), None))?;
        }
        let nodes = if node.kind() == Kind::Block { items(node) } else { vec![node] };
        self.contents(inner, &nodes);
        Ok(())
    }

    /// The part of a condition that holds. Another condition directly in it
    /// belongs to the same construct.
    fn chosen(&mut self, scope: usize, node: Node<'t>, construct: usize) -> Outcome {
        if matches!(node.kind(), Kind::If | Kind::Case) {
            self.generate(scope, node, construct)
        } else if node.kind() == Kind::Empty {
            Ok(())
        } else {
            self.generated(scope, node, construct, None)
        }
    }

    fn generate(&mut self, scope: usize, node: Node<'t>, construct: usize) -> Outcome {
        self.session.spend(1, node.place())?;
        match node.kind() {
            Kind::If => {
                let mut nodes = node.nodes().filter(|node| node.kind() != Kind::Attributes);
                while let Some(first) = nodes.next() {
                    let Some(body) = nodes.next() else {
                        return self.chosen(scope, first, construct);
                    };
                    if self.holds(scope, first)? {
                        return self.chosen(scope, body, construct);
                    }
                }
                Ok(())
            }
            Kind::Case => self.generate_case(scope, node, construct),
            _ => self.generate_loop(scope, node, construct),
        }
    }

    /// Whether a constant condition is true.
    fn holds(&mut self, scope: usize, node: Node<'t>) -> Outcome<bool> {
        Ok(match self.constant(scope, node)?.value {
            Value::Bits(bits) => bits.is_true() == Some(true),
            Value::Real(value) => value != 0.0,
        })
    }

    fn generate_case(&mut self, scope: usize, node: Node<'t>, construct: usize) -> Outcome {
        let Some(selector) = node.expressions().next() else { return Err(Reported) };
        let mut otherwise = None;
        for item in node.all(Kind::CaseItem) {
            let body = item.nodes().rfind(|node| node.kind() != Kind::Attributes);
            let Some(body) = body.filter(|body| !body.kind().is_expression()) else { continue };
            if item.has("default") {
                otherwise = Some(body);
                continue;
            }
            for value in item.expressions() {
                let kind = self.kind(scope, selector)?.with(self.kind(scope, value)?);
                let one = self.constant_as(scope, selector, kind)?;
                if one == self.constant_as(scope, value, kind)? {
                    return self.chosen(scope, body, construct);
                }
            }
        }
        otherwise.map_or(Ok(()), |body| self.chosen(scope, body, construct))
    }

    fn generate_loop(&mut self, scope: usize, node: Node<'t>, construct: usize) -> Outcome {
        let mut assignments = node.all(Kind::Assignment);
        let (first, step) = (assignments.next(), assignments.next());
        let condition = node.expressions().next();
        let body = node.nodes().next_back();
        let (Some(first), Some(step), Some(condition), Some(body)) = (first, step, condition, body)
        else {
            return Err(Reported);
        };
        let target = |node: Node<'t>| node.expressions().next().and_then(Node::name);
        let value = |node: Node<'t>| node.expressions().nth(1).ok_or(Reported);
        let (Some(genvar), Some(stepped)) = (target(first), target(step)) else {
            return Err(self.error(node.place(), "unexpected", "expected a `genvar` in the loop"));
        };
        if !matches!(self.look_up(scope, genvar.text()), Some((Symbol::Genvar, _)))
            || genvar.text() != stepped.text()
        {
            let message = format!("`{}` is not the `genvar` of this loop", genvar.text());
            return Err(self.error(genvar.place(), "type-mismatch", message));
        }
        let mut index = self.whole(scope, value(first)?)?;
        // Within the head of the loop, the name stands for its present value.
        let before = self.scopes[scope].names.get(genvar.text()).cloned();
        let mut result = Ok(());
        for pass in 0.. {
            let symbol = (Symbol::Parameter(number(index), None), genvar.place());
            self.scopes[scope].names.insert(genvar.text(), symbol);
            let next = self.holds(scope, condition).and_then(|holds| {
                if holds { self.whole(scope, value(step)?).map(Some) } else { Ok(None) }
            });
            match &before {
                Some(before) => {
                    self.scopes[scope].names.insert(genvar.text(), before.clone());
                }
                None => {
                    self.scopes[scope].names.remove(genvar.text());
                }
            }
            let Some(next) = next? else { break };
            if pass >= MOST_PASSES {
                self.session.aborted.set(true);
                let message = "the loop generates too many blocks";
                return Err(self.error(node.place(), "endless-loop", message));
            }
            result = self.generated(scope, body, construct, Some((genvar, index)));
            if result.is_err() || self.session.aborted.get() {
                break;
            }
            index = next;
        }
        result
    }

    // --- Named blocks and routines

    /// Adds the scopes of all named blocks in a statement.
    pub(super) fn blocks(&mut self, scope: usize, node: Node<'t>) {
        let mut inner = scope;
        if matches!(node.kind(), Kind::Block | Kind::Fork) {
            let nodes: Vec<Node<'t>> = node.nodes().collect();
            if let Some(name) = block_name(node) {
                let kind =
                    if node.kind() == Kind::Fork { ScopeKind::Fork } else { ScopeKind::Block };
                if self.declare(scope, name, Symbol::Scope).is_err() {
                    return;
                }
                let Ok(own) = self.scope(scope, name.text().to_owned(), kind, node) else {
                    return;
                };
                inner = own;
                self.parameters(inner, &nodes);
                self.declarations(inner, &nodes);
            } else if let Some(node) = nodes.iter().find(|node| {
                matches!(
                    node.kind(),
                    Kind::Parameter | Kind::VariableDeclaration | Kind::EventDeclaration
                )
            }) {
                let message = "a block with declarations needs a name";
                let help = "write `begin : name`";
                self.error_help(node.place(), "missing-name", message, help);
            }
        }
        for child in node.nodes().filter(|child| !child.kind().is_expression()) {
            self.blocks(inner, child);
        }
    }

    /// The scope of a task or function, which is made when it is first used.
    pub(super) fn routine_scope(&mut self, scope: usize, node: Node<'t>) -> Outcome<usize> {
        let Some(name) = node.name() else { return Err(Reported) };
        if let Some(known) = self.scopes[scope].children.get(name.text()) {
            return Ok(*known);
        }
        let function = node.kind() == Kind::Function;
        let kind = if function { ScopeKind::Function } else { ScopeKind::Task };
        let own = self.scope(scope, name.text().to_owned(), kind, node)?;
        let ports = node.child(Kind::Ports);
        let declared = ports.into_iter().flat_map(|ports| ports.all(Kind::PortDeclaration));
        let nodes: Vec<Node<'t>> = declared.chain(node.nodes()).collect();
        self.parameters(own, &nodes);
        if function {
            self.result_variable(own, node, name)?;
        }
        self.declarations(own, &nodes);
        let inputs = nodes.iter().filter(|node| node.kind() == Kind::PortDeclaration);
        let ports = inputs.flat_map(|node| node.all(Kind::Declarator)).filter_map(|declarator| {
            let name = declarator.name()?;
            let inner = Inner::Name(name.text());
            Some(Port { name: Some(name.text()), inner, place: name.place() })
        });
        self.scopes[own].ports = ports.collect();
        for statement in node.nodes().filter(|node| !node.kind().is_expression()) {
            if !matches!(statement.kind(), Kind::Ports) {
                self.blocks(own, statement);
            }
        }
        Ok(own)
    }

    // --- Values for parameters

    /// The parameters that `defparam` changes, with their values. Paths are
    /// looked up when all scopes are there.
    pub(super) fn changed_parameters(&mut self) -> BTreeMap<String, Constant> {
        let mut result = BTreeMap::new();
        for (scope, node) in std::mem::take(&mut self.defparams) {
            let mut parts = node.expressions();
            let (Some(name), Some(value)) = (parts.next(), parts.next()) else { continue };
            if let Some((path, parameter)) = self.converter_parameter(scope, name) {
                if let Ok(value) = self.constant(scope, value) {
                    result.insert(format!("{path}.{parameter}"), value);
                }
                self.awaited.push(super::Awaited { path, parameter, name });
                continue;
            }
            let Some((target, last)) = self.quietly(|own| own.path_of(scope, name)) else {
                let message = format!("there is no parameter `{}`", name.text());
                self.error(name.place(), "unused-override", message);
                continue;
            };
            let known = Self::parameter_nodes(self.scopes[target].node, last);
            if !known {
                let message = format!("`{}` is no parameter that can be set", name.text());
                self.error(name.place(), "unused-override", message);
                continue;
            }
            if let Ok(value) = self.constant(scope, value) {
                result.insert(format!("{}.{last}", self.scopes[target].path), value);
            }
        }
        result
    }

    /// The path of a converter and the name of its parameter, if a name can
    /// only stand for this: converters come after everything else.
    fn converter_parameter(&mut self, scope: usize, name: Node<'t>) -> Option<(String, &'t str)> {
        self.mixed.as_ref()?;
        if self.quietly(|own| own.path_of(scope, name)).is_some() {
            return None;
        }
        self.quietly(|own| own.path_below(scope, name)).filter(|(path, _)| path.contains("__"))
    }

    /// Reports new values for parameters of converters that do not exist.
    pub(super) fn check_awaited(&mut self) {
        for super::Awaited { path, parameter, name } in std::mem::take(&mut self.awaited) {
            let node = self.scopes.iter().find(|scope| scope.path == path).map(|scope| scope.node);
            let Some(node) = node.filter(|node| Self::parameter_nodes(*node, parameter)) else {
                let message = format!("there is no parameter `{}`", name.text());
                let help = "the list of the inserted converters shows their names";
                self.error_help(name.place(), "unused-override", message, help);
                continue;
            };
            if super::cross::foreign_parameter(node, parameter) {
                let what = "a new value for a parameter of a converter that is a text or an array";
                self.refuse_mixed(name.place(), what, "7.8.5");
            }
        }
    }

    /// Whether a scope declares a parameter that can be set.
    fn parameter_nodes(node: Node<'t>, name: &str) -> bool {
        let head = node.child(Kind::ModuleParameters).into_iter().flat_map(Node::nodes);
        let own = head.chain(items(node)).filter(|node| node.kind() == Kind::Parameter);
        own.filter(|node| !node.has("localparam"))
            .flat_map(|node| node.all(Kind::Declarator))
            .any(|declarator| declarator.name().is_some_and(|own| own.text() == name))
    }

    /// The level of a scope below another one, unless there are too many.
    fn deeper(&self, scope: usize, node: Node<'t>) -> Outcome<usize> {
        let level = self.scopes[scope].level + 1;
        if level > MOST_LEVELS {
            self.session.aborted.set(true);
            let message =
                format!("more than {MOST_LEVELS} instances and blocks contain each other");
            return Err(self.error(node.place(), "recursive-module", message));
        }
        Ok(level)
    }
}

/// A whole number as a constant.
pub(super) fn number(value: i64) -> Constant {
    Constant { value: Value::Bits(Bits::from_i64(WHOLE, value)), signed: true }
}

/// The ports in the head of a module.
pub(super) fn port_list(node: Node<'_>) -> Vec<Port<'_>> {
    let mut result = Vec::new();
    for node in node.nodes() {
        match node.kind() {
            Kind::PortDeclaration => {
                let names = node.all(Kind::Declarator).filter_map(Node::name);
                result.extend(names.map(|name| Port {
                    name: Some(name.text()),
                    inner: Inner::Name(name.text()),
                    place: name.place(),
                }));
            }
            Kind::Port => {
                let inner = node.expressions().next();
                let simple = inner
                    .filter(|inner| inner.kind() == Kind::Name && inner.children().count() == 1);
                let simple = simple.and_then(Node::name).map(Leaf::text);
                let name = if node.has(".") { node.name().map(Leaf::text) } else { simple };
                let inner = match (simple, inner) {
                    (Some(simple), _) => Inner::Name(simple),
                    (None, Some(inner)) => Inner::Expression(inner),
                    (None, None) => Inner::None,
                };
                result.push(Port { name, inner, place: node.place() });
            }
            _ => {}
        }
    }
    result
}
