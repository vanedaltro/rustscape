//! Declarations.

use std::collections::HashMap;

use rustscape_digital::{
    Declared, MAX_WIDTH, NetKind, Resolution, ScopeKind, Strength, Value, to_real,
};

use super::select::Thing;
use super::{
    Constant, Direction, Elaborator, Limits, Named, Net, Shape, Symbol, Type, Variable, Work,
    elements,
};
use crate::preprocess::ImplicitNets;
use crate::report::Outcome;
use crate::syntax::{Kind, Leaf, Node, Place};

/// A declaration and one of its names.
type Declaration<'t> = (Node<'t>, Node<'t>);

/// Names of a module with several declarations.
#[derive(Default)]
pub(super) struct Declarations<'t> {
    ports: HashMap<&'t str, Declaration<'t>>,
    others: HashMap<&'t str, Declaration<'t>>,
}

/// The kind of net for a word of the language.
pub(super) fn net_kind(word: &str) -> Option<NetKind> {
    Some(match word {
        "wire" | "tri" => NetKind::Wire,
        "uwire" => NetKind::Single,
        "wand" | "triand" => NetKind::And,
        "wor" | "trior" => NetKind::Or,
        "tri0" => NetKind::Pulldown,
        "tri1" => NetKind::Pullup,
        "supply0" => NetKind::Supply0,
        "supply1" => NetKind::Supply1,
        "trireg" => NetKind::Charge(Strength::Medium),
        _ => return None,
    })
}

fn variable_type(node: Node<'_>) -> Option<Declared> {
    node.leaves().find_map(|leaf| match leaf.raw() {
        "reg" => Some(Declared::Register),
        "integer" => Some(Declared::Integer),
        "time" => Some(Declared::Time),
        "real" => Some(Declared::Real),
        "realtime" => Some(Declared::RealTime),
        _ => None,
    })
}

pub(super) fn direction(node: Node<'_>) -> Direction {
    match () {
        () if node.has("input") => Direction::Input,
        () if node.has("output") => Direction::Output,
        () => Direction::Both,
    }
}

/// Whether a declaration of nets has only a discipline.
fn names_discipline(node: Node<'_>) -> bool {
    node.kind() == Kind::NetDeclaration
        && node.child(Kind::TypeName).is_some()
        && !node.leaves().any(|leaf| leaf.is("wreal") || net_kind(leaf.raw()).is_some())
}

impl<'t> Declarations<'t> {
    /// Finds the declarations directly below some nodes.
    pub fn new(nodes: &[Node<'t>]) -> Self {
        let mut result = Self::default();
        for node in nodes {
            let list = match node.kind() {
                Kind::PortDeclaration => &mut result.ports,
                Kind::NetDeclaration | Kind::VariableDeclaration => &mut result.others,
                _ => continue,
            };
            for declarator in node.all(Kind::Declarator) {
                let Some(name) = declarator.name() else { continue };
                let known = list.entry(name.text()).or_insert((*node, declarator));
                if names_discipline(known.0) {
                    // The one that says what it is matters more.
                    *known = (*node, declarator);
                }
            }
        }
        result
    }
}

impl<'t> Elaborator<'_, 't> {
    /// Gives a name a meaning in a scope.
    pub(super) fn declare(&mut self, scope: usize, name: Leaf<'t>, symbol: Symbol<'t>) -> Outcome {
        let text = name.text();
        if let Some((_, first)) = self.scopes[scope].names.get(text) {
            let first = *first;
            if self.quiet {
                return Err(crate::report::Reported);
            }
            return Err(self.session.duplicate(name.place(), text, first));
        }
        self.scopes[scope].names.insert(text, (symbol, name.place()));
        Ok(())
    }

    /// `[first:last]`
    pub(super) fn limits(&mut self, scope: usize, node: Node<'t>) -> Outcome<Limits> {
        let mut parts = node.expressions();
        match (parts.next(), parts.next()) {
            (Some(first), Some(last)) => Ok((self.whole(scope, first)?, self.whole(scope, last)?)),
            _ => Err(self.error(node.place(), "unexpected", "expected two limits")),
        }
    }

    /// The type that a declaration gives to its names.
    pub(super) fn shape(
        &mut self,
        scope: usize,
        node: Node<'t>,
        declared: Declared,
    ) -> Outcome<Shape> {
        let signed = node.has("signed");
        let Some(dimension) = node.child(Kind::Dimension) else {
            let (width, signed) = match declared {
                Declared::Integer => (32, true),
                Declared::Time => (64, signed),
                Declared::Real | Declared::RealTime | Declared::RealNet => (1, true),
                _ => (1, signed),
            };
            let range = match declared {
                Declared::Integer => Some((31, 0)),
                Declared::Time => Some((63, 0)),
                _ => None,
            };
            return Ok(Shape { declared, signed, range, width });
        };
        if !matches!(declared, Declared::Net(_) | Declared::Register) {
            let message = "only `reg` and nets can have a range before their name";
            return Err(self.error(dimension.place(), "misplaced", message));
        }
        let range = self.limits(scope, dimension)?;
        let width = u32::try_from(range.0.abs_diff(range.1)).unwrap_or(u32::MAX);
        let width = width.saturating_add(1);
        if width > MAX_WIDTH {
            let message = format!("a vector can have up to {MAX_WIDTH} bits");
            return Err(self.error(dimension.place(), "too-large", message));
        }
        Ok(Shape { declared, signed, range: Some(range), width })
    }

    /// The declarations of a module, a generated block, a routine or a named
    /// block. Those of a routine are all variables.
    pub(super) fn declarations(&mut self, scope: usize, nodes: &[Node<'t>]) {
        let known = Declarations::new(nodes);
        let mut resolution = None;
        // `logic q; reg q;` declares a variable, which then has a discipline.
        let (later, first): (Vec<Node<'t>>, Vec<Node<'t>>) = nodes.iter().partition(|node| {
            let other = |one: Node<'t>| {
                let own = one.name().and_then(|name| known.others.get(name.text()));
                own.is_some_and(|(own, _)| own.place() != node.place())
            };
            names_discipline(**node) && node.all(Kind::Declarator).any(other)
        });
        for node in first.iter().chain(&later) {
            if node.kind() == Kind::Attributes {
                resolution = self.resolution(*node).or(resolution);
                continue;
            }
            if let Some(resolution) = resolution.take()
                && node.kind() == Kind::NetDeclaration
            {
                let _ = self.net_declaration(scope, *node, &known);
                self.set_resolution(scope, *node, resolution);
                continue;
            }
            if self.mixed.is_some() && self.analog_declaration(scope, *node) {
                continue;
            }
            match node.kind() {
                Kind::PortDeclaration => {
                    for declarator in node.all(Kind::Declarator) {
                        let _ = self.port(scope, *node, declarator, &known);
                    }
                }
                Kind::NetDeclaration => {
                    let _ = self.net_declaration(scope, *node, &known);
                }
                Kind::VariableDeclaration => {
                    let _ = self.variable_declaration(scope, *node, &known);
                }
                Kind::EventDeclaration => {
                    let shape =
                        Shape { declared: Declared::Event, signed: false, range: None, width: 1 };
                    for declarator in node.all(Kind::Declarator) {
                        if self.owned(scope, *node, declarator) {
                            continue;
                        }
                        if let Some(dimension) = declarator.child(Kind::Dimension) {
                            self.refuse(dimension.place(), "arrays of events", "9.7.3");
                            continue;
                        }
                        let _ = self.variable(scope, declarator, shape, None);
                    }
                }
                Kind::GenvarDeclaration => {
                    for name in node.all(Kind::Declarator).filter_map(Node::name) {
                        let _ = self.declare(scope, name, Symbol::Genvar);
                    }
                }
                _ => {}
            }
        }
    }

    /// What the drivers of a net with a real number make together, from the
    /// attribute `resolution`.
    fn resolution(&self, node: Node<'t>) -> Option<Resolution> {
        self.mixed.as_ref()?;
        let named = |own: &Node<'t>| own.leaves().next().is_some_and(|leaf| leaf.is("resolution"));
        let own = node.all(Kind::Attribute).find(named)?;
        let value = own.expressions().next()?;
        Some(match value.text().trim_matches('"') {
            "sum" => Resolution::Sum,
            "average" => Resolution::Average,
            "min" => Resolution::Minimum,
            "max" => Resolution::Maximum,
            "single" => Resolution::Single,
            _ => {
                let message = "there is no such resolution";
                let help = "it is `sum`, `average`, `min`, `max` or `single`";
                self.error_help(value.place(), "invalid-value", message, help);
                return None;
            }
        })
    }

    fn set_resolution(&mut self, scope: usize, node: Node<'t>, resolution: Resolution) {
        for name in node.all(Kind::Declarator).filter_map(Node::name) {
            let Some((Symbol::Net(net), _)) = self.scopes[scope].names.get(name.text()) else {
                continue;
            };
            let own = &self.nets[*net];
            if !own.shape.is_real() {
                let message = "only a net with a real number has a resolution";
                self.error(name.place(), "misplaced", message);
                continue;
            }
            let count = u32::try_from(elements(&own.dimensions).unwrap_or(1)).unwrap_or(1);
            let first = own.first;
            self.reals.extend((first..first + count).map(|bit| (bit, resolution)));
        }
    }

    /// A port, whose type another declaration may complete.
    fn port(
        &mut self,
        scope: usize,
        node: Node<'t>,
        declarator: Node<'t>,
        known: &Declarations<'t>,
    ) -> Outcome {
        let Some(name) = declarator.name() else { return Ok(()) };
        self.only_digital(node)?;
        let other = known.others.get(name.text()).copied();
        if other.is_some_and(|(_, other)| other.child(Kind::Dimension).is_some())
            || declarator.child(Kind::Dimension).is_some()
        {
            return Err(self.error(name.place(), "misplaced", "a port cannot be an array"));
        }
        let direction = direction(node);
        let routine = matches!(self.scopes[scope].kind, ScopeKind::Task | ScopeKind::Function);
        let other_node = other.map(|(node, _)| node);
        let variable = variable_type(node).or(other_node
            .filter(|node| node.kind() == Kind::VariableDeclaration)
            .and_then(variable_type));
        let net = |node: Node<'t>| node.leaves().find_map(|leaf| net_kind(leaf.raw()));
        let real = node.has("wreal") || other_node.is_some_and(|other| other.has("wreal"));
        let declared = match variable {
            Some(declared) => declared,
            None if real => Declared::RealNet,
            None if routine => Declared::Register,
            None => {
                let kind = net(node).or(other_node.and_then(net));
                Declared::Net(kind.unwrap_or_else(|| self.implicit_kind(node.place())))
            }
        };
        let mut shape = self.shape(scope, node, declared)?;
        if let Some(other) = other_node {
            let own = self.shape(scope, other, declared)?;
            let (one, two) =
                (node.child(Kind::Dimension).is_some(), other.child(Kind::Dimension).is_some());
            if one && two && own.range != shape.range {
                let message = format!("`{}` has two different ranges", name.text());
                return Err(self.error(name.place(), "wrong-size", message));
            }
            let signed = own.signed || shape.signed;
            shape = Shape { signed, ..if two { own } else { shape } };
        }
        if let Declared::Net(_) | Declared::RealNet = declared {
            let kind = if let Declared::Net(kind) = declared { kind } else { NetKind::Wire };
            let delay = other_node.and_then(|other| other.child(Kind::Delay));
            let net = self.net(scope, name, shape, kind, Vec::new(), delay, Some(direction))?;
            return self.set_discipline(scope, Thing::Net(net), node);
        }
        if direction != Direction::Output && !routine {
            let message = format!("the input `{}` must be a net", name.text());
            return Err(self.error(name.place(), "misplaced", message));
        }
        let variable = self.variable(scope, declarator, shape, Some(direction))?;
        self.set_discipline(scope, Thing::Variable(variable), node)?;
        if declarator.expressions().next().is_some() && !routine {
            self.work.push(Work::First(scope, variable, declarator));
        }
        Ok(())
    }

    /// Rejects what a declaration has only in Verilog-AMS.
    fn only_digital(&self, node: Node<'t>) -> Outcome {
        if self.mixed.is_some() {
            return Ok(());
        }
        if let Some(name) = node.child(Kind::TypeName) {
            let what = format!("the discipline `{}`", name.text());
            return Err(self.session.digital(name.place(), &what));
        }
        for word in ["wreal", "ground", "string"] {
            if let Some(leaf) = node.leaves().find(|leaf| leaf.is(word)) {
                return Err(self.session.digital(leaf.place(), &format!("`{word}`")));
            }
        }
        if let Some(range) = node.all(Kind::Declarator).find_map(|d| d.child(Kind::ValueRange)) {
            return Err(self.session.digital(range.place(), "a range of values"));
        }
        Ok(())
    }

    /// The kind of nets without a type.
    pub(super) fn implicit_kind(&self, place: Place) -> NetKind {
        match self.session.settings(place).implicit_nets {
            ImplicitNets::Digital(word) => net_kind(word).unwrap_or_default(),
            _ => NetKind::Wire,
        }
    }

    fn net_declaration(
        &mut self,
        scope: usize,
        node: Node<'t>,
        known: &Declarations<'t>,
    ) -> Outcome {
        self.only_digital(node)?;
        let real = node.has("wreal");
        let word = node.leaves().find_map(|leaf| net_kind(leaf.raw()));
        let mut kind = word.unwrap_or_default();
        if let (NetKind::Charge(_), Some(size)) = (kind, node.child(Kind::Strength)) {
            kind = NetKind::Charge(match () {
                () if size.has("small") => Strength::Small,
                () if size.has("large") => Strength::Large,
                () => Strength::Medium,
            });
        }
        let declared = if real { Declared::RealNet } else { Declared::Net(kind) };
        let shape = self.shape(scope, node, declared)?;
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            if self.foreign_net(scope, node, declarator)? {
                continue;
            }
            let valued = declarator.expressions().next().is_some();
            let again = known.ports.contains_key(name.text())
                || self.only_discipline(scope, node, name.text(), shape)?;
            let net = if again {
                match self.scopes[scope].names.get(name.text()) {
                    Some((Symbol::Net(net), _)) => *net,
                    Some((Symbol::Variable(variable), _)) => {
                        self.set_discipline(scope, Thing::Variable(*variable), node)?;
                        continue;
                    }
                    _ => continue,
                }
            } else {
                let dimensions = self.dimensions(scope, declarator)?;
                let delay = node.child(Kind::Delay).filter(|_| !valued);
                self.net(scope, name, shape, kind, dimensions, delay, None)?
            };
            self.set_discipline(scope, Thing::Net(net), node)?;
            // For a continuous net, this is where the search for a solution
            // begins.
            if valued && !self.is_declared_continuous(net) {
                self.work.push(Work::NetValue(scope, net, node, declarator));
            }
        }
        Ok(())
    }

    fn dimensions(&mut self, scope: usize, declarator: Node<'t>) -> Outcome<Vec<Limits>> {
        declarator.all(Kind::Dimension).map(|node| self.limits(scope, node)).collect()
    }

    #[expect(clippy::too_many_arguments, reason = "a net has that many properties")]
    pub(super) fn net(
        &mut self,
        scope: usize,
        name: Leaf<'t>,
        shape: Shape,
        kind: NetKind,
        dimensions: Vec<Limits>,
        delay: Option<Node<'t>>,
        direction: Option<Direction>,
    ) -> Outcome<usize> {
        let bits = elements(&dimensions).unwrap_or(1).saturating_mul(u64::from(shape.width));
        self.session.reserve(usize::try_from(bits).unwrap_or(usize::MAX), name.place())?;
        let number = self.nets.len();
        self.declare(scope, name, Symbol::Net(number))?;
        let first = u32::try_from(self.joined.len()).unwrap_or(u32::MAX);
        self.joined.extend((first..).take(usize::try_from(bits).unwrap_or(0)));
        self.kinds.resize(self.joined.len(), kind);
        if shape.declared == Declared::RealNet {
            let bits = first..super::emit::position(self.joined.len());
            self.reals.extend(bits.map(|bit| (bit, rustscape_digital::Resolution::default())));
        }
        self.nets.push(Net {
            name: name.text(),
            scope,
            shape,
            dimensions,
            delay,
            first,
            direction,
            aliases: None,
        });
        self.named.push(Named::Net(number));
        Ok(number)
    }

    fn variable_declaration(
        &mut self,
        scope: usize,
        node: Node<'t>,
        known: &Declarations<'t>,
    ) -> Outcome {
        self.only_digital(node)?;
        let declared = variable_type(node).unwrap_or(Declared::Register);
        let shape = self.shape(scope, node, declared)?;
        for declarator in node.all(Kind::Declarator) {
            let Some(name) = declarator.name() else { continue };
            if self.owned(scope, node, declarator) {
                continue;
            }
            let variable = if known.ports.contains_key(name.text()) {
                match self.scopes[scope].names.get(name.text()) {
                    Some((Symbol::Variable(variable), _)) => *variable,
                    _ => continue,
                }
            } else {
                self.variable(scope, declarator, shape, None)?
            };
            if let Some(value) = declarator.expressions().next() {
                let kind = self.scopes[scope].kind;
                if !matches!(kind, ScopeKind::Module | ScopeKind::Generate) {
                    let message = "only a variable of a module can have a first value";
                    self.error(value.place(), "misplaced", message);
                    continue;
                }
                self.work.push(Work::First(scope, variable, declarator));
            }
        }
        Ok(())
    }

    /// Adds a variable or an event.
    pub(super) fn variable(
        &mut self,
        scope: usize,
        declarator: Node<'t>,
        shape: Shape,
        direction: Option<Direction>,
    ) -> Outcome<usize> {
        let Some(name) = declarator.name() else { return Err(crate::report::Reported) };
        let dimensions = self.dimensions(scope, declarator)?;
        self.variable_named(scope, name, shape, dimensions, direction)
    }

    pub(super) fn variable_named(
        &mut self,
        scope: usize,
        name: Leaf<'t>,
        shape: Shape,
        dimensions: Vec<Limits>,
        direction: Option<Direction>,
    ) -> Outcome<usize> {
        let words =
            elements(&dimensions).unwrap_or(1).saturating_mul(u64::from(shape.width.div_ceil(64)));
        self.session.reserve(usize::try_from(words).unwrap_or(usize::MAX), name.place())?;
        let number = self.variables.len();
        self.declare(scope, name, Symbol::Variable(number))?;
        let slot = self.scopes[scope].routine.map(|routine| {
            let locals = &mut self.scopes[routine].locals;
            locals.push(number);
            super::emit::position(locals.len() - 1)
        });
        self.variables.push(Variable {
            name: name.text(),
            scope,
            shape,
            dimensions,
            slot,
            signal: u32::MAX,
            direction,
        });
        self.named.push(Named::Variable(number));
        Ok(number)
    }

    // --- Parameters

    /// The names of the parameters that an instance can set, in order.
    pub(super) fn parameter_names(module: Node<'t>) -> Vec<&'t str> {
        let head = module.child(Kind::ModuleParameters).into_iter().flat_map(Node::nodes);
        let own = head.chain(module.nodes()).filter(|node| node.kind() == Kind::Parameter);
        let own = own.filter(|node| !node.has("localparam"));
        own.flat_map(|node| node.all(Kind::Declarator))
            .filter_map(|declarator| declarator.name().map(Leaf::text))
            .collect()
    }

    pub(super) fn parameters(&mut self, scope: usize, nodes: &[Node<'t>]) {
        for node in nodes {
            match node.kind() {
                Kind::Parameter => {
                    for declarator in node.all(Kind::Declarator) {
                        if self.mixed.is_some() {
                            self.mixed_parameter(scope, *node, declarator);
                        } else {
                            let _ = self.parameter(scope, *node, declarator);
                        }
                    }
                }
                // The analog part gives the value to the parameter.
                Kind::AliasParameter if self.mixed.is_some() => {}
                Kind::AliasParameter => {
                    self.session.digital(node.place(), "`aliasparam`");
                }
                Kind::SpecParameter => {
                    self.refuse(node.place(), "`specparam`", "4.10.3");
                }
                Kind::Defparam => self
                    .defparams
                    .extend(node.all(Kind::DefparamAssignment).map(|one| (scope, one))),
                _ => {}
            }
        }
    }

    pub(super) fn parameter(
        &mut self,
        scope: usize,
        node: Node<'t>,
        declarator: Node<'t>,
    ) -> Outcome {
        let Some(name) = declarator.name() else { return Ok(()) };
        self.only_digital(node)?;
        if let Some(dimension) = declarator.child(Kind::Dimension) {
            return Err(self.session.digital(dimension.place(), "an array of parameters"));
        }
        let declared = variable_type(node);
        let ranged = node.child(Kind::Dimension).is_some();
        let shape = match declared {
            Some(declared) => Some(self.shape(scope, node, declared)?),
            None if ranged => Some(self.shape(scope, node, Declared::Register)?),
            None => None,
        };
        let typed = shape.map(Shape::kind);
        let path = format!("{}.{}", self.scopes[scope].path, name.text());
        let given = if node.has("localparam") {
            None
        } else {
            self.used.insert(path.clone());
            self.given.get(&path).or_else(|| self.passed.get(&path)).cloned()
        };
        let value = match (given, declarator.expressions().next()) {
            (Some(value), _) => value,
            (None, Some(value)) => {
                let own = self.kind(scope, value)?;
                // The value is calculated with at least the bits of its type.
                let wanted = match (typed, own) {
                    (Some(Type::Bits { width, .. }), Type::Bits { width: least, signed }) => {
                        Type::Bits { width: width.max(least), signed }
                    }
                    _ => own,
                };
                self.constant_as(scope, value, wanted)?
            }
            (None, None) => {
                let message = format!("the parameter `{}` has no value", name.text());
                return Err(self.error(name.place(), "unexpected", message));
            }
        };
        let mut value = convert(value, typed);
        if node.has("signed") {
            value.signed = true;
        }
        let range = shape.and_then(|shape| shape.range);
        self.declare(scope, name, Symbol::Parameter(value, range))
    }
}

/// Gives a constant the type of its parameter.
pub(super) fn convert(own: Constant, kind: Option<Type>) -> Constant {
    let Some(kind) = kind else { return own };
    let value = match (own.value, kind) {
        (Value::Bits(bits), Type::Bits { width, .. }) => {
            Value::Bits(bits.resize(width, own.signed))
        }
        (Value::Bits(bits), Type::Real) => Value::Real(to_real(&bits, own.signed)),
        (Value::Real(value), Type::Bits { width, .. }) => {
            Value::Bits(rustscape_digital::from_real(value, width))
        }
        (value @ Value::Real(_), Type::Real) => value,
    };
    Constant { value, signed: kind.is_signed() }
}
