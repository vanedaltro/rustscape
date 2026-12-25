//! Calls: functions of the language, of the simulator and of the module, and
//! the access to potentials and flows.

use std::rc::Rc;
use std::sync::Arc;

use super::expression::{
    Access, AnalogOperator as O, Argument, CallArgument, ExpressionId, ExpressionKind as K,
    MathFunction as M, NoiseFunction, Target, Variability,
};
use super::module::{
    Branch, BranchId, BranchKind, Direction, FunctionId, ModuleNode, NodeId, RemoteBranch,
    VariableId,
};
use super::name::{Location, segments, simple_name};
use super::statement::Event;
use super::system::{SystemFunction as F, SystemName, math, system};
use super::unit::{Region, SlotState, Symbol, Unit};
use super::value::{Type, Value};
use crate::report::{Outcome, Reported, closest};
use crate::syntax::{Element, Kind, Leaf, Node, Place};

/// The operators with a memory and their arguments: `r` a number, `i` a whole
/// number, `n` a tolerance or nature, `l` a list, `o` a list that can be left
/// out. After `?` arguments can be omitted.
fn operator(name: &str) -> Option<(O, &'static str)> {
    Some(match name {
        "ddt" => (O::Ddt, "r?n"),
        "idt" => (O::Idt, "r?rrn"),
        "idtmod" => (O::Idtmod, "r?rrrn"),
        "absdelay" => (O::AbsDelay, "rr?r"),
        "transition" => (O::Transition, "r?rrrr"),
        "slew" => (O::Slew, "r?rr"),
        "last_crossing" => (O::LastCrossing, "r?i"),
        "limexp" => (O::Limexp, "r"),
        "laplace_zp" => (O::LaplaceZp, "rol?n"),
        "laplace_zd" => (O::LaplaceZd, "rol?n"),
        "laplace_np" => (O::LaplaceNp, "rlo?n"),
        "laplace_nd" => (O::LaplaceNd, "rll?n"),
        "zi_zp" => (O::ZiZp, "rolr?rr"),
        "zi_zd" => (O::ZiZd, "rolr?rr"),
        "zi_np" => (O::ZiNp, "rlor?rr"),
        "zi_nd" => (O::ZiNd, "rllr?rr"),
        _ => return None,
    })
}

/// How many operands a mathematical function has.
fn operands(function: M) -> usize {
    match function {
        M::Min | M::Max | M::Pow | M::Atan2 | M::Hypot => 2,
        _ => 1,
    }
}

impl<'t> Unit<'_, 't> {
    pub fn call(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let place = node.place();
        let arguments = arguments(node);
        let Some(Element::Leaf(name)) = node.children().next() else {
            return self.named_call(node, &arguments);
        };
        if name.raw().starts_with('$') {
            return self.system_call(name, &arguments, place);
        }
        let word = name.raw();
        if let Some(function) = math(word) {
            return self.math(function, name, &arguments, place);
        }
        if let Some((operator, letters)) = operator(word) {
            self.stateful(place, word)?;
            let values = self.arguments(letters, &arguments, name, place)?;
            self.check_limits(name, &arguments, &values)?;
            return Ok(self.push(K::Operator(operator, values), Type::Real, place));
        }
        match word {
            "potential" | "flow" => {
                let access = self.access(name, &arguments, place)?;
                Ok(self.push(K::Probe(access), Type::Real, place))
            }
            "analysis" => {
                self.count_arguments(name, &arguments, 1, usize::MAX, place)?;
                let names = self.texts(&arguments)?;
                Ok(self.push(K::Analysis(names), Type::Integer, place))
            }
            "ddx" => self.derivative(name, &arguments, place),
            "ac_stim" => {
                self.only_analog(place, "`ac_stim`")?;
                let values = self.arguments("?srr", &arguments, name, place)?;
                Ok(self.push(K::Stimulus(values), Type::Real, place))
            }
            "white_noise" | "flicker_noise" => {
                self.only_analog(place, &format!("`{word}`"))?;
                let (kind, letters) = match word {
                    "white_noise" => (NoiseFunction::White, "r?s"),
                    _ => (NoiseFunction::Flicker, "rr?s"),
                };
                let values = self.arguments(letters, &arguments, name, place)?;
                self.check_limits(name, &arguments, &values)?;
                Ok(self.push(K::Noise(kind, values), Type::Real, place))
            }
            "noise_table" | "noise_table_log" => self.noise_table(name, &arguments, place),
            "absdelta" | "driver_update" => Err(self.session.digital(place, &format!("`{word}`"))),
            "cross" | "above" | "timer" => {
                let message = format!("`{word}` is an event and can only stand after `@`");
                Err(self.error(place, "misplaced", message))
            }
            _ => {
                let message = format!("`{word}` is no function");
                Err(self.error(place, "unknown-function", message))
            }
        }
    }

    fn math(
        &mut self,
        function: M,
        name: Leaf<'t>,
        arguments: &[Node<'t>],
        place: Place,
    ) -> Outcome<ExpressionId> {
        let count = operands(function);
        self.count_arguments(name, arguments, count, count, place)?;
        let mut values = Vec::new();
        for argument in arguments {
            values.push(self.condition(*argument)?);
        }
        let whole = matches!(function, M::Abs | M::Min | M::Max)
            && values.iter().all(|value| self.ty(*value) == Type::Integer);
        let ty = if whole { Type::Integer } else { Type::Real };
        for value in &mut values {
            *value = self.convert(*value, ty)?;
        }
        Ok(self.push(K::Math(function, values), ty, place))
    }

    fn count_arguments(
        &self,
        name: Leaf<'t>,
        arguments: &[Node<'t>],
        least: usize,
        most: usize,
        place: Place,
    ) -> Outcome {
        if let Some(gap) = arguments.iter().find(|argument| argument.kind() == Kind::Empty) {
            let message = format!("an argument of `{}` is missing", name.text());
            return Err(self.error(gap.place(), "wrong-arguments", message));
        }
        self.count_only(name, arguments.len(), least, most, place)
    }

    fn count_only(
        &self,
        name: Leaf<'t>,
        found: usize,
        least: usize,
        most: usize,
        place: Place,
    ) -> Outcome {
        if (least..=most).contains(&found) {
            return Ok(());
        }
        let needed = match (least, most) {
            (least, most) if least == most => format!("{least}"),
            (least, usize::MAX) => format!("at least {least}"),
            (least, most) => format!("{least} to {most}"),
        };
        let message = format!("`{}` needs {needed} arguments, but {found} are given", name.text());
        Err(self.error(place, "wrong-arguments", message))
    }

    /// Texts that are known.
    fn texts(&mut self, nodes: &[Node<'t>]) -> Outcome<Vec<Arc<str>>> {
        let mut result = Vec::new();
        for node in nodes {
            if let Value::String(text) = self.constant_as(*node, Type::String)? {
                result.push(text);
            }
        }
        Ok(result)
    }

    /// Checks that an operator with a memory runs at every point of the
    /// simulation.
    fn stateful(&self, place: Place, name: &str) -> Outcome {
        let context = self.context;
        let wrong = match context.region {
            Region::Constant => return self.only_analog(place, &format!("`{name}`")),
            Region::Analog if context.looping => "in a loop that runs during the simulation",
            Region::Analog if context.condition == Variability::Varying => {
                "under a condition that can change during the simulation"
            }
            Region::Analog => return Ok(()),
            Region::Event => "in a statement after an event",
            Region::Initial => "in `analog initial`",
            Region::Function => "within a function",
            Region::Paramset => "in a paramset",
        };
        let message = format!("`{name}` cannot be used {wrong}");
        let help = "it has a memory and must run at every point; assign its value to a variable \
            before and use the variable here";
        Err(self.error_help(place, "misplaced-operator", message, help))
    }

    /// Arguments that follow a list of letters.
    fn arguments(
        &mut self,
        letters: &str,
        nodes: &[Node<'t>],
        name: Leaf<'t>,
        place: Place,
    ) -> Outcome<Vec<Argument>> {
        let plain: Vec<char> = letters.chars().filter(|c| !"?*".contains(*c)).collect();
        let least = letters.find('?').unwrap_or(plain.len());
        let least = if letters.contains('*') { least.min(plain.len()) } else { least };
        let most = if letters.contains('*') { usize::MAX } else { plain.len() };
        self.count_only(name, nodes.len(), least, most, place)?;
        let mut result = Vec::new();
        for (index, node) in nodes.iter().enumerate() {
            let Some(letter) = plain.get(index).or(plain.last()) else { break };
            result.push(self.argument(*letter, *node, name)?);
        }
        Ok(result)
    }

    fn argument(&mut self, letter: char, node: Node<'t>, name: Leaf<'t>) -> Outcome<Argument> {
        if node.kind() == Kind::Empty {
            if matches!(letter, 'a' | 'o') {
                return Ok(Argument::Missing);
            }
            let message = format!("an argument of `{}` is missing", name.text());
            return Err(self.error(node.place(), "wrong-arguments", message));
        }
        Ok(match letter {
            'r' => Argument::Value(self.converted(node, Type::Real)?),
            'i' => Argument::Value(self.converted(node, Type::Integer)?),
            's' => Argument::Value(self.converted(node, Type::String)?),
            'l' | 'o' => Argument::List(self.number_list(node)?),
            'n' => self.tolerance(node)?,
            'e' => self.seed(node)?,
            'S' | 't' => {
                let (id, target) = self.target(node)?;
                let ty = self.module.body.variables[id.index()].ty;
                let Some(target) = target.filter(|_| letter == 't' || ty == Type::String) else {
                    let needed = if letter == 't' { "one variable" } else { "a text variable" };
                    let message = format!("`{}` needs {needed} here", name.text());
                    return Err(self.error(node.place(), "wrong-arguments", message));
                };
                Argument::Target(target)
            }
            _ => Argument::Value(self.expression(node)?),
        })
    }

    /// A tolerance: a number or the name of a nature.
    fn tolerance(&mut self, node: Node<'t>) -> Outcome<Argument> {
        if let Some(name) = simple_name(node)
            && self.lookup(name.text()).is_none()
            && let Some(nature) = self.session.natures().nature(name.text())
        {
            let abstol = self.session.natures()[nature].abstol;
            return Ok(Argument::Value(self.literal(Value::Real(abstol), node.place())));
        }
        Ok(Argument::Value(self.converted(node, Type::Real)?))
    }

    /// The seed of a random number: a variable that changes, or a value.
    fn seed(&mut self, node: Node<'t>) -> Outcome<Argument> {
        let variable = simple_name(node)
            .is_some_and(|name| matches!(self.lookup(name.text()), Some((Symbol::Variable(_), _))));
        if !variable {
            return Ok(Argument::Value(self.whole(node)?));
        }
        let (id, target) = self.target(node)?;
        let whole = self.variable_type(id) == Type::Integer;
        target.filter(|_| whole).map(Argument::Target).ok_or_else(|| {
            let message = "a seed is an integer variable or a whole number";
            self.error(node.place(), "wrong-arguments", message)
        })
    }

    fn derivative(
        &mut self,
        name: Leaf<'t>,
        arguments: &[Node<'t>],
        place: Place,
    ) -> Outcome<ExpressionId> {
        self.only_analog(place, "`ddx`")?;
        self.count_arguments(name, arguments, 2, 2, place)?;
        let value = self.converted(arguments[0], Type::Real)?;
        let access = self.access_expression(arguments[1])?;
        let branch = &self.module.branches[access.branch.index()];
        if !access.flow && (branch.name.is_some() || branch.negative.is_some()) {
            let message = "`ddx` needs the potential of one net or the flow of a branch";
            let help = "write for example `ddx(value, V(a))` or `ddx(value, I(a, b))`";
            return Err(self.error_help(arguments[1].place(), "wrong-arguments", message, help));
        }
        Ok(self.push(K::Derivative(value, access), Type::Real, place))
    }

    fn noise_table(
        &mut self,
        name: Leaf<'t>,
        arguments: &[Node<'t>],
        place: Place,
    ) -> Outcome<ExpressionId> {
        self.only_analog(place, &format!("`{}`", name.raw()))?;
        self.count_arguments(name, arguments, 1, 2, place)?;
        let table = self.table_source(arguments[0])?;
        if let Argument::List(values) = &table
            && values.len() % 2 == 1
        {
            let message = "a table needs pairs of a frequency and a power";
            return Err(self.error(arguments[0].place(), "wrong-size", message));
        }
        let mut result = vec![table];
        if let Some(label) = arguments.get(1) {
            result.push(Argument::Value(self.converted(*label, Type::String)?));
        }
        let kind = match name.raw() {
            "noise_table" => NoiseFunction::Table,
            _ => NoiseFunction::TableLog,
        };
        Ok(self.push(K::Noise(kind, result), Type::Real, place))
    }

    /// The name of a file, or a list of numbers.
    fn table_source(&mut self, node: Node<'t>) -> Outcome<Argument> {
        let indexed = node.kind() == Kind::Name
            && simple_name(node).is_none()
            && node.name().is_some_and(|name| match self.lookup(name.text()) {
                Some((Symbol::Parameter(id), _)) => {
                    !self.module.parameters[id.index()].dimensions.is_empty()
                }
                _ => false,
            });
        let list = matches!(node.kind(), Kind::Pattern | Kind::PatternReplicate);
        if list || indexed || self.whole_array(node).is_some() {
            return Ok(Argument::List(self.number_list(node)?));
        }
        Ok(Argument::Value(self.converted(node, Type::String)?))
    }

    /// A call by a name of the program: a function, or the access to a
    /// potential or flow.
    fn named_call(&mut self, node: Node<'t>, arguments: &[Node<'t>]) -> Outcome<ExpressionId> {
        let place = node.place();
        let Some(callee) = node.child(Kind::Name) else { return Err(Reported) };
        let Some(name) = simple_name(callee) else {
            let message = format!("`{}` cannot be called", callee.text());
            let help = "a function belongs to one module and is called by its simple name";
            return Err(self.error_help(place, "unknown-function", message, help));
        };
        match self.lookup(name.text()) {
            Some((Symbol::Function(id), _)) => self.function_call(id, name, arguments, place),
            Some((Symbol::Failed, _)) => Err(Reported),
            Some((Symbol::Variable(id), _)) if self.result.is_some_and(|own| own.0 == id) => {
                let message = "a function cannot call itself";
                Err(self.error(place, "recursive-function", message))
            }
            _ => {
                let access = self.access(name, arguments, place)?;
                Ok(self.push(K::Probe(access), Type::Real, place))
            }
        }
    }

    /// The access that a call stands for.
    pub fn access_expression(&mut self, node: Node<'t>) -> Outcome<Access> {
        let name = match node.children().next() {
            Some(Element::Leaf(leaf)) if node.kind() == Kind::Call => Some(leaf),
            Some(Element::Node(name)) if node.kind() == Kind::Call => simple_name(name),
            _ => None,
        };
        let name = name.filter(|name| name.is("potential") || name.is("flow") || name.is_name());
        let Some(name) = name else {
            let message = "a potential or flow such as `V(a, b)` is needed here";
            return Err(self.error(node.place(), "wrong-access", message));
        };
        if let Some((Symbol::Function(_), _)) = self.lookup(name.text()) {
            let message = format!("`{}` is a function, not a potential or flow", name.text());
            return Err(self.error(node.place(), "wrong-access", message));
        }
        self.access(name, &arguments(node), node.place())
    }

    /// `V(a, b)`, `I(branch)`, `I(<port>)` and the like.
    fn access(&mut self, name: Leaf<'t>, arguments: &[Node<'t>], place: Place) -> Outcome<Access> {
        let generic = name.is("potential") || name.is("flow");
        if !generic {
            self.access_name(name)?;
        }
        self.only_analog(place, &format!("`{}`", name.text()))?;
        self.count_arguments(name, arguments, 1, 2, place)?;
        if let [port] = arguments
            && port.kind() == Kind::PortAccess
        {
            return self.port_access(name, *port, place);
        }
        let (branch, reversed) = match arguments {
            [one] => (self.access_branch(*one)?, false),
            [first, second, ..] => {
                let (first, second) = (self.one_node(*first)?, self.one_node(*second)?);
                if first == second {
                    let message = "both ends of the branch are the same net";
                    let help = "its potential is always zero";
                    self.session.warning(place, "same-ends", message, help);
                }
                self.unnamed_branch(first, Some(second), place)?
            }
            [] => return Err(Reported),
        };
        let flow = self.is_flow(name, branch, place)?;
        Ok(Access { flow, branch, reversed })
    }

    /// Checks that a name is that of an access function.
    fn access_name(&self, name: Leaf<'t>) -> Outcome {
        let text = name.text();
        if self.lookup(text).is_some() {
            let message = format!("`{text}` is declared in the module and is no function");
            let help = "`potential(...)` and `flow(...)` always work";
            return Err(self.error_help(name.place(), "unknown-function", message, help));
        }
        let natures = self.session.natures();
        if natures.natures().iter().any(|nature| &*nature.access == text) {
            return Ok(());
        }
        if let Some(crate::mixed::Known::Routine) = self.known_name(text) {
            let message = format!("`{text}` is a function of the digital part");
            let help = "an analog block can only call an `analog function`";
            return Err(self.error_help(name.place(), "unknown-function", message, help));
        }
        let message = format!("there is no function `{text}`");
        let functions = self.scopes[0].symbols.iter();
        let functions = functions.filter(|(_, (symbol, _))| matches!(symbol, Symbol::Function(_)));
        let mut known: Vec<&str> = functions.map(|(name, _)| *name).collect();
        known.extend(natures.natures().iter().map(|nature| &*nature.access));
        let standard = natures.natures().is_empty()
            && matches!(text, "V" | "I" | "Temp" | "Pwr" | "Pos" | "F" | "Theta" | "Tau");
        Err(if standard {
            let help = "it comes from `` `include \"disciplines.vams\" ``";
            self.error_help(name.place(), "unknown-function", message, help)
        } else if let Some(near) = closest(text, known) {
            let help = format!("did you mean `{near}`?");
            self.error_help(name.place(), "unknown-function", message, help)
        } else {
            self.error(name.place(), "unknown-function", message)
        })
    }

    /// Whether an access function means the flow of a branch.
    fn is_flow(&self, name: Leaf<'t>, branch: BranchId, place: Place) -> Outcome<bool> {
        let natures = self.session.natures();
        let discipline = self.module.branches[branch.index()].discipline;
        let access = |flow| natures.bound(discipline, flow).map(|id| &*natures[id].access);
        for (flow, generic) in [(false, "potential"), (true, "flow")] {
            if name.is(generic) && access(flow).is_some() || access(flow) == Some(name.text()) {
                return Ok(flow);
            }
        }
        let discipline = &natures[discipline];
        if discipline.domain == Some(super::nature::Domain::Discrete) {
            let what = format!("a net of the discipline `{}`", discipline.name);
            return Err(self.session.digital(place, &what));
        }
        let known: Vec<String> =
            [access(false), access(true)].into_iter().flatten().map(|n| format!("`{n}`")).collect();
        let message = format!(
            "`{}` does not belong to the discipline `{}`, which has {}",
            name.text(),
            discipline.name,
            if known.is_empty() {
                "neither potential nor flow".into()
            } else {
                known.join(" and ")
            }
        );
        Err(self.error(place, "wrong-access", message))
    }

    fn port_access(&mut self, name: Leaf<'t>, port: Node<'t>, place: Place) -> Outcome<Access> {
        let Some(inner) = port.expressions().next() else { return Err(Reported) };
        let ends = self.port_ends(inner)?;
        let [(kind, node, _)] = ends.pairs[..] else {
            let message = "the port is a bus; select one of its nets with an index";
            return Err(self.error(port.place(), "index-range", message));
        };
        let branch = if let Some(branch) = self.port_branches.get(&node) {
            *branch
        } else {
            let branch = self.new_branch(kind, node, None, place)?;
            self.port_branches.insert(node, branch);
            branch
        };
        if !self.is_flow(name, branch, place)? {
            let message = "only the flow through a port can be read, not a potential";
            return Err(self.error(place, "wrong-access", message));
        }
        Ok(Access { flow: true, branch, reversed: false })
    }

    fn new_branch(
        &mut self,
        kind: BranchKind,
        positive: NodeId,
        negative: Option<NodeId>,
        place: Place,
    ) -> Outcome<BranchId> {
        let discipline = self.common_discipline(positive, negative, place)?;
        let id = BranchId::new(self.module.branches.len());
        let name = None;
        self.module.branches.push(Branch { name, kind, positive, negative, discipline, place });
        Ok(id)
    }

    /// The branch without a name between two nodes, and whether it was first
    /// used with its ends exchanged.
    fn unnamed_branch(
        &mut self,
        positive: NodeId,
        negative: Option<NodeId>,
        place: Place,
    ) -> Outcome<(BranchId, bool)> {
        if let Some(known) = self.unnamed.get(&(positive, negative)) {
            return Ok((*known, false));
        }
        if let Some(other) = negative
            && let Some(known) = self.unnamed.get(&(other, Some(positive)))
        {
            return Ok((*known, true));
        }
        let branch = self.new_branch(BranchKind::Own, positive, negative, place)?;
        self.unnamed.insert((positive, negative), branch);
        Ok((branch, false))
    }

    /// The one net that an argument names.
    fn one_node(&mut self, node: Node<'t>) -> Outcome<NodeId> {
        if node.kind() != Kind::Name {
            let message = "the name of a net is needed here";
            return Err(self.error(node.place(), "wrong-access", message));
        }
        let (nodes, bus) = self.net_nodes(node)?;
        if bus {
            let message = format!("`{}` is a bus; select one net with an index", node.text());
            return Err(self.error(node.place(), "index-range", message));
        }
        Ok(nodes[0])
    }

    /// The branch that a single argument names: a branch, a net with the
    /// reference node, or `instance.branch(a, b)`.
    fn access_branch(&mut self, node: Node<'t>) -> Outcome<BranchId> {
        if node.kind() == Kind::Call {
            return self.unnamed_elsewhere(node);
        }
        if node.kind() != Kind::Name {
            let message = "the name of a net or branch is needed here";
            return Err(self.error(node.place(), "wrong-access", message));
        }
        let found = self.resolve(node)?;
        let Symbol::Branch(ids, range) = &found.symbol else {
            let node_id = self.one_node(node)?;
            return Ok(self.unnamed_branch(node_id, None, node.place())?.0);
        };
        let inner = self.one_branch(ids, *range, &found.last)?;
        let Location::Instance(instance) = found.location else { return Ok(inner) };
        let Some(position) = self.position.clone() else { return Err(Reported) };
        let branch = position.world.unit(instance).module.branches[inner.index()].clone();
        let kind = BranchKind::Remote(instance, RemoteBranch::Named(inner));
        if let Some(known) = self.module.branches.iter().position(|other| other.kind == kind) {
            return Ok(BranchId::new(known));
        }
        let remote =
            |unit: &mut Self, node: NodeId| match position.world.unit(instance).module.nodes
                [node.index()]
            {
                ModuleNode::Net(..) => unit.remote(instance, node),
                ModuleNode::Remote(other, node) => unit.remote(other, node),
            };
        let positive = remote(self, branch.positive);
        let negative = branch.negative.map(|node| remote(self, node));
        let place = node.place();
        self.module.branches.push(Branch { kind, positive, negative, place, ..branch });
        Ok(BranchId::new(self.module.branches.len() - 1))
    }

    /// `instance.branch(a, b)`: a branch without a name of another instance.
    fn unnamed_elsewhere(&mut self, node: Node<'t>) -> Outcome<BranchId> {
        let place = node.place();
        let callee = node.child(Kind::Name);
        let (root, mut parts) = callee.map_or((false, Vec::new()), segments);
        if parts.pop().is_none_or(|last| !last.name.is("branch")) || parts.is_empty() {
            let message = "the name of a net or branch is needed here";
            return Err(self.error(place, "wrong-access", message));
        }
        let Some(position) = self.position.clone() else { return Err(Reported) };
        let instance = self.instance_named(root, &parts, place)?;
        let other = position.world.unit(instance).clone();
        let mut other = Self { session: self.session, ..other };
        other.position =
            Some(super::unit::Position { world: Rc::clone(&position.world), instance });
        other.scope = 0;
        let mut nodes = Vec::new();
        let mut port = None;
        for argument in arguments(node) {
            if argument.kind() == Kind::PortAccess {
                let Some(inner) = argument.expressions().next() else { return Err(Reported) };
                let ends = other.port_ends(inner)?;
                if let [(BranchKind::Port(index), node, _)] = ends.pairs[..] {
                    port = Some(index);
                    nodes.push(node);
                }
            } else {
                nodes.push(other.one_node(argument)?);
            }
        }
        let [first, rest @ ..] = nodes.as_slice() else { return Err(Reported) };
        let kind = match port {
            Some(port) => RemoteBranch::Port(port),
            None => RemoteBranch::Unnamed(*first, rest.first().copied()),
        };
        let kind = BranchKind::Remote(instance, kind);
        if let Some(known) = self.module.branches.iter().position(|other| other.kind == kind) {
            return Ok(BranchId::new(known));
        }
        let positive = self.remote(instance, *first);
        let negative = rest.first().map(|node| self.remote(instance, *node));
        self.new_branch(kind, positive, negative, place)
    }

    /// Calls a function of the module.
    fn function_call(
        &mut self,
        id: FunctionId,
        name: Leaf<'t>,
        nodes: &[Node<'t>],
        place: Place,
    ) -> Outcome<ExpressionId> {
        self.require_function(id, place)?;
        let SlotState::Done(function) = &self.functions[id.index()].state else {
            return Err(Reported);
        };
        let function = Rc::clone(function);
        let count = function.arguments.len();
        self.count_arguments(name, nodes, count, count, place)?;
        let mut values = Vec::new();
        for (argument, node) in function.arguments.iter().zip(nodes) {
            let variable = &function.body.variables[argument.variable.index()];
            let sizes = super::declare::sizes(&variable.dimensions);
            values.push(if argument.direction == Direction::Input {
                CallArgument::Input(self.array_values(*node, &sizes, Some(variable.ty))?)
            } else {
                let targets = self.receivers(*node, &sizes, variable.ty)?;
                match argument.direction {
                    Direction::Output => CallArgument::Output(targets),
                    _ => CallArgument::InOut(targets),
                }
            });
        }
        Ok(self.push(K::Call(id, values), function.ty, place))
    }

    /// The variables that receive the values of an argument.
    fn receivers(&mut self, node: Node<'t>, sizes: &[usize], ty: Type) -> Outcome<Vec<Target>> {
        if node.kind() == Kind::Pattern && !sizes.is_empty() {
            let (parts, _) = self.pattern_parts(node)?;
            if parts.len() != sizes[0] {
                let message = format!("the argument needs {} variables here", sizes[0]);
                return Err(self.error(node.place(), "wrong-size", message));
            }
            let mut targets = Vec::new();
            for part in parts {
                targets.extend(self.receivers(part, &sizes[1..], ty)?);
            }
            return Ok(targets);
        }
        let (id, target) = self.target(node)?;
        let variable = &self.module.body.variables[id.index()];
        if (variable.ty == Type::String) != (ty == Type::String) {
            let message = format!("the argument gives a value of type {ty}");
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        let own =
            if target.is_some() { Vec::new() } else { super::declare::sizes(&variable.dimensions) };
        if own != sizes {
            let message = "the variable and the argument have different sizes";
            return Err(self.error(node.place(), "wrong-size", message));
        }
        Ok(match target {
            Some(target) => vec![target],
            None => self.array_targets(id, node.place())?,
        })
    }

    fn system_call(
        &mut self,
        name: Leaf<'t>,
        nodes: &[Node<'t>],
        place: Place,
    ) -> Outcome<ExpressionId> {
        match self.system_name(name)? {
            SystemName::Math(function) => self.math(function, name, nodes, place),
            SystemName::Parameter(parameter) => {
                self.count_only(name, nodes.len(), 0, 0, place)?;
                Ok(self.push(K::SystemParameter(parameter), Type::Real, place))
            }
            SystemName::ParamGiven => {
                self.count_arguments(name, nodes, 1, 1, place)?;
                let id = simple_name(nodes[0]).and_then(|leaf| self.lookup(leaf.text()));
                let Some((Symbol::Parameter(id), _)) = id else {
                    let message = "`$param_given` needs the name of a parameter";
                    return Err(self.error(nodes[0].place(), "wrong-arguments", message));
                };
                let given = self.module.parameters[id.index()].given;
                Ok(self.literal(Value::Integer(given.into()), place))
            }
            SystemName::PortConnected => {
                self.count_arguments(name, nodes, 1, 1, place)?;
                let leaf = simple_name(nodes[0]);
                let index = self
                    .module
                    .ports
                    .iter()
                    .position(|port| leaf.is_some_and(|leaf| *port.name == *leaf.text()));
                let Some(index) = index else {
                    let message = "`$port_connected` needs the name of a port";
                    return Err(self.error(nodes[0].place(), "wrong-arguments", message));
                };
                let connected = self.connected.get(index).copied().unwrap_or(true);
                Ok(self.literal(Value::Integer(connected.into()), place))
            }
            SystemName::Task(..) => {
                let message = format!("`{}` is a task and has no value", name.raw());
                Err(self.error(place, "misplaced", message))
            }
            SystemName::Function(function, ty, letters) => {
                self.check_function_place(function, name, place)?;
                let arguments = match function {
                    F::Limit => self.limit_arguments(name, nodes, place)?,
                    F::TableModel => self.table_arguments(name, nodes, place)?,
                    F::AnalogNodeAlias | F::AnalogPortAlias => {
                        self.count_arguments(name, nodes, 2, 2, place)?;
                        let net = Argument::Nodes(self.net_nodes(nodes[0])?.0);
                        vec![net, Argument::Value(self.converted(nodes[1], Type::String)?)]
                    }
                    _ => self.arguments(letters, nodes, name, place)?,
                };
                Ok(self.push(K::System(function, arguments), ty, place))
            }
            SystemName::Digital | SystemName::Wide => Err(Reported),
        }
    }

    /// Finds a name that begins with `$`.
    pub fn system_name(&self, name: Leaf<'t>) -> Outcome<SystemName> {
        let text = name.raw();
        match system(text) {
            Some(SystemName::Digital) => {
                Err(self.session.digital(name.place(), &format!("`{text}`")))
            }
            Some(SystemName::Wide) => {
                let message = format!("`{text}` is not supported");
                let help = "its value has 64 bits, which no variable of the analog part can hold";
                Err(self.error_help(name.place(), "unsupported", message, help))
            }
            Some(found) => Ok(found),
            None => {
                let message = format!("there is no task or function `{text}`");
                Err(match closest(text, super::system::NAMES) {
                    Some(near) => {
                        let help = format!("did you mean `{near}`?");
                        self.error_help(name.place(), "unknown-function", message, help)
                    }
                    None => self.error(name.place(), "unknown-function", message),
                })
            }
        }
    }

    fn check_function_place(&self, function: F, name: Leaf<'t>, place: Place) -> Outcome {
        let text = name.raw();
        let before = match self.context.region {
            Region::Constant => true,
            Region::Paramset => !self.running,
            _ => false,
        };
        let random = matches!(text, "$random" | "$arandom")
            || text.starts_with("$dist_")
            || text.starts_with("$rdist_");
        match function {
            F::Clog2 | F::Rtoi | F::Itor | F::Simparam => Ok(()),
            _ if before && random => {
                let message = format!("`{text}` is not available before the simulation yet");
                let help = "a later part of `add-verilog-a` will bring random parameters";
                Err(self.error_help(place, "not-available", message, help))
            }
            _ if before => {
                let message = format!("`{text}` has no value before the simulation");
                Err(self.error(place, "not-constant", message))
            }
            F::AnalogNodeAlias | F::AnalogPortAlias if self.context.region != Region::Initial => {
                let message = format!("`{text}` can only be used in `analog initial`");
                Err(self.error(place, "misplaced", message))
            }
            F::Limit | F::Simprobe => self.only_analog(place, &format!("`{text}`")),
            _ => Ok(()),
        }
    }

    /// `$limit(V(a, c), "pnjlim", vte, vcrit)`
    fn limit_arguments(
        &mut self,
        name: Leaf<'t>,
        nodes: &[Node<'t>],
        place: Place,
    ) -> Outcome<Vec<Argument>> {
        self.count_arguments(name, nodes, 1, usize::MAX, place)?;
        let mut result = vec![Argument::Access(self.access_expression(nodes[0])?)];
        let Some(limiter) = nodes.get(1) else { return Ok(result) };
        let function = simple_name(*limiter).and_then(|leaf| self.lookup(leaf.text()));
        if let Some((Symbol::Function(id), _)) = function {
            self.require_function(id, limiter.place())?;
            let SlotState::Done(function) = &self.functions[id.index()].state else {
                return Err(Reported);
            };
            // The function also takes the present and the last value.
            let plain = function.arguments.iter().all(|argument| {
                argument.direction == Direction::Input
                    && function.body.variables[argument.variable.index()].dimensions.is_empty()
            });
            if function.arguments.len() != nodes.len() || !plain {
                let message = format!(
                    "the function for `$limit` must have {} arguments that are single inputs",
                    nodes.len()
                );
                let help = "it takes the present and the last value, then the other arguments";
                return Err(self.error_help(limiter.place(), "wrong-arguments", message, help));
            }
            result.push(Argument::Function(id));
        } else {
            result.push(Argument::Value(self.converted(*limiter, Type::String)?));
        }
        for node in &nodes[2..] {
            result.push(Argument::Value(self.converted(*node, Type::Real)?));
        }
        let text = |id: ExpressionId| match &self.module.body[id].kind {
            K::Literal(Value::String(text)) => Some(Arc::clone(text)),
            _ => None,
        };
        let limiter = result.get(1).and_then(|argument| argument.values().first().copied());
        let needed = match limiter.and_then(text).as_deref() {
            Some("pnjlim") => 4,
            Some("fetlim") => 3,
            _ => return Ok(result),
        };
        self.count_only(name, nodes.len(), needed, needed, place)?;
        Ok(result)
    }

    /// The inputs of a table, a file or one array for each column, and how to
    /// read it.
    fn table_arguments(
        &mut self,
        name: Leaf<'t>,
        nodes: &[Node<'t>],
        place: Place,
    ) -> Outcome<Vec<Argument>> {
        self.count_arguments(name, nodes, 2, usize::MAX, place)?;
        let mut result = Vec::new();
        let (mut inputs, mut columns, mut texts) = (0, Vec::new(), 0);
        let mut ordered = true;
        let mut control = None;
        for node in nodes {
            let list = matches!(node.kind(), Kind::Pattern | Kind::PatternReplicate)
                || self.whole_array(*node).is_some();
            if list {
                let values = self.number_list(*node)?;
                columns.push(values.len());
                ordered &= texts == 0;
                result.push(Argument::List(values));
                continue;
            }
            let id = self.expression(*node)?;
            if self.ty(id) == Type::String {
                texts += 1;
                control = (texts == 2 || !columns.is_empty()).then_some((*node, id));
                result.push(Argument::Value(id));
            } else {
                inputs += 1;
                ordered &= texts == 0 && columns.is_empty();
                result.push(Argument::Value(self.convert(id, Type::Real)?));
            }
        }
        let source = if columns.is_empty() {
            (1..=2).contains(&texts)
        } else {
            columns.len() > inputs && texts <= 1
        };
        if inputs == 0 || !ordered || !source {
            let message = "`$table_model` needs its inputs, then a file or one array for each \
                input and the output, then perhaps a control text";
            return Err(self.error(place, "wrong-arguments", message));
        }
        if columns.iter().any(|length| *length != columns[0]) {
            let message = "the arrays of a table must have the same length";
            return Err(self.error(place, "wrong-size", message));
        }
        if let Some((node, id)) = control {
            self.check_table_control(node, id, inputs)?;
        }
        Ok(result)
    }

    /// The arguments of a task.
    pub fn task_arguments(
        &mut self,
        letters: &str,
        nodes: &[Node<'t>],
        name: Leaf<'t>,
        place: Place,
    ) -> Outcome<Vec<Argument>> {
        let values = self.arguments(letters, nodes, name, place)?;
        self.check_limits(name, nodes, &values)?;
        Ok(values)
    }

    /// `cross(...)`, `above(...)` or `timer(...)` after `@`.
    pub fn event_function(&mut self, node: Node<'t>) -> Outcome<Event> {
        let place = node.place();
        let name = match node.children().next() {
            Some(Element::Leaf(name)) if node.kind() == Kind::Call => name,
            _ => return Err(self.session.digital(place, "waiting for a change of a value")),
        };
        let (least, letters) = match name.raw() {
            "cross" => (1, "rirri"),
            "above" | "timer" => (1, "rrri"),
            "absdelta" => return Err(self.session.digital(place, "`absdelta`")),
            _ => return Err(self.session.digital(place, "waiting for a change of a value")),
        };
        let nodes = arguments(node);
        self.count_only(name, nodes.len(), least, letters.len(), place)?;
        let mut values = Vec::new();
        for (index, (node, letter)) in nodes.iter().zip(letters.chars()).enumerate() {
            // All but the first can be left out.
            if index > 0 && node.kind() == Kind::Empty {
                values.push(Argument::Missing);
            } else {
                values.push(self.argument(letter, *node, name)?);
            }
        }
        let given = |index: usize| values.get(index).is_some_and(|v| *v != Argument::Missing);
        if name.is("cross") && (given(2) || given(3)) && !given(1) {
            let message = "`cross` needs a direction if it has a tolerance";
            return Err(self.error_help(
                place,
                "wrong-arguments",
                message,
                "write 0 as the second argument for both directions",
            ));
        }
        self.check_limits(name, &nodes, &values)?;
        Ok(match name.raw() {
            "cross" => Event::Cross(values),
            "above" => Event::Above(values),
            _ => Event::Timer(values),
        })
    }

    pub fn variable_type(&self, id: VariableId) -> Type {
        self.module.body.variables[id.index()].ty
    }
}

/// The arguments of a call; those that are missing are [`Kind::Empty`].
pub(crate) fn arguments(node: Node<'_>) -> Vec<Node<'_>> {
    let list = node.child(Kind::Arguments);
    list.map_or(Vec::new(), |list| list.nodes().filter(|n| n.kind() != Kind::Attributes).collect())
}
