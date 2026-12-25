//! What digital code and an analog part of the same program have in common:
//! who owns a name, and how one reads the other.
//!
//! A program with both parts is built twice from the same syntax tree. The
//! digital side comes first and knows all names. It leaves a hidden signal
//! for each analog value that digital code reads and for each analog event
//! for which it waits. The analog side then calculates these values, and asks
//! for a counter for each digital event for which an analog block waits.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use rustscape_digital::{
    Bits, Declared, Edge, Item, Op, Part, Process, ProcessKind, Scope as Place, ScopeKind,
    SignalKind, Term, Value, Variable, Watched,
};

use super::select::Thing;
use super::{Constant, Elaborator, Shape, Symbol, Type, elements};
use crate::mixed::{Choice, Converter, Count, End, Info, Known, Seen};
use crate::model::DisciplineId;
use crate::report::Outcome;
use crate::syntax::{self, Element, Kind, Node};

/// What a name of the analog part stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Analog {
    Real,
    Integer,
    Event,
    /// Something that has no value for digital code.
    Nothing,
}

/// What the digital side of a program with both parts needs besides.
pub(super) struct Mixed<'t> {
    pub choice: Choice<'t>,
    /// The disciplines that declarations give, and later all that are known.
    pub disciplines: HashMap<Thing, DisciplineId>,
    /// Disciplines for nets of other modules.
    pub foreign: Vec<(usize, Node<'t>, DisciplineId)>,
    /// The names of each module that its analog blocks change, and whether
    /// they do so only after events, so that the value stays in between.
    owned: HashMap<syntax::Place, Rc<HashMap<&'t str, bool>>>,
    /// The modules that the analog side has to look at.
    pub analog: BTreeSet<usize>,
    pub continuous: HashSet<usize>,
    /// For the bits of nets between drivers and receivers of which a
    /// converter stands: the bit that receivers see.
    pub received: Vec<(u32, u32)>,
    /// The same by the bit that stands for all joined ones.
    pub seen_by: HashMap<u32, u32>,
    pub rules: Option<Vec<super::convert::Rule<'t>>>,
    pub shared: super::convert::Shared,
    /// Nets that the program does not write.
    pub hidden_nets: HashSet<usize>,
    /// For those that carry the value of an expression or a variable outside:
    /// how to name it, and which of its bits comes first if it has several.
    pub outside: HashMap<usize, (String, Option<u32>)>,
    /// The bits of converters that are read or driven elsewhere.
    pub reads: HashMap<u32, u32>,
    pub drives: HashMap<u32, u32>,
    pub converters: Vec<Converter<'t>>,
    /// The ports for which the analog side makes no connection of its own.
    pub converted: HashSet<(String, usize)>,
    pub joins: Vec<(End, End)>,
    /// The bits that gates have at analog nets, by the scope and the place of
    /// the terminal.
    pub terminals: HashMap<(usize, syntax::Place), Vec<u32>>,
    /// Whether the module being built is a converter.
    pub converting: bool,
    /// Whether the code that is written belongs to a procedure.
    procedure: bool,
    /// The analog values and events that digital code uses.
    seen: Vec<Seen<'t>>,
    known: HashMap<(usize, syntax::Place, bool), usize>,
    /// Hidden signals with their names.
    hidden: Vec<(String, u32, Declared, u32)>,
}

impl<'t> Mixed<'t> {
    pub fn new(choice: Choice<'t>) -> Self {
        Self {
            choice,
            disciplines: HashMap::new(),
            foreign: Vec::new(),
            owned: HashMap::new(),
            analog: BTreeSet::new(),
            continuous: HashSet::new(),
            received: Vec::new(),
            seen_by: HashMap::new(),
            rules: None,
            shared: BTreeMap::new(),
            hidden_nets: HashSet::new(),
            outside: HashMap::new(),
            reads: HashMap::new(),
            drives: HashMap::new(),
            converters: Vec::new(),
            converted: HashSet::new(),
            joins: Vec::new(),
            terminals: HashMap::new(),
            converting: false,
            procedure: false,
            seen: Vec::new(),
            known: HashMap::new(),
            hidden: Vec::new(),
        }
    }
}

/// The names of a module to which its analog blocks assign, or whose events
/// they trigger, and whether this is only done after an event. Names that a
/// block declares for itself do not count.
fn changed_by_analog(module: Node<'_>) -> HashMap<&str, bool> {
    fn walk<'t>(
        node: Node<'t>,
        after_event: bool,
        own: &mut Vec<&'t str>,
        found: &mut HashMap<&'t str, bool>,
    ) {
        let after_event = after_event || node.kind() == Kind::AtEvent || node.has("initial");
        let before = own.len();
        if node.kind() == Kind::Block {
            let declared = node.all(Kind::VariableDeclaration).chain(node.all(Kind::Parameter));
            let names = declared.flat_map(|node| node.all(Kind::Declarator));
            own.extend(names.filter_map(Node::name).map(syntax::Leaf::text));
        }
        let target = match node.kind() {
            Kind::Assignment | Kind::Trigger => node.expressions().next(),
            _ => None,
        };
        let mut targets: Vec<Node<'t>> = target.into_iter().collect();
        while let Some(target) = targets.pop() {
            if target.kind() == Kind::Concat {
                targets.extend(target.expressions());
            } else if let Some(name) = target.name()
                && !target.has(".")
                && !own.contains(&name.text())
            {
                *found.entry(name.text()).or_insert(true) &= after_event;
            }
        }
        node.nodes().for_each(|child| walk(child, after_event, own, found));
        own.truncate(before);
    }
    let mut found = HashMap::new();
    let mut waiting = vec![module];
    while let Some(node) = waiting.pop() {
        match node.kind() {
            Kind::Analog => walk(node, false, &mut Vec::new(), &mut found),
            Kind::Module
            | Kind::Generate
            | Kind::Block
            | Kind::If
            | Kind::For
            | Kind::Case
            | Kind::CaseItem => waiting.extend(node.nodes()),
            _ => {}
        }
    }
    found
}

/// Whether only the analog part can have such a parameter: a text or an array.
pub(super) fn is_foreign(node: Node<'_>, declarator: Node<'_>) -> bool {
    node.has("string") || declarator.child(Kind::Dimension).is_some()
}

/// The same by the name of the parameter.
pub(super) fn foreign_parameter(module: Node<'_>, name: &str) -> bool {
    let head = module.child(Kind::ModuleParameters).into_iter().flat_map(Node::nodes);
    let all = head.chain(module.nodes()).filter(|node| node.kind() == Kind::Parameter);
    let mut all = all.flat_map(|node| node.all(Kind::Declarator).map(move |one| (node, one)));
    all.any(|(node, one)| one.name().is_some_and(|own| own.text() == name) && is_foreign(node, one))
}

/// The parameter for which `aliasparam` declares another name.
pub(super) fn alias_of<'t>(module: Node<'t>, name: &str) -> Option<&'t str> {
    module.all(Kind::AliasParameter).find_map(|node| {
        let mut names = node.leaves().filter(|leaf| leaf.is_name());
        let own = names.next()?;
        names.next().filter(|_| own.text() == name).map(syntax::Leaf::text)
    })
}

/// Whether a module has an analog block.
fn is_analog(module: Node<'_>) -> bool {
    let mut waiting = vec![module];
    while let Some(node) = waiting.pop() {
        match node.kind() {
            Kind::Analog => return true,
            Kind::Module
            | Kind::Generate
            | Kind::Block
            | Kind::If
            | Kind::For
            | Kind::Case
            | Kind::CaseItem => waiting.extend(node.nodes()),
            _ => {}
        }
    }
    false
}

impl<'t> Elaborator<'_, 't> {
    pub(super) fn converting(&self) -> bool {
        self.mixed.as_ref().is_some_and(|mixed| mixed.converting)
    }

    /// Sets whether code belongs to a procedure, and returns what was set.
    pub(super) fn in_procedure(&mut self, new: bool) -> bool {
        self.mixed.as_mut().is_some_and(|mixed| std::mem::replace(&mut mixed.procedure, new))
    }

    // --- Declarations

    fn module_node(&self, scope: usize) -> Node<'t> {
        self.scopes[self.scopes[scope].module].node
    }

    /// Notes an analog block, function or branch.
    pub(super) fn analog_part(&mut self, scope: usize, node: Node<'t>) {
        let module = self.scopes[scope].module;
        if let Some(mixed) = &mut self.mixed {
            mixed.analog.insert(module);
        }
        let names: Vec<_> = match node.kind() {
            Kind::AnalogFunction => node.name().into_iter().collect(),
            Kind::BranchDeclaration => node.all(Kind::Declarator).filter_map(Node::name).collect(),
            _ => Vec::new(),
        };
        for name in names {
            let _ = self.declare(scope, name, Symbol::Analog(Analog::Nothing));
        }
    }

    /// A declaration that means nothing for the digital part.
    pub(super) fn analog_declaration(&mut self, scope: usize, node: Node<'t>) -> bool {
        if node.kind() == Kind::NetDeclaration && node.has("ground") {
            return true;
        }
        if node.kind() == Kind::VariableDeclaration && node.has("string") {
            for name in node.all(Kind::Declarator).filter_map(Node::name) {
                let _ = self.declare(scope, name, Symbol::Analog(Analog::Nothing));
            }
            return true;
        }
        false
    }

    /// Whether the analog blocks give a variable its value or trigger an
    /// event. If so, the name is declared.
    pub(super) fn owned(&mut self, scope: usize, node: Node<'t>, declarator: Node<'t>) -> bool {
        let module = self.module_node(scope);
        let kind = self.scopes[scope].kind;
        let Some(mixed) = &mut self.mixed else { return false };
        let Some(name) = declarator.name() else { return false };
        if !matches!(kind, ScopeKind::Module | ScopeKind::Generate) {
            return false;
        }
        let names =
            mixed.owned.entry(module.place()).or_insert_with(|| Rc::new(changed_by_analog(module)));
        if !names.contains_key(name.text()) {
            return false;
        }
        let own = if node.has("integer") {
            Analog::Integer
        } else if node.has("real") {
            Analog::Real
        } else if node.has("event") {
            Analog::Event
        } else {
            let message = format!("`{}` belongs to the digital part", name.text());
            let help =
                "an analog block can change only variables of the types `integer` and `real`";
            self.error_help(name.place(), "invalid-target", message, help);
            Analog::Nothing
        };
        // Whoever has an array reads it by elements, which the analog side
        // finds.
        let _ = self.declare(scope, name, Symbol::Analog(own));
        true
    }

    /// A parameter. The digital part does without a value that only the
    /// analog part can calculate.
    pub(super) fn mixed_parameter(&mut self, scope: usize, node: Node<'t>, one: Node<'t>) {
        let Some(name) = one.name() else { return };
        let foreign = is_foreign(node, one);
        self.used.insert(format!("{}.{}", self.scopes[scope].path, name.text()));
        if !foreign && !is_analog(self.module_node(scope)) {
            let _ = self.parameter(scope, node, one);
            return;
        }
        let known = !foreign && self.quietly(|own| own.parameter(scope, node, one)).is_some();
        if !known {
            let _ = self.declare(scope, name, Symbol::Analog(Analog::Nothing));
        }
    }

    /// Gives a net or variable the discipline in its declaration.
    pub(super) fn set_discipline(&mut self, scope: usize, thing: Thing, node: Node<'t>) -> Outcome {
        let Some(name) = node.child(Kind::TypeName).and_then(Node::name) else { return Ok(()) };
        if self.mixed.is_none() {
            return Ok(());
        }
        let discipline = self.discipline(name)?;
        let continuous = self.is_continuous(discipline);
        if continuous {
            let module = self.scopes[scope].module;
            let wrong = match thing {
                Thing::Variable(_) => true,
                Thing::Net(net) => self.nets[net].shape.is_real(),
            };
            if wrong {
                let message = format!("the discipline `{}` is only for nets", name.text());
                return Err(self.error(name.place(), "invalid-discipline", message));
            }
            if let Some(mixed) = &mut self.mixed {
                mixed.analog.insert(module);
            }
        }
        if let Some(mixed) = &mut self.mixed
            && let Some(first) = mixed.disciplines.insert(thing, discipline)
            && first != discipline
        {
            let message = "the net has two disciplines";
            return Err(self.error(name.place(), "incompatible-disciplines", message));
        }
        Ok(())
    }

    fn discipline(&self, name: syntax::Leaf<'t>) -> Outcome<DisciplineId> {
        self.session.natures().discipline(name.text()).ok_or_else(|| {
            let message = format!("there is no discipline `{}`", name.text());
            let help = "the standard ones come from `` `include \"disciplines.vams\" ``";
            self.error_help(name.place(), "unknown-discipline", message, help)
        })
    }

    pub(super) fn is_continuous(&self, discipline: DisciplineId) -> bool {
        let own = &self.session.natures()[discipline];
        own.domain == Some(crate::model::Domain::Continuous)
            || own.domain.is_none() && (own.potential.is_some() || own.flow.is_some())
    }

    pub(super) fn is_declared_continuous(&self, net: usize) -> bool {
        let own = self.mixed.as_ref().and_then(|own| own.disciplines.get(&Thing::Net(net)));
        own.is_some_and(|own| self.is_continuous(*own))
    }

    /// `electrical top.other.net;`
    pub(super) fn foreign_net(
        &mut self,
        scope: usize,
        node: Node<'t>,
        declarator: Node<'t>,
    ) -> Outcome<bool> {
        if self.mixed.is_none() || !declarator.has(".") {
            return Ok(false);
        }
        if let Some(name) = node.child(Kind::TypeName).and_then(Node::name) {
            let discipline = self.discipline(name)?;
            if let Some(mixed) = &mut self.mixed {
                mixed.foreign.push((scope, declarator, discipline));
            }
        }
        Ok(true)
    }

    /// Whether a declaration only says more about a name that is known.
    pub(super) fn only_discipline(
        &mut self,
        scope: usize,
        node: Node<'t>,
        name: &str,
        shape: Shape,
    ) -> Outcome<bool> {
        let Some(mixed) = &self.mixed else { return Ok(false) };
        let thing = match self.scopes[scope].names.get(name) {
            Some((Symbol::Net(net), _)) => Thing::Net(*net),
            Some((Symbol::Variable(variable), _)) => Thing::Variable(*variable),
            _ => return Ok(false),
        };
        let has = node.child(Kind::TypeName).is_some();
        if has == mixed.disciplines.contains_key(&thing) {
            return Ok(false);
        }
        let own = match thing {
            Thing::Net(net) => self.nets[net].shape,
            Thing::Variable(variable) => self.variables[variable].shape,
        };
        let same = own.range == shape.range
            || matches!(thing, Thing::Variable(_)) && own.width == shape.width;
        if !same {
            let message = format!("`{name}` has two different ranges");
            return Err(self.error(node.place(), "wrong-size", message));
        }
        if let (Thing::Net(net), Declared::Net(kind)) = (thing, shape.declared)
            && !has
        {
            let own = &mut self.nets[net];
            let first = own.first as usize;
            let bits = elements(&own.dimensions).unwrap_or(1) * u64::from(own.shape.width);
            own.shape.declared = shape.declared;
            own.shape.signed |= shape.signed;
            let last = first + usize::try_from(bits).unwrap_or(0);
            self.kinds[first..last].fill(kind);
        }
        Ok(true)
    }

    // --- Digital code that uses the analog part

    /// The type of something that belongs to the analog part.
    pub(super) fn analog_kind(&self, node: Node<'t>, own: Analog) -> Outcome<Type> {
        match own {
            Analog::Real => Ok(Type::Real),
            Analog::Integer => Ok(Type::Bits { width: 32, signed: true }),
            Analog::Event | Analog::Nothing => {
                let message = format!("`{}` has no value for the digital part", node.text());
                Err(self.error(node.place(), "type-mismatch", message))
            }
        }
    }

    /// Whether a call is a potential or flow such as `V(a, b)`.
    pub(super) fn is_access(&self, scope: usize, node: Node<'t>) -> bool {
        if self.mixed.is_none() || node.kind() != Kind::Call {
            return false;
        }
        let name = match node.children().next() {
            Some(Element::Leaf(leaf)) => leaf,
            Some(Element::Node(name)) => {
                let Some(leaf) = crate::model::simple_name(name) else { return false };
                leaf
            }
            None => return false,
        };
        let text = name.text();
        if matches!(name.raw(), "potential" | "flow") {
            return true;
        }
        let natures = self.session.natures().natures();
        natures.iter().any(|nature| &*nature.access == text)
            && !matches!(self.look_up(scope, text), Some((Symbol::Routine(_), _)))
    }

    /// The hidden signal for an analog value or event.
    fn seen(&mut self, scope: usize, node: Node<'t>, event: bool) -> Outcome<u32> {
        let key = (scope, node.place(), event);
        let known = self
            .mixed
            .as_ref()
            .and_then(|mixed| mixed.known.get(&key).map(|index| mixed.seen[*index].signal));
        if let Some(signal) = known {
            return Ok(signal);
        }
        self.session.reserve(8, node.place())?;
        let (module, prefix) = self.place_in_module(scope);
        let number = self.mixed.as_ref().map_or(0, |mixed| mixed.seen.len());
        let name = format!("#{}{number}", if event { "event" } else { "value" });
        let (kind, declared, width) = if event {
            (SignalKind::Bits(1), Declared::Register, 1)
        } else {
            (SignalKind::Real, Declared::Real, 1)
        };
        let signal = self.signal(name.clone(), kind);
        let path = self.scopes[module].path.clone();
        if let Some(mixed) = &mut self.mixed {
            mixed.analog.insert(module);
            mixed.known.insert(key, number);
            mixed.seen.push(Seen { module: path, prefix, node, event, signal, item: 0 });
            mixed.hidden.push((name, signal, declared, width));
        }
        Ok(signal)
    }

    /// The module of a scope, and the names of the generated blocks around it
    /// there, each followed by a point.
    fn place_in_module(&self, scope: usize) -> (usize, String) {
        let mut present = scope;
        while !matches!(self.scopes[present].kind, ScopeKind::Module | ScopeKind::Generate) {
            let Some(parent) = self.scopes[present].parent else { break };
            present = parent;
        }
        let module = self.scopes[present].module;
        (module, self.prefix(present))
    }

    /// The names of the blocks around a scope within its module.
    pub(super) fn prefix(&self, scope: usize) -> String {
        let module = &self.scopes[self.scopes[scope].module].path;
        let rest = self.scopes[scope].path[module.len()..].trim_start_matches('.');
        if rest.is_empty() { String::new() } else { format!("{rest}.") }
    }

    /// Whether a name stands for a variable to which analog blocks assign only
    /// after events.
    fn is_held(&mut self, scope: usize, node: Node<'t>) -> bool {
        if node.kind() != Kind::Name || self.mixed.is_none() {
            return false;
        }
        let Some(found) = self.quietly(|own| own.find(scope, node)) else { return false };
        if !matches!(found.symbol, Symbol::Analog(Analog::Real | Analog::Integer)) {
            return false;
        }
        let module = self.module_node(found.scope).place();
        let name = node.leaves().rfind(|leaf| leaf.is_name()).map_or("", syntax::Leaf::text);
        let names = self.mixed.as_ref().and_then(|mixed| mixed.owned.get(&module));
        names.and_then(|names| names.get(name)).copied().unwrap_or(false)
    }

    /// Leaves an analog value on the stack.
    pub(super) fn probe(&mut self, scope: usize, node: Node<'t>, kind: Type) -> Outcome<Type> {
        let held = self.is_held(scope, node);
        let wrong = if self.out.constant {
            Some(("not-constant", "is not constant"))
        } else if self.in_function {
            Some(("misplaced", "cannot be read in a function"))
        } else if !held && !self.mixed.as_ref().is_some_and(|mixed| mixed.procedure) {
            Some(("misplaced", "can only be read by a statement of a procedure"))
        } else {
            None
        };
        if let Some((code, wrong)) = wrong {
            let message = format!("the analog value `{}` {wrong}", node.text());
            let advice = "it changes all the time; read it after an event, such as \
                `always @(posedge clock)` or `always @(cross(V(a) - 1))`";
            return Err(self.error_help(node.place(), code, message, advice));
        }
        let signal = self.seen(scope, node, false)?;
        if held {
            // Each assignment brings the value over, for all that depend on it.
            self.seen(scope, node, true)?;
            self.out.reads.push(Part { signal, offset: 0, width: 64 });
        }
        self.op(Op::Load(Variable::Signal(signal)));
        self.adapt(Type::Real, kind);
        Ok(kind)
    }

    /// The term for an analog event, if it is one.
    pub(super) fn analog_event(&mut self, scope: usize, node: Node<'t>) -> Outcome<Option<Term>> {
        if self.mixed.is_none() {
            return Ok(None);
        }
        let own = match node.kind() {
            Kind::Call => {
                let first = node.leaves().next().map_or("", syntax::Leaf::raw);
                matches!(first, "cross" | "above" | "timer" | "absdelta")
            }
            Kind::Name => {
                matches!(self.find(scope, node)?.symbol, Symbol::Analog(Analog::Event))
                    || self.is_held(scope, node)
            }
            _ => false,
        };
        if !own {
            return Ok(None);
        }
        let signal = self.seen(scope, node, true)?;
        Ok(Some(Term { edge: Edge::Any, inputs: vec![signal], watched: Watched::Signal }))
    }

    /// Makes sure that a net has bits.
    pub(super) fn only_discrete(&self, net: usize, place: syntax::Place) -> Outcome {
        if !self.mixed.as_ref().is_some_and(|mixed| mixed.continuous.contains(&net)) {
            return Ok(());
        }
        let name = self.nets[net].name;
        let message = format!("the net `{name}` is analog and has no bits");
        let help = format!("read its potential with `V({name})`");
        Err(self.error_help(place, "type-mismatch", message, help))
    }

    // --- What the analog side gets

    /// Everything that the analog side needs to know.
    pub(super) fn info(&mut self) -> Info<'t> {
        self.hidden_items();
        let mut names: HashMap<String, Known> = HashMap::new();
        for (index, item) in self.out.program.items.iter().enumerate() {
            let path = format!("{}.{}", self.scopes_path(item.scope), item.name);
            names.insert(path, Known::Digital(super::emit::position(index)));
        }
        for scope in &self.scopes {
            for (name, (symbol, _)) in &scope.names {
                let known = match symbol {
                    Symbol::Net(net) => {
                        let mixed = self.mixed.as_ref();
                        match mixed.filter(|own| own.continuous.contains(net)) {
                            Some(mixed) => {
                                let own = mixed.disciplines.get(&Thing::Net(*net));
                                Known::Continuous(own.copied())
                            }
                            None if self.nets[*net].dimensions.is_empty() => continue,
                            None => Known::Array,
                        }
                    }
                    Symbol::Parameter(value, _) => match analog_value(value) {
                        Some(value) => Known::Parameter(value),
                        None => continue,
                    },
                    Symbol::Analog(_) => Known::Analog,
                    Symbol::Routine(_) => Known::Routine,
                    _ => continue,
                };
                names.insert(format!("{}.{name}", scope.path), known);
            }
        }
        let mut analog = HashSet::new();
        let modules = self.mixed.as_ref().map_or_default(|mixed| mixed.analog.clone());
        for module in modules {
            let mut present = Some(module);
            while let Some(scope) = present {
                if self.scopes[scope].kind == ScopeKind::Module
                    && !analog.insert(self.scopes[scope].path.clone())
                {
                    break;
                }
                present = self.scopes[scope].parent;
            }
        }
        // There is always something to run.
        analog.insert(self.scopes[0].path.clone());
        let mut result = Info { names, analog, ..Info::default() };
        for scope in &self.scopes {
            result.scopes.push(scope.path.clone());
            if matches!(scope.kind, ScopeKind::Module | ScopeKind::Generate) {
                result.blocks.insert(scope.path.clone());
            }
        }
        result.scopes.push("#mixed".to_owned());
        if let Some(mixed) = &mut self.mixed {
            result.converters = std::mem::take(&mut mixed.converters);
            result.converted = std::mem::take(&mut mixed.converted);
            result.joins = std::mem::take(&mut mixed.joins);
            result.seen = std::mem::take(&mut mixed.seen);
            result.items.clone_from(&self.out.program.items);
        }
        result
    }

    fn scopes_path(&self, scope: u32) -> &str {
        self.scopes.get(scope as usize).map_or("", |scope| &scope.path)
    }

    /// Adds the hidden signals to the items, in a scope of their own at the
    /// end.
    fn hidden_items(&mut self) {
        let Some(mixed) = &mut self.mixed else { return };
        let program = &mut self.out.program;
        if mixed.hidden.is_empty() {
            return;
        }
        if program.scopes.last().is_none_or(|scope| scope.name != "#mixed") {
            program.scopes.push(Place {
                name: "#mixed".to_owned(),
                parent: None,
                kind: ScopeKind::Generate,
                definition: String::new(),
            });
        }
        let scope = super::emit::position(program.scopes.len() - 1);
        for (name, signal, declared, width) in mixed.hidden.drain(..) {
            let item = super::emit::position(program.items.len());
            if let Some(own) = mixed.seen.iter_mut().find(|own| own.signal == signal) {
                own.item = item;
            }
            program.items.push(Item {
                name,
                scope,
                declared,
                range: None,
                elements: None,
                signed: false,
                parts: vec![Part { signal, offset: 0, width }],
            });
        }
    }

    /// Writes the counters of the digital events for which the analog side
    /// waits, and returns the item of each.
    pub(super) fn counters(&mut self, counts: &[Count<'t>]) -> Vec<u32> {
        let paths: BTreeMap<String, usize> =
            self.scopes.iter().enumerate().map(|(index, own)| (own.path.clone(), index)).collect();
        let before = self.out.program.items.len();
        for (index, count) in counts.iter().enumerate() {
            let name = format!("#count{index}");
            let signal = self.signal(name.clone(), SignalKind::Bits(32));
            if let Some(mixed) = &mut self.mixed {
                mixed.hidden.push((name, signal, Declared::Register, 32));
            }
            let prefix = count.prefix.trim_end_matches('.');
            let path = if prefix.is_empty() {
                count.module.clone()
            } else {
                format!("{}.{prefix}", count.module)
            };
            if let Some(scope) = paths.get(&path) {
                let _ = self.counter(*scope, count, signal);
            }
        }
        self.hidden_items();
        (before..self.out.program.items.len()).map(super::emit::position).collect()
    }

    fn counter(&mut self, scope: usize, count: &Count<'t>, signal: u32) -> Outcome {
        // The variables of analog loops have a value here.
        let mut covered = Vec::new();
        for (name, value, place) in &count.genvars {
            let symbol = (Symbol::Parameter(super::hierarchy::number(*value), None), *place);
            covered.push((*name, self.scopes[scope].names.insert(name, symbol)));
        }
        self.origin(count.node.place());
        let store = Op::Store { variable: Variable::Signal(signal), element: false, part: None };
        let first = self.code(|own| {
            own.push(Bits::zero(32));
            own.op(store);
            Ok(())
        });
        let entry = self.code(|own| {
            let begin = own.here();
            let (term, _) = own.reads(|own| own.event(scope, count.node))?;
            let watch = own.new_watch(vec![term]);
            own.op(Op::WaitEvent(watch));
            own.op(Op::Load(Variable::Signal(signal)));
            own.push(Bits::from_u64(32, 1));
            own.op(Op::Binary(rustscape_digital::Binary::Add));
            own.op(store);
            own.op(Op::Jump(begin));
            Ok(())
        });
        for (name, before) in covered {
            match before {
                Some(before) => self.scopes[scope].names.insert(name, before),
                None => self.scopes[scope].names.remove(name),
            };
        }
        let processes = &mut self.out.program.processes;
        processes.push(Process { kind: ProcessKind::Setup, entry: first? });
        processes.push(Process { kind: ProcessKind::Always, entry: entry? });
        Ok(())
    }
}

/// A parameter for the analog part, if it can have such a value.
fn analog_value(own: &Constant) -> Option<crate::model::Value> {
    Some(match &own.value {
        Value::Real(value) => crate::model::Value::Real(*value),
        Value::Bits(bits) => {
            let value =
                if own.signed { bits.to_i64()? } else { i64::try_from(bits.to_u64()?).ok()? };
            crate::model::Value::Integer(i32::try_from(value).ok()?)
        }
    })
}

/// A name for messages about a discipline.
pub(super) fn discipline_name(
    natures: &crate::model::Natures,
    discipline: Option<DisciplineId>,
) -> Arc<str> {
    discipline.map_or_else(|| "logic".into(), |own| Arc::clone(&natures[own].name))
}
