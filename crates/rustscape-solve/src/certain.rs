//! Finds an equation that can have no value whatever the unknowns are.
//!
//! Where a model does not start, a quantity that has to be zero is often to
//! blame, such as the voltage of a source that another part divides by. The
//! search only sees that nothing helps. This follows what is certain: an
//! equation with a single unknown, linear in it, gives its value, and this may
//! leave a single unknown in the next equation.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use rustscape_compile::{Check, Mode, Stage, Subject, SymbolKind};
use rustscape_ir::{
    Action, BinaryOp, Diagnostic, Equation, ExprId, Graph, Op, Origin, Parameter, UnaryOp,
};

use crate::constrained::symbols_in;
use crate::plan::Context;
use crate::simulator::Simulator;
use crate::tape::Tape;

/// How many variables and origins of their values a message names.
const NAMED: usize = 3;

/// Whether an expression is a multiple of a symbol plus something without it.
/// Only its form counts: a limit or an absolute value also looks like a line
/// where it is tried, but may have another solution elsewhere, or none.
fn linear(graph: &Graph, root: ExprId, symbol: usize) -> bool {
    // For each part, whether it contains the symbol. Operands come first.
    let mut contains: HashMap<ExprId, bool> = HashMap::new();
    for id in graph.reachable(&[root]) {
        let op = graph.op(id);
        let has = |id: &ExprId| contains.get(id).copied().unwrap_or(false);
        let any = match op {
            Op::Variable(own) => own.index() == symbol,
            _ => op.operands().iter().any(has),
        };
        let fine = match op {
            Op::Variable(_)
            | Op::Unary(UnaryOp::Negate, _)
            | Op::Binary(BinaryOp::Add | BinaryOp::Subtract, ..) => true,
            Op::Binary(BinaryOp::Multiply, a, b) => !(has(a) && has(b)),
            Op::Binary(BinaryOp::Divide, _, divisor) => !has(divisor),
            _ => false,
        };
        if any && !fine {
            return false;
        }
        contains.insert(id, any);
    }
    true
}

/// The equations of the present mode, with what follows from them alone.
struct Certain {
    graph: Graph,
    /// The equations, with the position of each in the compiled model.
    rows: Vec<(usize, ExprId)>,
    /// All symbols; those that are not known have no meaning.
    values: Vec<f64>,
    /// Whether each symbol is known.
    known: Vec<bool>,
    /// The row that gives the value of a symbol.
    from: BTreeMap<usize, usize>,
}

impl Certain {
    fn tape(&self, roots: &[ExprId], parameters: usize) -> Tape {
        Tape::new(&self.graph, roots, self.values.len(), parameters, &[])
    }

    /// Follows values from equation to equation. Each equation is computed once,
    /// when a single unknown is left in it, so that long chains take no time.
    fn follow(&mut self, context: &Context) {
        let mut uses: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        let mut open = Vec::new();
        for (row, (_, root)) in self.rows.iter().enumerate() {
            let mut unknown = symbols_in(&self.graph, *root);
            unknown.retain(|symbol| !self.known[*symbol]);
            for symbol in &unknown {
                uses.entry(*symbol).or_default().push(row);
            }
            open.push(unknown);
        }
        let mut ready: VecDeque<usize> =
            (0..open.len()).filter(|row| open[*row].len() == 1).collect();
        while let Some(row) = ready.pop_front() {
            // Another equation may have given the value since.
            let Some(&symbol) = open[row].first() else { continue };
            let Some(value) = self.solved(row, symbol, context) else { continue };
            self.values[symbol] = value;
            self.known[symbol] = true;
            self.from.insert(symbol, row);
            for other in uses.remove(&symbol).unwrap_or_default() {
                open[other].retain(|own| *own != symbol);
                if open[other].len() == 1 {
                    ready.push_back(other);
                }
            }
        }
    }

    /// The value that a row gives its only unknown, if it is linear in it.
    fn solved(&mut self, row: usize, symbol: usize, context: &Context) -> Option<f64> {
        let root = self.rows[row].1;
        if !linear(&self.graph, root, symbol) {
            return None;
        }
        let tape = self.tape(&[root], context.parameters.len());
        let before = self.values[symbol];
        let [constant, other] = [0.0, 1.0].map(|trial| {
            self.values[symbol] = trial;
            context.run(&tape, &self.values)[0]
        });
        self.values[symbol] = before;
        let value = -constant / (other - constant);
        // No negative zero, which would be shown.
        value.is_finite().then_some(value + 0.0)
    }

    /// The rows without a value for any of a few values of the unknowns.
    fn undefined(&self, context: &Context) -> Vec<usize> {
        let roots: Vec<ExprId> = self.rows.iter().map(|(_, root)| *root).collect();
        let tape = self.tape(&roots, context.parameters.len());
        let runs = [1.0, -0.7, 3.3].map(|trial| {
            let values = self.values.iter().zip(&self.known).zip([1.0, 1.3, 0.8].iter().cycle());
            let values: Vec<f64> = values
                .map(|((value, known), factor)| if *known { *value } else { trial * factor })
                .collect();
            context.run(&tape, &values)
        });
        (0..roots.len()).filter(|row| runs.iter().all(|run| !run[*row].is_finite())).collect()
    }

    /// The first operation in an expression that has no value although all it needs is
    /// known, and whether it is a division by zero. For a division, only what
    /// it divides by has to be known.
    fn culprit(&self, root: ExprId, context: &Context) -> Option<(ExprId, bool)> {
        let nodes = self.graph.reachable(&[root]);
        let scalar = |id: &ExprId| !matches!(self.graph.op(*id), Op::Array(..));
        let nodes: Vec<ExprId> = nodes.into_iter().filter(scalar).collect();
        let values = context.run(&self.tape(&nodes, context.parameters.len()), &self.values);
        let mut known: HashMap<ExprId, f64> = HashMap::new();
        for (id, value) in nodes.into_iter().zip(values) {
            let op = self.graph.op(id);
            if let Op::Binary(BinaryOp::Divide, _, divisor) = op
                && known.get(divisor) == Some(&0.0)
            {
                return Some((*divisor, true));
            }
            let sure = match op {
                Op::Variable(symbol) => self.known[symbol.index()],
                _ => op.operands().iter().all(|operand| known.contains_key(operand)),
            };
            if sure && !value.is_finite() {
                return Some((id, false));
            }
            if sure {
                known.insert(id, value);
            }
        }
        None
    }

    /// The rows without unknowns of their own from which some values follow.
    fn origins(&self, symbols: &[usize]) -> BTreeSet<usize> {
        let mut pending = symbols.to_vec();
        let mut seen = BTreeSet::new();
        let mut found = BTreeSet::new();
        while let Some(symbol) = pending.pop() {
            let Some(row) = self.from.get(&symbol).filter(|_| seen.insert(symbol)) else {
                continue;
            };
            let mut others = symbols_in(&self.graph, self.rows[*row].1);
            others.retain(|other| *other != symbol);
            if others.is_empty() {
                found.insert(*row);
            }
            pending.extend(others);
        }
        found
    }
}

/// Why there can be no start.
struct Reason {
    origin: Origin,
    text: String,
    /// The certain values that it follows from.
    symbols: Vec<usize>,
    /// Parameters without a finite value that it follows from.
    endless: Vec<(Origin, String)>,
}

impl Simulator {
    /// Adds to a message that no start was found why there cannot be one, if a
    /// value that is certain leaves an equation without a value.
    pub(crate) fn with_certain_reason(&self, message: Diagnostic) -> Diagnostic {
        self.certain_reason(&message).unwrap_or(message)
    }

    pub(crate) fn certain_reason(&self, message: &Diagnostic) -> Option<Diagnostic> {
        let mode = self.state.mode.as_ref()?;
        let context = Context { fixed: &[], ..self.context() };
        let (certain, arguments) = self.certain(mode, &context);
        let reason = self
            .certain_violation(&certain)
            .or_else(|| self.without_value(&certain, mode, &context))
            .or_else(|| self.without_argument(&certain, arguments, mode, &context))?;
        let mut result = message.clone();
        result.labels.clear();
        result = result.at(&reason.origin, reason.text);
        for (origin, text) in reason.endless {
            result = result.at(&origin, text);
        }
        for origin in self.origins(&certain, &reason.symbols, mode) {
            let model = self.model().model();
            let text = model.equation_text(origin).filter(|text| !text.contains('#'));
            let text = text.map_or_else(String::new, |text| format!(": {text}"));
            let words = model.in_words(&origin.owner);
            result = result.at(&origin.origin, format!("this follows from {words}{text}"));
        }
        result.labels.extend(message.labels.iter().cloned());
        Some(result.help("no initial values help; change what leads to this value"))
    }

    /// What is certain in a mode, and what its equations pass to functions of
    /// the host, with the position of the equation. These are not called: they
    /// may do more than calculate.
    fn certain(&self, mode: &Mode, context: &Context) -> (Certain, Vec<(usize, ExprId)>) {
        let model = self.model();
        let (graph, roots) = model.equations(mode);
        let calls = |root: ExprId| {
            let nodes = graph.reachable(&[root]);
            nodes
                .into_iter()
                .filter(|id| matches!(graph.op(*id), Op::Call(..) | Op::CallDifference(..)))
        };
        let (mut rows, mut arguments) = (Vec::new(), Vec::new());
        for (row, root) in roots.into_iter().enumerate() {
            let passed: Vec<ExprId> =
                calls(root).flat_map(|call| graph.op(call).operands()).collect();
            if calls(root).next().is_none() {
                rows.push((row, root));
            }
            let scalar = |id: &ExprId| !matches!(graph.op(*id), Op::Array(..));
            let plain = passed.into_iter().filter(|id| scalar(id) && calls(*id).next().is_none());
            arguments.extend(plain.map(|id| (row, id)));
        }
        let mut seen = BTreeSet::new();
        arguments.retain(|(_, id)| seen.insert(*id));
        let count = model.symbol_count();
        let kind = |k| model.symbol_info(model.symbol_at(k)).kind;
        let mut certain = Certain {
            graph,
            rows,
            values: self.values()[..count].to_vec(),
            known: (0..count).map(|k| kind(k) != SymbolKind::Unknown).collect(),
            from: BTreeMap::new(),
        };
        certain.follow(context);
        (certain, arguments)
    }

    /// An assertion that what is certain violates.
    fn certain_violation(&self, certain: &Certain) -> Option<Reason> {
        let model = self.model();
        let at_start = |check: &&Check| matches!(check.stage, Stage::Always | Stage::Start);
        for check in model.runtime().checks.iter().filter(at_start) {
            let Subject::Assertion(index) = check.subject else { continue };
            let assertion = &model.model().assertions[index];
            let symbols = symbols_in(model.graph(), check.condition);
            let sure = !symbols.is_empty() && symbols.iter().all(|symbol| certain.known[*symbol]);
            if !sure || assertion.action != Action::Error {
                continue;
            }
            if self.evaluate_with(&[check.condition], &certain.values)[0] == 0.0 {
                let words = model.model().in_words(&assertion.owner);
                let text = match (assertion.message.as_str(), &self.named(certain, &symbols)[..]) {
                    ("", "") => format!("{words} forbids this"),
                    ("", named) => format!("{words} forbids that {named}"),
                    (rule, "") => format!("{words} asserts: {rule}"),
                    (rule, named) => format!("{words} asserts: {rule}; {named}"),
                };
                let origin = assertion.origin.clone();
                return Some(Reason { origin, text, symbols, endless: Vec::new() });
            }
        }
        None
    }

    /// An equation without a value.
    fn without_value(&self, certain: &Certain, mode: &Mode, context: &Context) -> Option<Reason> {
        let (own, (culprit, divides)) = certain
            .undefined(context)
            .into_iter()
            .filter_map(|row| Some((row, self.equation(certain.rows[row].0, mode)?)))
            .find_map(|(row, own)| Some((own, certain.culprit(certain.rows[row].1, context)?)))?;
        let symbols = symbols_in(&certain.graph, culprit);
        let what = if divides { "divides by zero" } else { "has no value" };
        let words = self.model().model().in_words(&own.owner);
        let text = self.because(format!("an equation of {words} {what}"), certain, &symbols);
        let origin = own.origin.clone();
        Some(Reason { origin, text, symbols, endless: self.endless_parameters(own) })
    }

    /// An equation that passes something without a value to a function, such as
    /// the motion of a joint.
    fn without_argument(
        &self,
        certain: &Certain,
        arguments: Vec<(usize, ExprId)>,
        mode: &Mode,
        context: &Context,
    ) -> Option<Reason> {
        for (row, argument) in arguments {
            let Some((culprit, divides)) = certain.culprit(argument, context) else { continue };
            let Some(own) = self.equation(row, mode) else { continue };
            let symbols = symbols_in(&certain.graph, culprit);
            let what = if divides { "it divides by zero" } else { "it has no finite value" };
            let words = self.model().model().in_words(&own.owner);
            let text = format!("{words} needs a value that is not finite: {what}");
            let text = self.because(text, certain, &symbols);
            let origin = own.origin.clone();
            return Some(Reason { origin, text, symbols, endless: self.endless_parameters(own) });
        }
        None
    }

    fn equation(&self, row: usize, mode: &Mode) -> Option<&Equation> {
        self.model().model().equations.get(self.model().sources(mode)[row]?)
    }

    fn because(&self, text: String, certain: &Certain, symbols: &[usize]) -> String {
        let named = self.named(certain, symbols);
        if named.is_empty() { text } else { format!("{text}: {named}") }
    }

    /// Some known values with their names.
    fn named(&self, certain: &Certain, symbols: &[usize]) -> String {
        let model = self.model();
        let named = symbols
            .iter()
            .map(|symbol| (model.name(model.symbol_at(*symbol)), certain.values[*symbol]))
            .filter(|(name, _)| !name.contains('#'))
            .take(NAMED)
            .map(|(name, value)| format!("`{name}` is {}", self.shown(&name, value)));
        named.collect::<Vec<_>>().join(", ")
    }

    /// The equations that some values come from. What a parameter sets says
    /// more than what is always so.
    fn origins(&self, certain: &Certain, symbols: &[usize], mode: &Mode) -> Vec<&Equation> {
        let rows = certain.origins(symbols).into_iter();
        let mut all: Vec<&Equation> =
            rows.filter_map(|row| self.equation(certain.rows[row].0, mode)).collect();
        let graph = &self.model().model().graph;
        let set = |equation: &&Equation| {
            let nodes = graph.reachable(&[equation.residual]);
            nodes.iter().any(|id| matches!(graph.op(*id), Op::Parameter(_)))
        };
        if all.iter().any(set) {
            all.retain(set);
        }
        all.truncate(NAMED);
        all
    }

    /// Parameters that were set to infinity or to no number and that an
    /// equation depends on, also by way of other parameters.
    fn endless_parameters(&self, equation: &Equation) -> Vec<(Origin, String)> {
        let model = self.model().model();
        let mut seen = BTreeSet::new();
        let mut pending = vec![(equation.residual, None)];
        let mut found = Vec::new();
        while let Some((root, parameter)) = pending.pop() {
            for id in model.graph.reachable(&[root]) {
                match model.graph.op(id) {
                    Op::Constant(value) if !f64::from_bits(*value).is_finite() => {
                        found.extend(parameter.map(|own: &Parameter| {
                            (own.origin.clone(), format!("`{}` is not finite", own.name))
                        }));
                    }
                    Op::Parameter(id) if seen.insert(id.index()) => {
                        let own = &model.parameters[id.index()];
                        pending.extend(own.value.map(|value| (value, Some(own))));
                    }
                    _ => {}
                }
            }
        }
        found.dedup();
        found.truncate(NAMED);
        found
    }
}
