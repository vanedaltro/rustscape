//! From the statements of a netlist to components of the equation model.
//!
//! A subcircuit becomes a component whose pins are nodes, and each element a
//! child of the component it stands in. Parameters stay parameters, so that they
//! can still change in the finished model. Values that decide how a model is
//! built are different: a subcircuit has one definition for each set of them.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use rustscape_ir::{
    BinaryOp, ChildId, ComponentBuilder, ComponentId, Diagnostic, DomainId, Expr, ExprKind,
    Extrapolation, Interpolation, Library, NodeId, NodeRef, Origin, Priority, Severity, Table,
    VariableId,
};

use crate::deck::{Assignment, Deck, Element, Function, Parsed, ground};
use crate::devices::Maker;
use crate::elements::{Coupling, Decision, Mode, Part, Plan, Reader, Start, plan};
use crate::evaluate::{Effort, Names, Value, along, binary, evaluate, quantity};
use crate::expression::{Node, Tree};
use crate::scope::{Env, constant};

/// How many elements a circuit may have with all its subcircuits.
const ELEMENTS: usize = 100_000;
/// How deeply subcircuits may use each other.
const DEPTH: usize = 50;
/// How many inductors may be coupled in one group.
const WINDINGS: usize = 100;

/// Which voltages sources hold while an operating point is searched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hold {
    /// Those of `.ic`.
    pub conditions: bool,
    /// Those of `.nodeset`.
    pub guesses: bool,
}

/// What is wanted from a circuit.
#[derive(Debug, Clone)]
pub(crate) struct Wanted {
    pub mode: Mode,
    pub hold: Hold,
    /// Whether a subcircuit is wanted for use outside of netlists. It then has
    /// all global nodes, whether it needs them or not.
    pub alone: bool,
    /// Parameters that replace the values of elements of the circuit itself.
    pub swept: BTreeMap<String, String>,
}

/// What happens to a coil.
#[derive(Debug)]
struct Group {
    /// The names of the inductors.
    members: Vec<String>,
    /// The coupling of two of them, by position.
    factors: BTreeMap<(usize, usize), Tree>,
    perfect: bool,
    origin: Origin,
}

/// A name of a subcircuit that its user must give a value: one that it does not
/// define, or one of a certain definition around it.
type Need = (Option<usize>, String);

/// An element in a finished definition.
#[derive(Debug)]
struct Piece {
    /// The name in the netlist and in the component.
    name: String,
    ident: String,
    nodes: Vec<String>,
    starts: Vec<Start>,
    signal: Option<(Tree, Tree)>,
    switches: bool,
    /// The definition of a subcircuit, and values for its parameters.
    sub: Option<(Rc<Definition>, BTreeMap<String, Tree>)>,
}

/// The component of a subcircuit for certain values.
#[derive(Debug)]
struct Definition {
    scope: usize,
    id: ComponentId,
    /// The elements with everything inside them.
    size: usize,
    decisions: Vec<(Tree, Decision)>,
    /// Names from outside, and those of the parameters for them.
    needs: Vec<(Need, String)>,
    /// Parameters that every use has to give.
    required: Vec<String>,
    /// Nodes in the netlist and in the component.
    nodes: BTreeMap<String, String>,
    /// Parameters in the netlist and in the component.
    parameters: BTreeMap<String, String>,
    /// Global nodes, which are connected through all definitions.
    globals: BTreeSet<String>,
    pieces: Vec<Piece>,
}

/// What a finished circuit consists of.
#[derive(Debug, Default)]
pub(crate) struct Found {
    /// The variables with the voltages of all nodes.
    pub nodes: BTreeMap<String, String>,
    /// The components of all elements.
    pub elements: BTreeMap<String, String>,
    /// Inputs of sources with a signal for `.ac`: size and phase in degrees.
    pub signals: Vec<(String, f64, f64)>,
    /// Variables that begin with a value if no operating point is wanted.
    pub starts: Vec<(String, f64, bool)>,
    /// The components of switches with two states.
    pub switches: Vec<String>,
    /// The parameters of the component.
    pub parameters: BTreeMap<String, String>,
}

/// Names that a component can have.
#[derive(Debug, Default)]
pub(crate) struct Idents(BTreeSet<String>);

impl Idents {
    pub fn make(&mut self, name: &str) -> String {
        let known = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
        let mut ident: String = name.chars().map(known).collect();
        if !ident.starts_with(|c: char| c.is_ascii_alphabetic()) {
            ident.insert(0, 'n');
        }
        while !self.0.insert(ident.clone()) {
            ident.push('_');
        }
        ident
    }
}

/// What a subcircuit that stands alone shows to whoever uses it: each name in
/// the netlist, and its name in the component.
#[derive(Debug, Default)]
pub(crate) struct Outside {
    pub parameters: Vec<(String, String)>,
    /// The pins, then all global nodes.
    pub pins: Vec<(String, String)>,
    idents: Idents,
}

/// Words with a meaning in Scape, so nothing outside can have these names.
const RESERVED: [&str; 34] = [
    "annotations",
    "branches",
    "break",
    "case",
    "catch",
    "components",
    "connections",
    "continue",
    "else",
    "elseif",
    "end",
    "equations",
    "events",
    "for",
    "function",
    "global",
    "if",
    "inputs",
    "intermediates",
    "let",
    "modecharts",
    "nodes",
    "otherwise",
    "outputs",
    "parameters",
    "parfor",
    "persistent",
    "return",
    "spmd",
    "switch",
    "time",
    "try",
    "variables",
    "while",
];

/// No names yet, for something that is used in Scape.
pub(crate) fn names() -> Idents {
    Idents(RESERVED.map(str::to_owned).into())
}

impl Outside {
    pub fn new(deck: &Deck, scope: usize) -> Self {
        let own = &deck.scopes[scope];
        let mut idents = names();
        let mut parameters: Vec<&str> = Vec::new();
        for name in own.formals.iter().map(|own| own.name.as_str()).chain(["temper"]) {
            if !parameters.contains(&name) {
                parameters.push(name);
            }
        }
        let mut pins: Vec<&String> = own.pins.iter().map(|(pin, _)| pin).collect();
        for name in &deck.globals {
            if !pins.contains(&name) {
                pins.push(name);
            }
        }
        let mut make = |name: &str| (name.to_owned(), idents.make(name));
        let parameters = parameters.into_iter().map(&mut make).collect();
        let pins = pins.into_iter().map(|name| make(name)).collect();
        Self { parameters, pins, idents }
    }
}

pub(crate) struct Translator<'t> {
    pub deck: &'t Deck,
    pub library: &'t mut Library,
    pub electrical: DomainId,
    pub wanted: Wanted,
    pub effort: &'t Effort,
    pub messages: Vec<Diagnostic>,
    definitions: HashMap<usize, Vec<Rc<Definition>>>,
}

/// A definition that is being made.
struct Draft {
    pieces: Vec<Piece>,
    plans: Vec<(Plan, ComponentId)>,
    groups: Vec<Group>,
    inductances: BTreeMap<String, Tree>,
    decisions: Vec<(Tree, Decision)>,
    nodes: BTreeMap<String, String>,
    globals: BTreeSet<String>,
    parameters: BTreeMap<String, String>,
    idents: Idents,
    size: usize,
}

impl<'t> Translator<'t> {
    pub fn new(
        deck: &'t Deck,
        library: &'t mut Library,
        electrical: DomainId,
        wanted: Wanted,
        effort: &'t Effort,
    ) -> Self {
        let (messages, definitions) = (Vec::new(), HashMap::new());
        Self { deck, library, electrical, wanted, effort, messages, definitions }
    }

    /// Makes the whole circuit. Mistakes are among the messages.
    pub fn circuit(&mut self) -> Option<(ComponentId, Found)> {
        let effort = self.effort;
        let env = Env::new(self.deck, 0, None, BTreeMap::new(), effort);
        let definition = self.definition(&env)?;
        let mut found = Found::default();
        let nodes = &definition.nodes;
        let own = nodes.iter().map(|(name, ident)| (name.clone(), format!("{ident}.v")));
        found.nodes = own.collect();
        found.parameters.clone_from(&definition.parameters);
        let outer = found.nodes.clone();
        match self.walk(&env, &definition, ("", ""), &outer, &mut found) {
            Ok(()) => Some((definition.id, found)),
            Err(error) => {
                self.messages.push(error);
                None
            }
        }
    }

    /// Makes a subcircuit that stands alone. `values` are for its parameters, by
    /// their names in the component.
    pub fn alone(&mut self, scope: usize, values: &BTreeMap<String, f64>) -> Option<ComponentId> {
        let effort = self.effort;
        let outer = Env::new(self.deck, 0, None, BTreeMap::new(), effort);
        let at = &self.deck.scopes[scope].origin;
        let given = Outside::new(self.deck, scope).parameters.into_iter().filter_map(|own| {
            let value = values.get(&own.1)?;
            Some((own.0, Tree::number(*value, at)))
        });
        let env = Env::new(self.deck, scope, Some(&outer), given.collect(), effort);
        self.definition(&env).map(|definition| definition.id)
    }

    /// Whether this is the subcircuit that was wanted alone.
    fn is_alone(&self, env: &Env) -> bool {
        self.wanted.alone && env.chain().count() == 2
    }

    /// Finds or makes the definition for a use of a subcircuit.
    fn definition(&mut self, env: &Env) -> Option<Rc<Definition>> {
        for known in self.definitions.get(&env.scope).into_iter().flatten() {
            if fits(known, env) {
                return Some(Rc::clone(known));
            }
        }
        if env.chain().skip(1).any(|outer| outer.scope == env.scope) {
            let scope = env.scope();
            let text = format!("the subcircuit `{}` contains itself", scope.name);
            let error = Diagnostic::error("cyclic-composition", text);
            self.messages.push(error.at(&scope.origin, "defined here"));
            return None;
        }
        if env.chain().count() > DEPTH + 1 {
            let text = format!("subcircuits use each other more than {DEPTH} times");
            let error = Diagnostic::error("too-deep", text);
            self.messages.push(error.at(&env.scope().origin, "stopped here"));
            return None;
        }
        let made = self.make(env).map(Rc::new)?;
        self.definitions.entry(env.scope).or_default().push(Rc::clone(&made));
        Some(made)
    }

    fn make(&mut self, env: &Env) -> Option<Definition> {
        let mut draft = self.draft(env)?;
        let scope = env.scope();
        let mut builder = ComponentBuilder::new(self.library, &Idents::default().make(&scope.name));
        builder.locate(&scope.origin);
        let nodes = BTreeMap::new();
        let mut symbols = Symbols {
            c: builder,
            library: self.library,
            current: self.library.domain(self.electrical).through.first().map_or("i", |i| &i.name),
            env,
            place: None,
            behaves: false,
            idents: std::mem::take(&mut draft.idents),
            idents_of: &draft.parameters,
            values: BTreeMap::new(),
            needs: Vec::new(),
            required: Vec::new(),
            fixed: Vec::new(),
            nodes,
            children: BTreeMap::new(),
            pieces: &draft.pieces,
            rates: 0,
        };
        let wired = symbols.fill(&draft, self.electrical, self.deck, &self.wanted);
        let Symbols { c, needs, required, values, fixed, .. } = symbols;
        draft.decisions.extend(fixed);
        let names: Vec<String> = values
            .into_iter()
            .filter(|((scope, name), _)| env.at(*scope).structural.borrow().contains(name))
            .map(|(_, (ident, _))| ident)
            .collect();
        let finished = wired.and_then(|()| c.finish());
        let mut component = match finished {
            Ok(component) => component,
            Err(error) => {
                self.messages.push(error);
                return None;
            }
        };
        for own in &mut component.parameters {
            own.structural = names.contains(&own.name);
        }
        let id = self.library.add(component);
        let Draft { pieces, decisions, nodes, parameters, globals, size, .. } = draft;
        let scope = env.scope;
        Some(Definition {
            scope,
            id,
            size,
            decisions,
            needs,
            required,
            nodes,
            parameters,
            globals,
            pieces,
        })
    }

    /// Reads all elements and makes their definitions.
    fn draft(&mut self, env: &Env) -> Option<Draft> {
        let scope = env.scope();
        let mut failed = false;
        for own in &scope.parameters {
            if let Err(error) = env.lookup(&own.name, &own.origin) {
                self.messages.push(error);
                failed = true;
            }
        }
        for own in env.given.values() {
            if let Err(error) = env.caller.map_or(Ok(0.0), |caller| caller.number(own)) {
                self.messages.push(error);
                failed = true;
            }
        }
        // Who uses the component sees its parameters and pins, so these come first.
        let outside = if self.is_alone(env) {
            Outside::new(self.deck, env.scope)
        } else {
            Outside::default()
        };
        let mut idents = outside.idents;
        let mut parameters: BTreeMap<String, String> = outside.parameters.into_iter().collect();
        let nodes = outside.pins.into_iter().collect();
        let mut first: BTreeMap<&str, Origin> = BTreeMap::new();
        let mut parts: Vec<(&Element, String)> = Vec::new();
        for element in &scope.elements {
            if let Some(before) = first.insert(&element.name, element.origin()) {
                let text = format!("the element `{}` is defined twice", element.name);
                let error = Diagnostic::error("duplicate-name", text);
                self.messages.push(
                    error.at(&element.origin(), "defined again here").at(&before, "first here"),
                );
                failed = true;
            }
            if element.letter() != 'k' {
                parts.push((element, idents.make(&element.name)));
            }
        }
        let mut decisions = Vec::new();
        let groups = match self.groups(env, &mut decisions) {
            Ok(groups) => groups,
            Err(error) => {
                self.messages.push(error);
                (failed, Vec::new()).1
            }
        };
        if failed {
            return None;
        }
        let own = scope.formals.iter().chain(&scope.parameters);
        for own in own {
            let entry = parameters.entry(own.name.clone());
            entry.or_insert_with(|| idents.make(&own.name));
        }
        let mut draft = Draft {
            pieces: Vec::new(),
            plans: Vec::new(),
            groups,
            inductances: BTreeMap::new(),
            decisions,
            nodes,
            globals: BTreeSet::new(),
            parameters,
            idents,
            size: 0,
        };
        let before = self.errors();
        for (element, ident) in parts {
            if let Err(error) = self.part(env, element, ident, &mut draft) {
                self.messages.push(error);
            }
            // Many mistakes of one kind say no more than some.
            if draft.size > ELEMENTS || self.errors() > before + 100 {
                break;
            }
        }
        if draft.size > ELEMENTS {
            let text = format!("the circuit has more than {ELEMENTS} elements");
            let error = Diagnostic::error("too-large", text);
            self.messages.push(error.at(&scope.origin, "with everything in here"));
        }
        self.nodes(env, &mut draft);
        (self.errors() == before).then_some(draft)
    }

    fn errors(&self) -> usize {
        self.messages.iter().filter(|own| own.severity == Severity::Error).count()
    }

    fn part(
        &mut self,
        env: &Env,
        element: &Element,
        ident: String,
        draft: &mut Draft,
    ) -> Parsed<()> {
        let group = draft.groups.iter().find(|group| group.members.contains(&element.name));
        let coupling = match group {
            None => Coupling::None,
            Some(group) if group.perfect => Coupling::Perfect,
            Some(_) => Coupling::Loose,
        };
        let origin = element.origin();
        let maker = Maker { library: self.library, electrical: self.electrical, at: &origin };
        let mode = self.wanted.mode;
        let (decisions, messages) = (&mut draft.decisions, &mut self.messages);
        let swept = &self.wanted.swept;
        let swept = swept.get(&element.name).filter(|_| env.caller.is_none());
        let mut reader = Reader { env, maker, mode, coupling, swept, decisions, messages };
        let mut plan = plan(&mut reader, element)?;
        if coupling != Coupling::None {
            let inductance = reader.inductance(element)?;
            draft.inductances.insert(element.name.clone(), inductance);
        }
        for (_, tree, _) in &plan.sets {
            env.number(tree)?;
        }
        // Global nodes can also be only looked at.
        let mut pending: Vec<&Tree> = plan.supplies.iter().map(|(_, tree, _)| tree).collect();
        while let Some(tree) = pending.pop() {
            if let Node::Voltage(node, other) = tree.node() {
                let globals = &self.deck.globals;
                let seen = std::iter::once(node).chain(other).filter(|own| globals.contains(own));
                draft.globals.extend(seen.cloned());
            }
            pending.extend(tree.parts());
        }
        let empty = Part::Sub { scope: 0, given: BTreeMap::new() };
        let (id, sub) = match std::mem::replace(&mut plan.part, empty) {
            Part::Made(component) => {
                draft.size += 1;
                (self.library.add(*component), None)
            }
            Part::Sub { scope, given } => {
                let inner = Env::new(self.deck, scope, Some(env), given.clone(), self.effort);
                let Some(definition) = self.definition(&inner) else {
                    // The reason is known already.
                    return Err(Diagnostic::error(
                        "failed-subcircuit",
                        format!("`{}` cannot be built", element.name),
                    )
                    .at(&origin, "used here"));
                };
                draft.size = draft.size.saturating_add(definition.size.max(1));
                for own in &definition.globals {
                    draft.globals.insert(own.clone());
                }
                (definition.id, Some((definition, given)))
            }
        };
        draft.pieces.push(Piece {
            name: element.name.clone(),
            ident,
            nodes: plan.nodes.iter().map(|(_, node)| node.clone()).collect(),
            starts: plan.starts.clone(),
            signal: plan.signal.clone(),
            switches: plan.switches,
            sub,
        });
        draft.plans.push((plan, id));
        Ok(())
    }

    /// Finds all nodes and gives them names.
    fn nodes(&mut self, env: &Env, draft: &mut Draft) {
        let scope = env.scope();
        for (pin, origin) in &scope.pins {
            if pin == "0" {
                let text = "node 0 is the reference everywhere, so it cannot be a pin";
                let error = Diagnostic::error("invalid-name", text);
                self.messages.push(error.at(origin, "here"));
            }
            let idents = &mut draft.idents;
            draft.nodes.entry(pin.clone()).or_insert_with_key(|name| idents.make(name));
        }
        let used = draft.pieces.iter().flat_map(|piece| piece.nodes.clone());
        let is_pin = |name: &str| scope.pins.iter().any(|(pin, _)| pin == name);
        if self.is_alone(env) {
            draft.globals.extend(self.deck.globals.iter().cloned());
        }
        draft.globals.retain(|name| !is_pin(name));
        let used: Vec<String> = used.chain(draft.globals.iter().cloned()).collect();
        for name in used {
            if name == "0" {
                continue;
            }
            if self.deck.globals.contains(&name) && !is_pin(&name) {
                draft.globals.insert(name.clone());
            }
            let idents = &mut draft.idents;
            draft.nodes.entry(name).or_insert_with_key(|name| idents.make(name));
        }
    }

    /// Reads the couplings and joins the inductors that belong together.
    fn groups(&mut self, env: &Env, decisions: &mut Vec<(Tree, Decision)>) -> Parsed<Vec<Group>> {
        let scope = env.scope();
        let mut groups: Vec<Group> = Vec::new();
        let inductors = scope.elements.iter().filter(|own| own.letter() == 'l');
        let inductors: BTreeSet<&str> = inductors.map(|own| own.name.as_str()).collect();
        for element in scope.elements.iter().filter(|element| element.letter() == 'k') {
            let mut cursor = element.cursor();
            let mut names: Vec<String> = Vec::new();
            loop {
                cursor.skip();
                let Some(token) = cursor.peek().filter(|token| token.text.starts_with('l')) else {
                    break;
                };
                let known = inductors.contains(token.text.as_str());
                if !known || names.contains(&token.text) {
                    let text = "expected the name of another inductor here";
                    return Err(
                        cursor.error(if known { "unexpected" } else { "unknown-name" }, text)
                    );
                }
                names.push(token.text.clone());
                cursor.next += 1;
            }
            if names.len() < 2 {
                return Err(cursor.error("unexpected", "a coupling needs two inductors"));
            }
            cursor.accept_word("k");
            cursor.accept(crate::token::Kind::Equals);
            let factor = crate::deck::value(&mut cursor, self.deck.dialect)?;
            if cursor.peek().is_some() {
                return Err(cursor.error("unsupported", "models of cores are not supported"));
            }
            let group = join(&mut groups, &names, &element.origin());
            for (k, first) in names.iter().enumerate() {
                for second in &names[k + 1..] {
                    let index = |name: &String| group.members.iter().position(|own| own == name);
                    let (a, b) = (index(first).unwrap_or(0), index(second).unwrap_or(0));
                    let pair = (a.min(b), a.max(b));
                    if group.factors.insert(pair, factor.clone()).is_some() {
                        let text = format!("`{first}` and `{second}` are coupled twice");
                        let error = Diagnostic::error("duplicate-name", text);
                        return Err(error.at(&element.origin(), "here"));
                    }
                }
            }
        }
        for group in &mut groups {
            check_couplings(env, group, decisions)?;
        }
        Ok(groups)
    }

    /// Goes through all elements and collects what only a finished circuit has.
    fn walk(
        &self,
        env: &Env,
        definition: &Definition,
        (prefix, path): (&str, &str),
        nodes: &BTreeMap<String, String>,
        found: &mut Found,
    ) -> Parsed<()> {
        for piece in &definition.pieces {
            let (name, own) = (format!("{prefix}{}", piece.name), format!("{path}{}", piece.ident));
            if let Some((size, phase)) = &piece.signal {
                let signal = (format!("{own}.ac"), env.number(size)?, env.number(phase)?);
                found.signals.push(signal);
            }
            if piece.switches {
                found.switches.push(own.clone());
            }
            for start in &piece.starts {
                let value = match (&start.own, start.nodes) {
                    (Some(tree), _) => env.number(tree)?,
                    (None, Some((from, to))) => {
                        let at = |k: usize| {
                            let node = piece.nodes.get(k).and_then(|node| nodes.get(node));
                            node.map_or(Ok(0.0), |node| self.condition(node, found))
                        };
                        at(from)? - at(to)?
                    }
                    (None, None) => 0.0,
                };
                let firm = start.own.is_some() || !start.guess;
                found.starts.push((format!("{own}.{}", start.variable), value, firm));
            }
            if let Some((inner, given)) = &piece.sub {
                let env = Env::new(self.deck, inner.scope, Some(env), given.clone(), self.effort);
                let (prefix, path) = (format!("{name}."), format!("{own}."));
                let mut own = BTreeMap::new();
                for (node, ident) in &inner.nodes {
                    let pin = env.scope().pins.iter().position(|(pin, _)| pin == node);
                    let outer = match pin {
                        Some(k) => piece.nodes.get(k),
                        None => inner.globals.contains(node).then_some(node),
                    };
                    let place = match outer {
                        Some(outer) if outer == "0" => continue,
                        Some(outer) => nodes.get(outer).cloned(),
                        None => Some(format!("{path}{ident}.v")),
                    };
                    let Some(place) = place else { continue };
                    found.nodes.insert(format!("{prefix}{node}"), place.clone());
                    own.insert(node.clone(), place);
                }
                self.walk(&env, inner, (&prefix, &path), &own, found)?;
            }
            found.elements.insert(name, own);
        }
        Ok(())
    }

    /// The voltage that `.ic` gives a node, named by its variable.
    fn condition(&self, variable: &str, found: &Found) -> Parsed<f64> {
        for own in self.deck.conditions.iter().rev().filter(|own| own.held) {
            if found.nodes.get(&own.node).is_some_and(|other| other == variable) {
                let env = Env::new(self.deck, 0, None, BTreeMap::new(), self.effort);
                return env.number(&own.value);
            }
        }
        Ok(0.0)
    }
}

/// Whether a definition is right for another use. If it is, the values that it
/// depends on cannot change later.
fn fits(definition: &Definition, env: &Env) -> bool {
    let same = definition.decisions.iter().all(|(tree, decision)| match env.number(tree) {
        Ok(value) => match decision {
            Decision::Value(bits) => value.to_bits() == *bits,
            Decision::Zero(zero) => (value == 0.0) == *zero,
        },
        Err(_) => false,
    });
    let known = |own: &Assignment| env.lookup(&own.name, &own.origin).is_ok();
    let same = same
        && definition.required.iter().all(|name| env.given.contains_key(name))
        && env.scope().formals.iter().all(known)
        && definition
            .needs
            .iter()
            .all(|((scope, name), _)| env.at(*scope).lookup(name, &env.scope().origin).is_ok())
        && definition.pieces.iter().all(|piece| {
            let Some((inner, given)) = &piece.sub else { return true };
            let env = Env::new(env.deck, inner.scope, Some(env), given.clone(), env.effort);
            fits(inner, &env)
        });
    if same {
        for (tree, decision) in &definition.decisions {
            if *decision != Decision::Zero(false) {
                env.fix(tree);
            }
        }
    }
    same
}

/// The group of some inductors. Groups that are now coupled become one.
fn join<'g>(groups: &'g mut Vec<Group>, names: &[String], origin: &Origin) -> &'g mut Group {
    let (members, factors) = (Vec::new(), BTreeMap::new());
    let mut joined = Group { members, factors, perfect: false, origin: origin.clone() };
    let touched = |group: &Group| group.members.iter().any(|own| names.contains(own));
    let (old, rest): (Vec<Group>, Vec<Group>) = groups.drain(..).partition(touched);
    *groups = rest;
    for group in old {
        if joined.members.is_empty() {
            (joined.members, joined.factors) = (group.members, group.factors);
            continue;
        }
        let shift = joined.members.len();
        joined.members.extend(group.members);
        let moved = group.factors.into_iter();
        joined.factors.extend(moved.map(|((a, b), tree)| ((a + shift, b + shift), tree)));
    }
    for name in names {
        if !joined.members.contains(name) {
            joined.members.push(name.clone());
        }
    }
    groups.push(joined);
    let last = groups.len() - 1;
    &mut groups[last]
}

/// Checks that coupled inductors can exist: whatever the currents are, the
/// energy in them cannot be negative.
fn check_couplings(
    env: &Env,
    group: &mut Group,
    decisions: &mut Vec<(Tree, Decision)>,
) -> Parsed<()> {
    let count = group.members.len();
    if count > WINDINGS {
        let text = format!("more than {WINDINGS} inductors are coupled with each other");
        return Err(Diagnostic::error("too-large", text).at(&group.origin, "here"));
    }
    let mut matrix = vec![vec![0.0; count]; count];
    let mut perfect = group.factors.len() == count * (count - 1) / 2;
    for ((a, b), tree) in &group.factors {
        let value = env.number(tree)?;
        env.fix(tree);
        decisions.push((tree.clone(), Decision::Value(value.to_bits())));
        if value.abs() > 1.0 {
            let error = Diagnostic::error("invalid-value", "a coupling must be from -1 to 1");
            return Err(error.at(tree.origin(), format!("is {value}")));
        }
        perfect &= value.to_bits() == 1.0_f64.to_bits();
        (matrix[*a][*b], matrix[*b][*a]) = (value, value);
    }
    group.perfect = perfect;
    if perfect {
        return Ok(());
    }
    // Cholesky's decomposition exists only for positive definite matrices.
    let mut root = vec![vec![0.0; count]; count];
    for a in 0..count {
        for b in 0..=a {
            let done: f64 = (0..b).map(|k| root[a][k] * root[b][k]).sum();
            if a == b {
                let rest: f64 = 1.0 - done;
                if rest <= 1e-12 {
                    let text = "these inductors cannot be coupled this way";
                    return Err(Diagnostic::error("invalid-value", text)
                        .at(&group.origin, "coupled here")
                        .help("only if all pairs have the coupling 1 can one of them be 1"));
                }
                root[a][a] = rest.sqrt();
            } else {
                root[a][b] = (matrix[a][b] - done) / root[b][b];
            }
        }
    }
    Ok(())
}

/// Computes with expressions of a component that is being built.
struct Symbols<'s, 'a> {
    c: ComponentBuilder<'s>,
    library: &'s Library,
    /// What the domain calls the current.
    current: &'s str,
    env: &'s Env<'a>,
    /// The definition that names have their meaning in, if it is another one.
    place: Option<usize>,
    /// Whether the present expression describes how the circuit behaves, and not
    /// a parameter.
    behaves: bool,
    idents: Idents,
    idents_of: &'s BTreeMap<String, String>,
    /// Parameters of the component that exist already, with their names.
    values: BTreeMap<Need, (String, Expr)>,
    needs: Vec<(Need, String)>,
    /// Parameters that have no default, because it cannot be computed.
    required: Vec<String>,
    /// Decisions about points of tables.
    fixed: Vec<(Tree, Decision)>,
    nodes: BTreeMap<String, NodeRef>,
    children: BTreeMap<String, (ChildId, ComponentId)>,
    pieces: &'s [Piece],
    rates: usize,
}

impl Symbols<'_, '_> {
    /// Adds nodes, children, connections and values.
    fn fill(
        &mut self,
        draft: &Draft,
        electrical: DomainId,
        deck: &Deck,
        wanted: &Wanted,
    ) -> Parsed<()> {
        let env = self.env;
        // Pins come first, in their order, so that others can count on it.
        let scope = env.scope();
        let pins: Vec<&String> =
            scope.pins.iter().map(|(pin, _)| pin).chain(&draft.globals).collect();
        let others = draft.nodes.keys().filter(|name| !pins.contains(name));
        for name in pins.iter().copied().chain(others) {
            let node = self.c.node(&draft.nodes[name], electrical)?;
            self.nodes.insert(name.clone(), node);
        }
        // One node for everything that is connected to node 0.
        let used = |piece: &Piece| piece.nodes.iter().any(|node| node == "0");
        let mut reference = None;
        if draft.pieces.iter().any(used) {
            let node = self.c.node(&self.idents.make(GROUND), electrical)?;
            self.c.connect_reference(node);
            reference = Some(node);
        }
        for (piece, (_, id)) in draft.pieces.iter().zip(&draft.plans) {
            self.c.locate(&self.library.component(*id).origin);
            let child = self.c.child(&piece.ident, *id)?;
            self.children.insert(piece.name.clone(), (child, *id));
            let scope = piece.sub.as_ref().map(|(inner, _)| inner);
            for (k, node) in piece.nodes.iter().enumerate() {
                let port = match scope {
                    Some(inner) => {
                        let pin = &deck.scopes[inner.scope].pins[k].0;
                        self.c.port(child, &inner.nodes[pin])?
                    }
                    None => {
                        self.c.port(child, draft.plans[self.children.len() - 1].0.nodes[k].0)?
                    }
                };
                if let Some(own) = self.nodes.get(node).copied().or(reference) {
                    self.c.connect(own, port)?;
                }
            }
            for name in scope.iter().flat_map(|inner| &inner.globals) {
                let port = self.c.port(child, scope.map_or("", |inner| &inner.nodes[name]))?;
                if let Some(own) = self.nodes.get(name) {
                    self.c.connect(*own, port)?;
                }
            }
        }
        for (piece, (plan, _)) in draft.pieces.iter().zip(&draft.plans) {
            self.values_of(piece, plan)?;
        }
        for group in &draft.groups {
            self.couple(group, &draft.inductances)?;
        }
        // Parameters that nothing uses can still be wanted by the user.
        let at = scope.origin.clone();
        for own in scope.formals.iter().chain(&scope.parameters) {
            self.name(&own.name, &own.origin)?;
        }
        if wanted.alone && env.chain().count() == 2 {
            self.name("temper", &at)?;
        }
        let used =
            |pin: &str| draft.pieces.iter().any(|piece| piece.nodes.iter().any(|n| n == pin));
        for pin in pins {
            if !used(pin) {
                self.leak(pin, &at)?;
            }
        }
        self.c.locate(&at);
        if env.caller.is_none() {
            self.hold(deck, wanted.hold)?;
        }
        Ok(())
    }

    fn leak(&mut self, pin: &str, origin: &Origin) -> Parsed<()> {
        // The conductance that SPICE programs add too.
        let ident = self.idents.make("leak");
        let i = self.c.branch(&ident, self.current, self.nodes[pin], None)?;
        let across = Expr::new(ExprKind::Across(self.nodes[pin], 0), origin.clone());
        let leak = product(&quantity(1e-12, "S", origin), &across, origin);
        self.c.equation(&i, leak)
    }

    /// Sources that hold voltages, through a resistance far below any other.
    fn hold(&mut self, deck: &Deck, which: Hold) -> Parsed<()> {
        let mut held: BTreeMap<&str, &Tree> = BTreeMap::new();
        for own in deck.conditions.iter().filter(|own| !own.held && which.guesses) {
            // Inside of subcircuits, a guess is only the first value.
            if self.nodes.contains_key(&own.node) {
                held.insert(&own.node, &own.value);
            }
        }
        for own in deck.conditions.iter().filter(|own| own.held && which.conditions) {
            held.insert(&own.node, &own.value);
        }
        for (name, tree) in held {
            let at = tree.origin();
            let Some(node) = self.nodes.get(name).copied() else {
                if name == "0" {
                    continue;
                }
                let text = format!("the circuit itself has no node `{name}`");
                return Err(Diagnostic::error("unknown-name", text)
                    .at(at, "cannot be held")
                    .help("only `uic` can use nodes inside subcircuits"));
            };
            let ident = self.idents.make(&format!("hold_{name}"));
            let i = self.c.branch(&ident, self.current, node, None)?;
            let value = self.with_unit(tree, "V")?;
            let voltage = Expr::new(ExprKind::Across(node, 0), at.clone());
            let above = binary(BinaryOp::Subtract, voltage, value, at);
            self.c.equation(&i, product(&quantity(1e6, "S", at), &above, at))?;
        }
        Ok(())
    }

    fn with_unit(&mut self, tree: &Tree, unit: &str) -> Parsed<Expr> {
        let at = tree.origin();
        let value = evaluate(tree, self)?;
        Ok(match value {
            Value::Number(value) => quantity(value, unit, at),
            value if unit == "1" => value.expr(at),
            value => product(&value.expr(at), &quantity(1.0, unit, at), at),
        })
    }

    fn values_of(&mut self, piece: &Piece, plan: &Plan) -> Parsed<()> {
        let (child, id) = self.children[&piece.name];
        let at = self.library.component(id).origin.clone();
        self.c.locate(&at);
        for (name, tree, unit) in &plan.sets {
            let value = self.with_unit(tree, unit)?;
            self.c.set(child, name, value)?;
        }
        for (name, tree, unit) in &plan.supplies {
            let before = self.behave(true);
            let value = self.with_unit(tree, unit);
            self.behave(before);
            let value = value?;
            let input = self.member(child, id, name, &at)?;
            self.c.supply(&input, value)?;
        }
        let Some((inner, given)) = &piece.sub else { return Ok(()) };
        for (name, tree) in given {
            let value = self.with_unit(tree, "1")?;
            self.c.set(child, &inner.parameters[name], value)?;
        }
        for ((scope, name), ident) in &inner.needs {
            let place = scope.filter(|scope| *scope != self.env.scope);
            let before = std::mem::replace(&mut self.place, place);
            let value = self.name(name, &at);
            self.place = before;
            self.c.set(child, ident, value?.expr(&at))?;
        }
        Ok(())
    }

    /// A variable of a child.
    fn member(&self, child: ChildId, id: ComponentId, name: &str, at: &Origin) -> Parsed<Expr> {
        let variables = &self.library.component(id).variables;
        let Some(index) = variables.iter().position(|own| own.name == name) else {
            let text = "this has no single current";
            return Err(Diagnostic::error("unknown-name", text).at(at, "used here"));
        };
        let index = VariableId::from_index(u32::try_from(index).unwrap_or(u32::MAX));
        let own = Expr::new(ExprKind::Variable(index), at.clone());
        Ok(Expr::new(ExprKind::Member(child, own), at.clone()))
    }

    /// Adds what inductors do to each other.
    fn couple(&mut self, group: &Group, inductances: &BTreeMap<String, Tree>) -> Parsed<()> {
        let at = &group.origin;
        self.c.locate(at);
        let mut currents = Vec::new();
        for name in &group.members {
            let (child, id) = self.children[name];
            let current = self.member(child, id, "i", at)?;
            currents.push((self.member(child, id, "coupled", at)?, current));
        }
        let unit = |value: f64, unit: &str| quantity(value, unit, at);
        if group.perfect {
            // The flux in the core, times a number that is the same for all.
            let ident = self.idents.make("flux");
            let flux = self.c.variable(&ident, "V*s")?;
            self.c.initial(&flux, unit(0.0, "V*s"), Priority::None)?;
            let mut sum = unit(0.0, "V*s");
            let mut roots = Vec::new();
            for (name, (_, current)) in group.members.iter().zip(&currents) {
                let root = self.formula("sqrt(l)", &[("l", &inductances[name])], at)?;
                let part = product(&root, current, at);
                let part = product(&part, &unit(1.0, "H"), at);
                sum = binary(BinaryOp::Add, sum, part, at);
                roots.push(root);
            }
            self.c.equation(&flux, sum)?;
            for (root, (coupled, _)) in roots.iter().zip(&currents) {
                let rate = Expr::new(ExprKind::Derivative(flux.clone()), at.clone());
                self.c.supply(coupled, product(root, &rate, at))?;
            }
            return Ok(());
        }
        let mut sums = vec![unit(0.0, "V"); currents.len()];
        for ((a, b), factor) in &group.factors {
            let (first, second) = (&group.members[*a], &group.members[*b]);
            let names = [("k", factor), ("a", &inductances[first]), ("b", &inductances[second])];
            let mutual = self.formula("k*sqrt(a*b)", &names, at)?;
            let mutual = product(&mutual, &unit(1.0, "H"), at);
            for (own, other) in [(*a, *b), (*b, *a)] {
                let rate = Expr::new(ExprKind::Derivative(currents[other].1.clone()), at.clone());
                let part = product(&mutual, &rate, at);
                sums[own] = binary(BinaryOp::Add, sums[own].clone(), part, at);
            }
        }
        for ((coupled, _), sum) in currents.iter().zip(sums) {
            self.c.supply(coupled, sum)?;
        }
        Ok(())
    }

    /// Makes the parameters that the default of another one needs, those first
    /// that need no others. A long row of them would otherwise be nested deeply.
    fn make_parts(&mut self, own: &Assignment) -> Parsed<()> {
        let named = |tree: &Tree| {
            let (mut names, mut trees) = (Vec::new(), vec![tree]);
            while let Some(tree) = trees.pop() {
                match tree.node() {
                    Node::Name(name) => names.push(name.clone()),
                    // The names in it belong to other definitions.
                    Node::In(..) => {}
                    _ => trees.extend(tree.parts()),
                }
            }
            names
        };
        let mut seen = BTreeSet::from([own.name.clone()]);
        let begin = |own: &Assignment| named(&own.value).into_iter().map(|name| (name, false));
        let mut pending: Vec<(String, bool)> = begin(own).collect();
        while let Some((name, ready)) = pending.pop() {
            let Some(own) = self.env.own(&name) else { continue };
            if ready {
                self.name(&name, &own.origin)?;
            } else if !self.values.contains_key(&(None, name.clone()))
                && self.env.lookup(&name, &own.origin).is_ok()
                && seen.insert(name.clone())
            {
                pending.push((name, true));
                pending.extend(begin(own));
            }
        }
        Ok(())
    }

    fn formula(&mut self, text: &str, names: &[(&str, &Tree)], at: &Origin) -> Parsed<Expr> {
        let tree = crate::expression::formula(text, names, at)?;
        self.with_unit(&tree, "1")
    }

    /// Follows a name such as `x1.x2.r3` into the definitions of subcircuits.
    /// `find` looks for the last part.
    fn inside(
        &self,
        path: &str,
        at: &Origin,
        find: &dyn Fn(&Definition, &str) -> Option<ExprKind>,
    ) -> Option<Expr> {
        let (mut pieces, mut rest) = (self.pieces, path);
        let mut way: Vec<ChildId> = Vec::new();
        while let Some((first, after)) = rest.split_once('.') {
            let index = pieces.iter().position(|piece| piece.name == first)?;
            way.push(ChildId::from_index(u32::try_from(index).ok()?));
            let (inner, _) = pieces[index].sub.as_ref()?;
            if let Some(kind) = find(inner, after) {
                let found = Expr::new(kind, at.clone());
                let wrap = |inner, child| Expr::new(ExprKind::Member(child, inner), at.clone());
                return Some(way.into_iter().rev().fold(found, wrap));
            }
            (pieces, rest) = (&inner.pieces, after);
        }
        None
    }

    fn across(&self, name: &str, at: &Origin) -> Parsed<Expr> {
        let name = ground(name);
        if name == "0" {
            return Ok(quantity(0.0, "V", at));
        }
        if let Some(node) = self.nodes.get(&name) {
            return Ok(Expr::new(ExprKind::Across(*node, 0), at.clone()));
        }
        let find = |inner: &Definition, name: &str| {
            let ident = inner.nodes.get(name)?;
            let nodes = &self.library.component(inner.id).nodes;
            let index = nodes.iter().position(|node| node.name == *ident)?;
            let node = NodeId::from_index(u32::try_from(index).ok()?);
            Some(ExprKind::Across(NodeRef { node, member: None }, 0))
        };
        self.inside(&name, at, &find).ok_or_else(|| {
            let text = format!("there is no node `{name}`");
            Diagnostic::error("unknown-name", text)
                .at(at, "used here")
                .help("an element has to be connected to it")
        })
    }
}

/// The name of the node of each definition that is connected to node 0.
const GROUND: &str = "gnd";

/// The names of the variables that all definitions of elements have.
const CURRENT: &str = "i";

impl Names for Symbols<'_, '_> {
    fn behaves(&self) -> bool {
        self.behaves
    }

    fn behave(&mut self, behaves: bool) -> bool {
        std::mem::replace(&mut self.behaves, behaves)
    }

    fn name(&mut self, name: &str, at: &Origin) -> Parsed<Value> {
        let user = self.env.at(self.place);
        let (name, defined) = user.meaning(name);
        if !defined {
            if name == "time" {
                let time = Expr::new(ExprKind::Time, at.clone());
                return Ok(Value::Expr(binary(BinaryOp::Divide, time, quantity(1.0, "s", at), at)));
            }
            if name == "hertz" {
                let text = "sources that depend on the frequency are not supported";
                return Err(Diagnostic::error("unsupported", text).at(at, "used here"));
            }
            if let Some(value) = constant(name) {
                return Ok(Value::Number(value));
            }
        }
        // The temperature is the same for all definitions around this one.
        let everywhere = name == "temper" && self.env.own(name).is_none();
        let (place, user) =
            if everywhere { (None, self.env) } else { (self.place, self.env.at(self.place)) };
        let key: Need = (place, name.to_owned());
        if let Some((_, value)) = self.values.get(&key) {
            return Ok(Value::Expr(value.clone()));
        }
        // This also finds values that are missing or depend on themselves.
        let value = user.lookup(name, at)?;
        let own = if place.is_none() { self.env.own(name) } else { None };
        if let Some(own) = own {
            self.make_parts(own)?;
        }
        let parameter;
        let ident;
        if let Some(own) = own {
            ident = self.idents_of[name].clone();
            // Other uses may need the default even if this one does not.
            let unknown = self.env.given.contains_key(name) && user.number(&own.value).is_err();
            let before = self.behave(false);
            let default = if unknown { None } else { Some(evaluate(&own.value, self)) };
            self.behave(before);
            let default = default.transpose()?;
            self.c.locate(&own.origin);
            parameter = if let Some(default) = default {
                self.c.derived_parameter(&ident, "1", default.expr(&own.origin))?
            } else {
                self.required.push(name.to_owned());
                self.c.required_parameter(&ident, "1")?
            };
        } else {
            let outside = self.idents_of.get(name).filter(|_| place.is_none());
            ident = outside.cloned().unwrap_or_else(|| self.idents.make(name));
            self.c.locate(at);
            parameter = self.c.parameter(&ident, value, "1")?;
            self.needs.push((key.clone(), ident.clone()));
        }
        self.values.insert(key, (ident, parameter.clone()));
        Ok(Value::Expr(parameter))
    }

    fn function(&self, name: &str) -> Option<Function> {
        self.env.at(self.place).find_function(name)
    }

    fn voltage(&mut self, node: &str, other: Option<&str>, at: &Origin) -> Parsed<Value> {
        let mut value = self.across(node, at)?;
        if let Some(other) = other {
            value = binary(BinaryOp::Subtract, value, self.across(other, at)?, at);
        }
        Ok(Value::Expr(binary(BinaryOp::Divide, value, quantity(1.0, "V", at), at)))
    }

    fn current(&mut self, element: &str, at: &Origin) -> Parsed<Value> {
        let current = if let Some((child, id)) = self.children.get(element) {
            self.member(*child, *id, CURRENT, at)?
        } else {
            let find = |inner: &Definition, name: &str| {
                let piece = inner.pieces.iter().find(|piece| piece.name == name)?;
                let index = inner.pieces.iter().position(|own| own.name == name)?;
                if piece.sub.is_some() {
                    return None;
                }
                let child = ChildId::from_index(u32::try_from(index).ok()?);
                let id = self.library.component(inner.id).children[index].component;
                self.member(child, id, CURRENT, at).ok().map(|own| own.kind().clone())
            };
            self.inside(element, at, &find).ok_or_else(|| {
                let text = format!("there is no element `{element}`");
                Diagnostic::error("unknown-name", text).at(at, "used here")
            })?
        };
        Ok(Value::Expr(binary(BinaryOp::Divide, current, quantity(1.0, "A", at), at)))
    }

    fn derivative(&mut self, value: Value, at: &Origin) -> Parsed<Value> {
        if matches!(value, Value::Number(_)) {
            return Ok(Value::Number(0.0));
        }
        let ident = self.idents.make(&format!("rate{}", self.rates));
        self.rates += 1;
        self.c.locate(at);
        let copy = self.c.variable(&ident, "1")?;
        self.c.equation(&copy, value.expr(at))?;
        let rate = Expr::new(ExprKind::Derivative(copy), at.clone());
        Ok(Value::Expr(product(&rate, &quantity(1.0, "s", at), at)))
    }

    fn curve(&mut self, x: Value, points: &[f64], open: bool, at: &Origin) -> Parsed<Value> {
        if let Value::Number(x) = x {
            return Ok(Value::Number(along(points, open, x)));
        }
        let (xs, ys): (Vec<f64>, Vec<f64>) =
            points.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).unzip();
        let outside = if open { Extrapolation::Linear } else { Extrapolation::Nearest };
        let between = Interpolation::Linear;
        let axes: [(&[f64], &str); 1] = [(&xs, "1")];
        let units = &self.library.units;
        let table = Table::gridded(units, &axes, (&ys, "1"), between, outside, at)?;
        Ok(Value::Expr(Expr::new(ExprKind::Lookup(table, vec![x.expr(at)]), at.clone())))
    }

    fn fixed(&mut self, tree: &Tree) -> Parsed<f64> {
        let env = self.env.at(self.place);
        let value = env.number(tree)?;
        env.fix(tree);
        let own = self.place.map_or_else(
            || tree.clone(),
            |scope| Tree::new(Node::In(scope, tree.clone()), tree.origin().clone()),
        );
        self.fixed.push((own, Decision::Value(value.to_bits())));
        Ok(value)
    }

    fn effort(&self) -> &Effort {
        self.env.effort
    }

    fn within(&mut self, scope: Option<usize>) -> Option<usize> {
        let scope = scope.filter(|scope| *scope != self.env.scope);
        std::mem::replace(&mut self.place, scope)
    }
}

fn product(a: &Expr, b: &Expr, at: &Origin) -> Expr {
    Expr::new(ExprKind::Product(a.clone(), b.clone()), at.clone())
}
