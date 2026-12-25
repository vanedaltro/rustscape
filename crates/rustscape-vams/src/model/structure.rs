//! The structure of a module for given parameters: its declarations, generate
//! blocks and instances, but not yet the analog block.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use super::expression::Variability;
use super::instance::Given;
use super::module::FunctionId;
use super::module::{Parameter, ParameterId};
use super::nature::DisciplineId;
use super::session::Session;
use super::system::SystemValues;
use super::unit::{Above, FunctionSlot, SlotState, Symbol, Unit};
use super::value::{Type, Value};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node, Place};

/// Blocks that generate constructs may make in one module.
const MAX_BLOCKS: usize = 1 << 16;

/// What decides the structure of a module.
#[derive(Clone)]
pub(crate) struct Request<'t> {
    pub node: Node<'t>,
    /// The path of the instance, for messages.
    pub path: String,
    pub given: Vec<Given>,
    /// Which ports are connected; nothing if all count as connected.
    pub connected: Option<Vec<bool>>,
    /// The system parameters of the instance around it.
    pub system: SystemValues,
    pub instantiated: bool,
    /// The parameters of the instances around it and the uppermost ones, if
    /// the module may refer to them.
    pub above: Rc<Above<'t>>,
}

/// A discipline that this module gives to a net of another one.
#[derive(Clone)]
pub(crate) struct RemoteNet<'t> {
    pub scope: usize,
    pub declarator: Node<'t>,
    pub discipline: DisciplineId,
}

/// The parameters of a module that is not part of the design.
pub(crate) struct StaticModule<'t> {
    pub parameters: Vec<Parameter>,
    pub names: HashMap<&'t str, ParameterId>,
}

/// An item with the attributes before it.
#[derive(Clone)]
pub(crate) struct Item<'t> {
    pub node: Node<'t>,
    pub attributes: Vec<Node<'t>>,
}

/// The nodes below a node, with the attributes before each. `generate` is no
/// block, so its items count as those of the block around it.
pub(crate) fn items(node: Node<'_>) -> Vec<Item<'_>> {
    let mut result = Vec::new();
    let mut attributes = Vec::new();
    let mut waiting: Vec<Node<'_>> = node.nodes().rev().collect();
    while let Some(node) = waiting.pop() {
        match node.kind() {
            Kind::Attributes => attributes.push(node),
            Kind::Generate => waiting.extend(node.nodes().rev()),
            _ => result.push(Item { node, attributes: std::mem::take(&mut attributes) }),
        }
    }
    result
}

/// The conditions of an `if` with what follows each, and what follows `else`.
pub(crate) type Arms<'t> = (Vec<(Node<'t>, Node<'t>)>, Option<Node<'t>>);

pub(crate) fn arms(node: Node<'_>) -> Arms<'_> {
    let mut arms = Vec::new();
    let mut condition = None;
    let mut otherwise = None;
    for child in node.nodes().filter(|child| child.kind() != Kind::Attributes) {
        if child.kind().is_expression() {
            condition = Some(child);
        } else if let Some(condition) = condition.take() {
            arms.push((condition, child));
        } else {
            otherwise = Some(child);
        }
    }
    (arms, otherwise)
}

/// The item or statement after a condition or in a case.
pub(crate) fn body(node: Node<'_>) -> Option<Node<'_>> {
    node.nodes().rfind(|child| !child.kind().is_expression() && child.kind() != Kind::Attributes)
}

/// The names that are declared directly within a module or block.
pub(crate) fn declared<'t>(node: Node<'t>) -> HashMap<&'t str, Place> {
    let mut names = HashMap::new();
    let mut add = |node: Node<'t>| {
        if let Some(name) = node.name() {
            names.entry(name.text()).or_insert(name.place());
        }
    };
    for Item { node, .. } in items(node) {
        match node.kind() {
            Kind::Parameter
            | Kind::NetDeclaration
            | Kind::PortDeclaration
            | Kind::VariableDeclaration
            | Kind::GenvarDeclaration
            | Kind::EventDeclaration
            | Kind::BranchDeclaration => node.all(Kind::Declarator).for_each(&mut add),
            Kind::Instantiation => node.all(Kind::Instance).for_each(&mut add),
            Kind::AnalogFunction | Kind::Block | Kind::AliasParameter => add(node),
            _ => {}
        }
    }
    names
}

/// The names of the blocks that a generate construct can make.
fn block_names<'t>(construct: Node<'t>) -> Vec<Leaf<'t>> {
    let mut names = Vec::new();
    let mut waiting = vec![construct];
    while let Some(node) = waiting.pop() {
        let inner: Vec<Option<Node<'t>>> = match node.kind() {
            Kind::If => {
                let (arms, otherwise) = arms(node);
                arms.into_iter().map(|(_, block)| Some(block)).chain([otherwise]).collect()
            }
            Kind::Case => node.all(Kind::CaseItem).map(body).collect(),
            Kind::For => vec![body(node)],
            Kind::Block => {
                names.extend(node.name());
                continue;
            }
            _ => continue,
        };
        // Only a block or a condition directly within another one counts.
        let inner = inner.into_iter().flatten();
        waiting
            .extend(inner.filter(|inner| node.kind() != Kind::For || inner.kind() == Kind::Block));
    }
    names
}

/// The parameters of a module that has no instance.
pub(crate) fn static_module<'t>(
    session: &Session<'t>,
    node: Node<'t>,
    used: Place,
) -> Outcome<Rc<StaticModule<'t>>> {
    let key = node.place();
    if let Some(known) = session.statics.borrow().get(&key) {
        return known.clone().ok_or_else(|| {
            let message = "the parameters of this module depend on each other or have errors";
            session.error(used, "not-constant", message)
        });
    }
    session.statics.borrow_mut().insert(key, None);
    let mut unit = Unit::empty(session);
    unit.path.push_str(node.name().map_or("", |name| name.text()));
    unit.module.name = unit.path.as_str().into();
    unit.later = declared(node);
    unit.declare_functions(node);
    unit.head_parameters(node);
    for item in items(node) {
        if item.node.kind() == Kind::Parameter {
            unit.parameters(item.node, &item.attributes);
        }
    }
    let module = Rc::new(unit.parameters_by_name());
    session.statics.borrow_mut().insert(key, Some(Rc::clone(&module)));
    Ok(module)
}

/// Builds the structure of a module. Mistakes are reported, and what has them
/// is left out.
pub(crate) fn build<'s, 't>(session: &'s Session<'t>, request: &Request<'t>) -> Unit<'s, 't> {
    let node = request.node;
    let mut unit = Unit::empty(session);
    unit.path.clone_from(&request.path);
    unit.given.clone_from(&request.given);
    unit.used = vec![false; request.given.len()];
    unit.system = request.system;
    unit.instantiated = request.instantiated;
    unit.above = Rc::clone(&request.above);
    unit.module.place = node.place();
    unit.module.name = node.name().map_or("", |name| name.text()).into();
    let settings = session.settings(node.place());
    unit.module.default_transition = settings.transition;
    unit.module.timescale = settings.timescale;
    let converter = || {
        let mixed = session.mixed.borrow();
        mixed.as_ref().is_some_and(|info| info.converters.iter().any(|own| own.path == unit.path))
    };
    if node.has("connectmodule") && !converter() {
        session.digital(node.place(), "a `connectmodule`");
    }
    unit.later = declared(node);
    let aliases = unit.aliases(node);
    unit.declare_functions(node);
    unit.head_parameters(node);
    unit.head_ports(node);
    unit.connected.clone_from(request.connected.as_ref().unwrap_or(&Vec::new()));
    unit.items(node);
    unit.finish_aliases(&aliases);
    unit.finish_ports(node, request.connected.is_none());
    unit.later.clear();
    for (scope, node) in std::mem::take(&mut unit.waiting) {
        unit.within(scope, |unit| match node.kind() {
            Kind::Instantiation => unit.instances(node),
            _ => unit.defparam(node),
        });
    }
    unit
}

impl<'t> Unit<'_, 't> {
    /// Text and unit from the attributes before a declaration.
    pub fn description(&mut self, attributes: &[Node<'t>]) -> [Option<Arc<str>>; 2] {
        let mut result = [None, None];
        let all = attributes.iter().flat_map(|list| list.all(Kind::Attribute));
        for attribute in all {
            let name = attribute.leaves().next().map_or("", |leaf| leaf.raw());
            let Some(slot) = ["desc", "units"].iter().position(|known| *known == name) else {
                continue;
            };
            let value = attribute.expressions().next();
            let value = value.map(|value| self.constant_as(value, Type::String));
            if let Some(Ok(Value::String(text))) = value {
                result[slot] = Some(text);
            }
        }
        result
    }

    /// The items of a module or generate block.
    fn items(&mut self, node: Node<'t>) {
        let mut names = declared(node);
        let constructs: Vec<Vec<Leaf<'t>>> = items(node)
            .iter()
            .filter(|item| matches!(item.node.kind(), Kind::If | Kind::Case | Kind::For))
            .map(|item| block_names(item.node))
            .collect();
        for name in constructs.iter().flatten() {
            names.entry(name.text()).or_insert(name.place());
        }
        let mut number = 0;
        for item in items(node) {
            let generate = matches!(item.node.kind(), Kind::If | Kind::Case | Kind::For);
            if generate || item.node.kind() == Kind::Block {
                number += 1;
                // Leading zeros keep the name different from all others.
                let mut name = format!("genblk{number}");
                while names.contains_key(name.as_str())
                    || self.scopes[self.scope].symbols.contains_key(name.as_str())
                {
                    name.insert(6, '0');
                }
                self.generate(item.node, &name);
            } else {
                self.item(&item);
            }
        }
        self.unused_names(&constructs, &declared(node));
    }

    /// Checks the names of blocks that no condition selected: they must differ
    /// from all other names as well.
    fn unused_names(&mut self, constructs: &[Vec<Leaf<'t>>], names: &HashMap<&'t str, Place>) {
        let mut unused: HashMap<&'t str, Place> = HashMap::new();
        for blocks in constructs {
            let mut own: HashMap<&'t str, Place> = HashMap::new();
            for block in blocks.iter().rev() {
                own.insert(block.text(), block.place());
            }
            for (name, place) in &own {
                let symbol = self.scopes[self.scope].symbols.get(name).map(|(_, place)| *place);
                let first = symbol.or(names.get(name).copied()).or(unused.get(name).copied());
                match first {
                    Some(first) if blocks.iter().any(|block| block.place() == first) => {}
                    Some(first) => {
                        self.session.duplicate(*place, name, first);
                    }
                    None => {
                        unused.insert(name, *place);
                    }
                }
            }
        }
    }

    /// Functions can be used before they are declared.
    fn declare_functions(&mut self, node: Node<'t>) {
        for item in items(node) {
            if item.node.kind() == Kind::AnalogFunction {
                self.function(item.node);
            }
        }
    }

    fn item(&mut self, item: &Item<'t>) {
        let node = item.node;
        let place = node.place();
        let mixed = self.is_shared();
        let digital = match node.kind() {
            Kind::Initial
            | Kind::Always
            | Kind::ContinuousAssign
            | Kind::GateInstantiation
            | Kind::Function
            | Kind::Task
                if mixed =>
            {
                return;
            }
            Kind::Parameter => {
                if self.scope != 0 && !node.has("localparam") {
                    let message = "a generate block cannot have a parameter";
                    let help = "write `localparam`, or declare it in the module";
                    self.error_help(place, "misplaced", message, help);
                }
                return self.parameters(node, &item.attributes);
            }
            Kind::NetDeclaration => return self.nets(node, &item.attributes),
            Kind::PortDeclaration => return self.port_declaration(node, &item.attributes),
            Kind::VariableDeclaration => return self.variables(node, &item.attributes),
            Kind::BranchDeclaration => return self.branches(node),
            Kind::GenvarDeclaration | Kind::EventDeclaration => return self.names(node),
            Kind::Analog => return self.analog.push((self.scope, node)),
            Kind::Instantiation | Kind::Defparam => return self.waiting.push((self.scope, node)),
            Kind::Initial => "an `initial` block",
            Kind::Always => "an `always` block",
            Kind::ContinuousAssign => "a continuous assignment",
            Kind::GateInstantiation => "a gate",
            Kind::Function => "a digital function",
            Kind::Task => "a task",
            Kind::Specify | Kind::SpecParameter => {
                self.error(place, "unsupported", "digital path delays are not supported");
                return;
            }
            // Aliases were read before; the rest is no item of its own.
            _ => return,
        };
        self.session.digital(place, digital);
    }

    /// Genvars and named events.
    fn names(&mut self, node: Node<'t>) {
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            if declarator.nodes().next().is_some() {
                let message = "a genvar or event has neither a range nor a value";
                self.error(declarator.place(), "misplaced", message);
            }
            if node.kind() == Kind::EventDeclaration
                && matches!(self.known_name(name.text()), Some(crate::mixed::Known::Digital(_)))
            {
                self.digital_name(name);
                continue;
            }
            let symbol = if node.kind() == Kind::GenvarDeclaration {
                Symbol::Genvar(None)
            } else {
                let full = self.full_name(name.text());
                self.module.events.push(full);
                let id = crate::source::to_u32(self.module.events.len() - 1);
                Symbol::Event(super::statement::EventId(id))
            };
            let _ = self.declare(name.text(), symbol, name.place());
        }
    }

    fn function(&mut self, node: Node<'t>) {
        let Some(name) = node.name() else { return };
        let id = FunctionId::new(self.functions.len());
        if self.declare(name.text(), Symbol::Function(id), name.place()).is_ok() {
            let slot = FunctionSlot {
                node,
                scope: self.scope,
                state: SlotState::Waiting,
                variability: Variability::Varying,
                depth: 0,
            };
            self.functions.push(slot);
        }
    }

    /// A generate construct. `name` is that of blocks without one.
    fn generate(&mut self, node: Node<'t>, name: &str) {
        match node.kind() {
            Kind::If => {
                let (arms, otherwise) = arms(node);
                for (condition, body) in arms {
                    let Ok(value) = self.constant(condition) else { return };
                    if value.is_true() {
                        return self.chosen(body, name);
                    }
                }
                if let Some(body) = otherwise {
                    self.chosen(body, name);
                }
            }
            Kind::Case => {
                if let Ok(Some(body)) = self.generate_case(node) {
                    self.chosen(body, name);
                }
            }
            Kind::For => {
                let before = self.children.len();
                if self.generate_loop(node, name).is_err() {
                    self.children.truncate(before);
                }
            }
            _ => self.generated(node, name),
        }
    }

    /// The item of the case that has the value.
    fn generate_case(&mut self, node: Node<'t>) -> Outcome<Option<Node<'t>>> {
        if !node.has("case") {
            return Err(self.session.digital(node.place(), "`casex` or `casez`"));
        }
        let Some(value) = node.expressions().next() else { return Ok(None) };
        let value = self.constant(value)?;
        let mut default = None;
        for item in node.all(Kind::CaseItem) {
            if item.has("default") {
                default = body(item);
            }
            for label in item.expressions() {
                let label = self.constant(label)?;
                let same = match (&value, &label) {
                    (Value::String(a), Value::String(b)) => a == b,
                    _ => value.real().is_some() && value.real() == label.real(),
                };
                if same {
                    return Ok(body(item));
                }
            }
        }
        Ok(default)
    }

    /// What a condition selects. A condition directly within another one
    /// makes no block of its own.
    fn chosen(&mut self, node: Node<'t>, name: &str) {
        if matches!(node.kind(), Kind::If | Kind::Case) {
            self.generate(node, name);
        } else {
            self.generated(node, name);
        }
    }

    /// Declares a block and reads its items.
    fn generated(&mut self, node: Node<'t>, name: &str) {
        if node.kind() == Kind::Empty {
            return;
        }
        let own = node.name().filter(|_| node.kind() == Kind::Block);
        let scope = self.new_scope(Some(own.map_or(name, |name| name.text())));
        if let Some(name) = own {
            let symbol = Symbol::Block(scope, None);
            if self.declare(name.text(), symbol, name.place()).is_err() {
                return;
            }
        }
        self.within(scope, |unit| unit.block(node));
    }

    /// The items of a block, or the only one without `begin`.
    fn block(&mut self, node: Node<'t>) {
        if self.scopes.len() > MAX_BLOCKS {
            self.session.aborted.set(true);
            let message = format!("the module has more than {MAX_BLOCKS} generate blocks");
            self.error(node.place(), "too-large", message);
            return;
        }
        match node.kind() {
            Kind::Block => {
                self.declare_functions(node);
                self.items(node);
            }
            Kind::If | Kind::Case | Kind::For => self.generate(node, "genblk1"),
            Kind::Generate => {
                self.error(node.place(), "misplaced", "`generate` cannot be nested");
            }
            _ => self.item(&Item { node, attributes: Vec::new() }),
        }
    }

    fn generate_loop(&mut self, node: Node<'t>, name: &str) -> Outcome {
        let Some(body) = body(node) else { return Ok(()) };
        if body.kind() == Kind::Assignment {
            return Ok(());
        }
        let own = body.name().filter(|_| body.kind() == Kind::Block);
        let mut blocks = Vec::new();
        let result = self.unroll(node, |unit, value, variable| {
            let label = own.map_or(name, |name| name.text());
            let scope = unit.new_scope(Some(&format!("{label}[{value}]")));
            blocks.push((value, scope));
            unit.within(scope, |unit| {
                let place = variable.place();
                let _ = unit.declare(variable.text(), Symbol::Genvar(Some(value)), place);
                unit.block(body);
            });
            Ok(())
        });
        if let Some(name) = own {
            self.declare(name.text(), Symbol::Loop(blocks.into()), name.place())?;
        }
        result
    }

    /// Runs `inner` for every value of the genvar of a loop.
    pub fn unroll(
        &mut self,
        node: Node<'t>,
        mut inner: impl FnMut(&mut Self, i32, crate::syntax::Leaf<'t>) -> Outcome,
    ) -> Outcome {
        let mut assignments = node.all(Kind::Assignment);
        let parts = (assignments.next(), node.expressions().next(), assignments.next());
        let (Some(first), Some(condition), Some(step)) = parts else { return Ok(()) };
        let variable = self.genvar(first)?;
        let again = self.genvar(step)?;
        if again.text() != variable.text() {
            let message = format!("the loop must change its genvar `{}`", variable.text());
            return Err(self.error(again.place(), "invalid-target", message));
        }
        let (Some(start), Some(next)) = (first.expressions().nth(1), step.expressions().nth(1))
        else {
            return Ok(());
        };
        let mut value = self.constant_integer(start)?;
        let mut seen = std::collections::HashSet::new();
        // The genvar has a value only within the loop.
        let scope = self.new_scope(None);
        loop {
            let symbol = (Symbol::Genvar(Some(value)), variable.place());
            self.scopes[scope].symbols.insert(variable.text(), symbol);
            if !self.within(scope, |unit| unit.constant(condition))?.is_true() {
                return Ok(());
            }
            if !seen.insert(value) || seen.len() > MAX_BLOCKS {
                self.session.aborted.set(true);
                let message = format!(
                    "the loop over `{}` does not end within {MAX_BLOCKS} passes",
                    variable.text()
                );
                return Err(self.error(node.place(), "endless-loop", message));
            }
            let before = self.session.error_count();
            inner(self, value, variable)?;
            if self.session.error_count() > before {
                // The next passes would only have the same mistakes.
                return Err(Reported);
            }
            value = self.within(scope, |unit| unit.constant_integer(next))?;
        }
    }

    /// The genvar that an assignment of a loop changes.
    pub fn genvar(&mut self, assignment: Node<'t>) -> Outcome<crate::syntax::Leaf<'t>> {
        let target = assignment.expressions().next();
        let Some(name) = target.and_then(super::name::simple_name) else {
            let message = "the loop needs a genvar here";
            return Err(self.error(assignment.place(), "invalid-target", message));
        };
        match self.lookup(name.text()) {
            Some((Symbol::Genvar(None), _)) => Ok(name),
            Some((Symbol::Genvar(Some(_)), _)) => {
                let message = format!("a loop around this one uses `{}` already", name.text());
                Err(self.error(name.place(), "invalid-target", message))
            }
            Some(_) => {
                let message = format!("`{}` is no genvar", name.text());
                Err(self.error(name.place(), "invalid-target", message))
            }
            None => Err(self.unknown(name)),
        }
    }
}
