//! Finds an equation that can have no value whatever the unknowns are.
//!
//! Where a model does not start, a quantity that has to be zero is often to
//! blame, such as the voltage of a source that another part divides by. The
//! search only sees that nothing helps. This follows what is certain: an
//! equation with a single unknown, linear in it, gives its value, and this may
//! leave a single unknown in the next equation.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

use rustscape_compile::SymbolKind;
use rustscape_ir::{BinaryOp, Diagnostic, Equation, ExprId, Graph, Op, UnaryOp};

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

    /// The first operation in a row that has no value although all it needs is
    /// known, and whether it is a division by zero. For a division, only what
    /// it divides by has to be known.
    fn culprit(&self, row: usize, context: &Context) -> Option<(ExprId, bool)> {
        let nodes = self.graph.reachable(&[self.rows[row].1]);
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

impl Simulator {
    /// Adds to a message that no start was found why there cannot be one, if a
    /// value that is certain leaves an equation without a value.
    pub(crate) fn with_certain_reason(&self, message: Diagnostic) -> Diagnostic {
        self.certain_reason(&message).unwrap_or(message)
    }

    pub(crate) fn certain_reason(&self, message: &Diagnostic) -> Option<Diagnostic> {
        let model = self.model();
        let mode = self.state.mode.as_ref()?;
        let (graph, roots) = model.equations(mode);
        // A function of the host may do more than calculate.
        let calls = |root: ExprId| {
            let nodes = graph.reachable(&[root]);
            nodes.iter().any(|id| matches!(graph.op(*id), Op::Call(..) | Op::CallDifference(..)))
        };
        let rows: Vec<(usize, ExprId)> =
            roots.into_iter().enumerate().filter(|(_, root)| !calls(*root)).collect();
        let count = model.symbol_count();
        let kind = |k| model.symbol_info(model.symbol_at(k)).kind;
        let mut certain = Certain {
            graph,
            rows,
            values: self.values()[..count].to_vec(),
            known: (0..count).map(|k| kind(k) != SymbolKind::Unknown).collect(),
            from: BTreeMap::new(),
        };
        let context = Context { fixed: &[], ..self.context() };
        certain.follow(&context);
        let sources = model.sources(mode);
        let equation = |row: usize| -> Option<&Equation> {
            model.model().equations.get(sources[certain.rows[row].0]?)
        };
        let (at, (culprit, divides)) = certain
            .undefined(&context)
            .into_iter()
            .filter(|row| equation(*row).is_some())
            .find_map(|row| Some((row, certain.culprit(row, &context)?)))?;
        let symbols = symbols_in(&certain.graph, culprit);
        let own = equation(at)?;
        let what = if divides { "divides by zero" } else { "has no value" };
        let named: Vec<String> = symbols
            .iter()
            .map(|symbol| (model.name(model.symbol_at(*symbol)), certain.values[*symbol]))
            .filter(|(name, _)| !name.contains('#'))
            .take(NAMED)
            .map(|(name, value)| format!("`{name}` is {}", self.shown(&name, value)))
            .collect();
        let because =
            if named.is_empty() { String::new() } else { format!(": {}", named.join(", ")) };
        let words = |equation: &Equation| model.model().in_words(&equation.owner);
        let mut result = message.clone();
        result.labels.clear();
        result = result.at(&own.origin, format!("an equation of {} {what}{because}", words(own)));
        // What a parameter sets says more than what is always so.
        let all: Vec<&Equation> =
            certain.origins(&symbols).into_iter().filter_map(equation).collect();
        let graph = &model.model().graph;
        let set = |equation: &&&Equation| {
            let nodes = graph.reachable(&[equation.residual]);
            nodes.iter().any(|id| matches!(graph.op(*id), Op::Parameter(_)))
        };
        let by_parameters: Vec<&Equation> = all.iter().filter(set).copied().collect();
        for origin in if by_parameters.is_empty() { all } else { by_parameters }.iter().take(NAMED)
        {
            let text = model.model().equation_text(origin).filter(|text| !text.contains('#'));
            let text = text.map_or_else(String::new, |text| format!(": {text}"));
            result =
                result.at(&origin.origin, format!("this follows from {}{text}", words(origin)));
        }
        result.labels.extend(message.labels.iter().cloned());
        Some(result.help("no initial values help; change what leads to this value"))
    }
}
