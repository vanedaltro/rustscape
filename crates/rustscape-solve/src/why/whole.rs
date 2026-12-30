//! All equations of a mode as the model has them, and which of them determines
//! what.
//!
//! The solver works with fewer equations: whatever only passes a value on has
//! been put into others. Here every variable of the model has an equation of its
//! own again.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::sync::Arc;

use rustscape_compile::structure::Incidence;
use rustscape_compile::{CompiledModel, Mode, SymbolKind, System, simplify};
use rustscape_ir::{
    BinaryOp, Environment, Equation, ExprId, Graph, HostId, Model, Op, Origin, ParameterId, Shape,
    Variable, VariableId,
};

use super::lines::{Key, key};
use crate::constrained::symbols_in;
use crate::count::jumps_in;

/// Constraints on more than the second derivative do not come from the usual
/// parts.
const ORDERS: u32 = 2;

/// A scalar equation of the mode.
#[derive(Debug, Clone)]
pub(super) struct Row {
    /// Its place among the compiled equations.
    place: usize,
    /// How often it is differentiated.
    pub order: u32,
    /// The unknowns in it, by symbol.
    unknowns: Vec<usize>,
}

/// The equations of a mode with a copy of the model whose expressions can grow.
pub(super) struct Whole {
    pub model: Model,
    system: Arc<System>,
    values: Vec<f64>,
    /// Values of the parameters of the model.
    parameters: Vec<f64>,
    /// The adjustable parameters among those of the model.
    adjustable: Vec<Option<ParameterId>>,
    time: f64,
    /// The symbol of each element by what it stands for.
    places: HashMap<Key, usize>,
    /// Variables that stand for symbols that the model has no expression for.
    added: Vec<usize>,
    pub rows: Vec<Row>,
    /// The equations in the graph of the compiled model with the mode chosen.
    compiled: (Graph, Vec<ExprId>),
    /// The equation of the model and the element that each compiled one is.
    sources: Vec<Option<(usize, usize)>>,
    /// The row that determines each symbol.
    pub determined: BTreeMap<usize, usize>,
    /// A time and values that conditions are taken from instead of the present ones.
    held: Option<(f64, Vec<f64>)>,
}

/// Supplies values for expressions of the model.
struct Values<'a> {
    whole: &'a Whole,
    time: f64,
    symbols: &'a [f64],
    host: Option<rustscape_compile::Host<'a>>,
}

impl Environment<f64> for Values<'_> {
    #[inline]
    fn atom(&self, graph: &Graph, atom: &Op, element: u32) -> f64 {
        let whole = self.whole;
        match atom {
            Op::Time => self.time,
            Op::Parameter(id) => whole.parameters[id.index()],
            Op::Previous(of) => self.atom(graph, graph.op(*of), element),
            _ => match whole.symbol_of(graph, atom, element) {
                Some(symbol) => self.symbols[symbol],
                // The derivative of something that only changes in jumps.
                None => 0.0,
            },
        }
    }

    #[inline]
    fn call(&self, host: HostId, arguments: &[f64]) -> f64 {
        self.host.map_or(f64::NAN, |call| call(host, arguments))
    }
}

impl Whole {
    #[inline]
    pub fn new(
        compiled: &CompiledModel,
        system: &Arc<System>,
        mode: &Mode,
        (time, values, adjustable): (f64, Vec<f64>, &[f64]),
        host: Option<rustscape_compile::Host<'_>>,
    ) -> Self {
        let model = compiled.model().clone();
        let places = (0..system.symbol_count()).map(|k| (key(system, k), k)).collect();
        let equations = compiled.equations(mode);
        let mut counted: HashMap<usize, usize> = HashMap::new();
        let sources = compiled.sources(mode).into_iter().map(|source| {
            let next = counted.entry(source?).or_insert(0);
            *next += 1;
            Some((source?, *next - 1))
        });
        let sources = sources.collect();
        let mut whole = Self {
            parameters: vec![f64::NAN; model.parameters.len()],
            adjustable: compiled.adjustable().iter().map(|own| model.parameter(&own.0)).collect(),
            model,
            system: Arc::clone(system),
            values,
            time,
            places,
            added: Vec::new(),
            rows: Vec::new(),
            compiled: equations,
            sources,
            determined: BTreeMap::new(),
            held: None,
        };
        for k in 0..whole.model.parameters.len() {
            let own = &whole.model.parameters[k];
            let given = compiled.adjustable().iter().position(|(name, _)| *name == own.name);
            let value = match (given.and_then(|k| adjustable.get(k)), own.value) {
                (Some(value), _) => *value,
                (None, Some(value)) => whole.evaluate(&[value], host)[0],
                (None, None) => f64::NAN,
            };
            whole.parameters[k] = value;
        }
        whole.collect_rows();
        whole.assign();
        whole
    }

    /// The values of scalar expressions of the model.
    #[inline]
    pub fn evaluate(&self, roots: &[ExprId], host: Option<rustscape_compile::Host>) -> Vec<f64> {
        let graph = &self.model.graph;
        let live = Values { whole: self, time: self.time, symbols: &self.values, host };
        let Some((time, values)) = &self.held else { return graph.evaluate_all(roots, &live) };
        let jumps = jumps_in(graph, roots);
        let before = graph.evaluate_all(&jumps, &Values { time: *time, symbols: values, ..live });
        let known: HashMap<ExprId, f64> = jumps.into_iter().zip(before).collect();
        let mut fixed = Graph::default();
        let roots = fixed.rewrite_from(graph, roots, |own, _, id| {
            known.get(&id).map(|value| own.constant(*value))
        });
        fixed.evaluate_all(&roots, &live)
    }

    /// The value of the condition of a conditional.
    #[inline]
    pub fn condition(&self, root: ExprId, host: Option<rustscape_compile::Host>) -> f64 {
        let (time, values) =
            self.held.as_ref().map_or((self.time, &self.values), |own| (own.0, &own.1));
        self.model.graph.evaluate_all(&[root], &Values { whole: self, time, symbols: values, host })
            [0]
    }

    /// Takes conditions, signs and whole numbers from another moment of the same
    /// step. The solver holds them during a step, so that at its end they can differ
    /// from what the values there say.
    #[inline]
    pub fn hold(&mut self, held: Option<(f64, Vec<f64>)>) {
        self.held = held;
    }

    #[inline]
    pub fn value(&self, symbol: usize) -> f64 {
        self.values[symbol]
    }

    #[inline]
    pub fn name(&self, symbol: usize) -> String {
        self.system.name(self.system.symbol_at(symbol))
    }

    #[inline]
    pub fn origin(&self, symbol: usize) -> &Origin {
        &self.model.variables[key(&self.system, symbol).0].origin
    }

    #[inline]
    pub fn is_unknown(&self, symbol: usize) -> bool {
        self.system.symbol(self.system.symbol_at(symbol)).kind == SymbolKind::Unknown
    }

    /// The derivative of a state, if the symbol is one.
    #[inline]
    pub fn rate_of(&self, symbol: usize) -> Option<usize> {
        let mut states = self.system.states().iter();
        states.find(|own| own.symbol.index() == symbol).map(|own| own.derivative.index())
    }

    /// The symbols in each of the residuals of the compiled model.
    #[inline]
    pub fn symbols_of_residuals(&self) -> Vec<Vec<usize>> {
        let (graph, roots) = &self.compiled;
        roots.iter().map(|root| symbols_in(graph, *root)).collect()
    }

    /// The residual that determines each symbol, itself or as it changes with time.
    #[inline]
    pub fn determining_residuals(&self) -> BTreeMap<usize, usize> {
        let mut found = self.determined.clone();
        for row in found.values_mut() {
            *row = self.rows[*row].place;
        }
        found
    }

    #[inline]
    fn collect_rows(&mut self) {
        let states: HashSet<usize> =
            self.system.states().iter().map(|own| own.symbol.index()).collect();
        let (graph, roots) = &self.compiled;
        let all: Vec<Vec<usize>> = roots.iter().map(|root| symbols_in(graph, *root)).collect();
        let next = |symbol: usize| {
            let own = self.system.symbol_at(symbol);
            self.system.derivative(own).map(rustscape_compile::SymbolId::index)
        };
        let unknowns = |symbols: &[usize]| {
            let own = symbols.iter().copied();
            own.filter(|k| self.is_unknown(*k) && !states.contains(k)).collect::<Vec<usize>>()
        };
        let mut rows: Vec<Row> = Vec::new();
        for (place, symbols) in all.iter().enumerate() {
            rows.push(Row { place, order: 0, unknowns: unknowns(symbols) });
        }
        // Where states depend on each other, derivatives of equations determine
        // derivatives. An equation can only be needed if they all are in use.
        for (place, symbols) in all.iter().enumerate() {
            let mut present = BTreeSet::new();
            present.extend(symbols.iter().copied().filter(|k| self.is_unknown(*k)));
            for order in 1..=ORDERS {
                let rates: Option<Vec<usize>> = present.iter().map(|k| next(*k)).collect();
                let Some(rates) = rates.filter(|rates| !rates.is_empty()) else { break };
                present.extend(rates);
                let own: Vec<usize> = present.iter().copied().collect();
                rows.push(Row { place, order, unknowns: unknowns(&own) });
            }
        }
        self.rows = rows;
    }

    /// Finds the row that determines each unknown. Equations of the model come
    /// before their derivatives.
    #[inline]
    fn assign(&mut self) {
        let mut columns: BTreeMap<usize, usize> = BTreeMap::new();
        for symbol in self.rows.iter().flat_map(|row| &row.unknowns) {
            let next = columns.len();
            columns.entry(*symbol).or_insert(next);
        }
        let place = |row: &Row| row.unknowns.iter().map(|k| columns[k]).collect::<Vec<usize>>();
        let own: Vec<Vec<usize>> =
            self.rows.iter().filter(|row| row.order == 0).map(place).collect();
        let count = own.len();
        let mut pairs = Incidence { rows: own, columns: columns.len() }.matching();
        pairs.rows.resize(self.rows.len(), None);
        let all: Vec<Vec<usize>> = self.rows.iter().map(place).collect();
        for row in count..all.len() {
            // Goes from this row over pairs until an unknown is free.
            let mut from: HashMap<usize, usize> = HashMap::new();
            let mut pending = VecDeque::from([row]);
            let mut free = None;
            'search: while let Some(row) = pending.pop_front() {
                for &column in &all[row] {
                    if from.contains_key(&column) {
                        continue;
                    }
                    from.insert(column, row);
                    let Some(other) = pairs.columns[column] else {
                        free = Some(column);
                        break 'search;
                    };
                    pending.push_back(other);
                }
            }
            while let Some(column) = free {
                let row = from[&column];
                pairs.columns[column] = Some(row);
                free = pairs.rows[row].replace(column);
            }
        }
        for (symbol, column) in &columns {
            if let Some(row) = pairs.columns[*column] {
                self.determined.insert(*symbol, row);
            }
        }
    }

    /// The rows and symbols that are determined together with one, itself
    /// included.
    #[inline]
    pub fn group(&self, symbol: usize) -> Vec<(usize, usize)> {
        let own: Vec<(usize, usize)> =
            self.determined.iter().map(|(symbol, row)| (*row, *symbol)).collect();
        let columns: HashMap<usize, usize> =
            own.iter().enumerate().map(|(k, (_, symbol))| (*symbol, k)).collect();
        let rows = own.iter().map(|(row, _)| {
            self.rows[*row].unknowns.iter().filter_map(|k| columns.get(k).copied()).collect()
        });
        let structure = Incidence { rows: rows.collect(), columns: own.len() };
        // Each row was paired with the column of the same number.
        let diagonal: Vec<Option<usize>> = (0..own.len()).map(Some).collect();
        let pairs =
            rustscape_compile::structure::Matching { rows: diagonal.clone(), columns: diagonal };
        let Some(place) = columns.get(&symbol) else { return Vec::new() };
        let blocks = structure.blocks(&pairs);
        let block = blocks.into_iter().find(|block| block.contains(place)).unwrap_or_default();
        block.into_iter().map(|k| own[k]).collect()
    }

    /// Whether a row contains an unknown.
    #[inline]
    pub fn contains(&self, row: usize, symbol: usize) -> bool {
        self.rows[row].unknowns.contains(&symbol)
    }

    /// The equation of the model behind a row, if it is not one of the compiler.
    #[inline]
    pub fn equation(&self, row: usize) -> Option<&Equation> {
        let (source, _) = self.sources[self.rows[row].place]?;
        self.model.equations.get(source)
    }

    /// Whether a row says that flows into a connection add up to zero.
    #[inline]
    pub fn is_balance(&self, row: usize) -> bool {
        self.rows[row].order == 0
            && self.equation(row).is_some_and(|own| {
                matches!(&own.origin, Origin::Generated { reason, .. }
                    if reason.starts_with("conservation"))
            })
    }

    /// The residual of a row as an expression of the model.
    #[inline]
    pub fn residual(&mut self, row: usize) -> Option<ExprId> {
        let Row { place, order, .. } = self.rows[row];
        let mut root = self.original(place);
        for _ in 0..order {
            root = self.differentiated(root)?;
        }
        Some(root)
    }

    #[inline]
    fn original(&mut self, place: usize) -> ExprId {
        if let Some((source, element)) = self.sources[place] {
            let residual = self.model.equations[source].residual;
            let list = self.model.graph.elements(residual);
            if let Some(root) = list.get(element) {
                return *root;
            }
        }
        let (graph, root) = (self.compiled.0.clone(), self.compiled.1[place]);
        self.imported(&graph, root)
    }

    /// The equation from which the solver has a symbol, if no row determines it:
    /// some derivatives only occur in combined equations. With it comes its
    /// source, if that is a single equation.
    #[inline]
    pub fn combined(&mut self, symbol: usize) -> Option<(ExprId, Option<Equation>)> {
        let system = Arc::clone(&self.system);
        let id = system.symbol_at(symbol);
        if let Some((_, definition)) = system.eliminated().iter().find(|own| own.0 == id) {
            let (own, sum) = (self.atom(symbol), self.imported(system.graph(), *definition));
            return Some((self.model.graph.binary(BinaryOp::Subtract, own, sum), None));
        }
        let mut rows = system.equations().iter().enumerate();
        let (k, root) = rows.find(|own| symbols_in(system.graph(), *own.1).contains(&symbol))?;
        Some((self.imported(system.graph(), *root), system.source(k).cloned()))
    }

    /// An expression of the compiler, which is in terms of symbols.
    #[inline]
    fn imported(&mut self, graph: &Graph, root: ExprId) -> ExprId {
        let mut atoms: HashMap<usize, ExprId> = HashMap::new();
        for symbol in symbols_in(graph, root) {
            let atom = self.atom(symbol);
            atoms.insert(symbol, atom);
        }
        self.model.graph.rewrite_from(graph, &[root], |own, op, _| match op {
            Op::Variable(id) => atoms.get(&id.index()).copied(),
            Op::Parameter(id) => {
                let id = self.adjustable.get(id.index()).copied().flatten()?;
                Some(own.parameter(id))
            }
            _ => None,
        })[0]
    }

    /// What a symbol is in expressions of the model.
    #[inline]
    pub fn atom(&mut self, symbol: usize) -> ExprId {
        let (variable, element, order) = key(&self.system, symbol);
        if order < 2 {
            let shape = self.model.variables[variable].shape;
            let id = VariableId::from_index(u32::try_from(variable).unwrap_or(u32::MAX));
            let graph = &mut self.model.graph;
            let mut atom = graph.variable(id, shape);
            if order == 1 {
                atom = graph.derivative(atom);
            }
            return if shape.is_scalar() { atom } else { graph.element(atom, element) };
        }
        let first = self.model.variables.len() - self.added.len();
        let place = self.added.iter().position(|own| *own == symbol).unwrap_or_else(|| {
            let old = &self.model.variables[variable];
            let own = Variable {
                name: self.system.name(self.system.symbol_at(symbol)),
                shape: Shape::SCALAR,
                initial: None,
                bounds: None,
                ..old.clone()
            };
            self.model.variables.push(own);
            self.added.push(symbol);
            self.added.len() - 1
        });
        let id = VariableId::from_index(u32::try_from(first + place).unwrap_or(u32::MAX));
        self.model.graph.variable(id, Shape::SCALAR)
    }

    /// The symbol behind an atom of the model, if the system has it.
    #[inline]
    fn symbol_of(&self, graph: &Graph, atom: &Op, element: u32) -> Option<usize> {
        let (id, order) = match atom {
            Op::Variable(id) => (id.index(), 0),
            Op::Derivative(of) => match graph.op(*of) {
                Op::Variable(id) => (id.index(), 1),
                _ => return None,
            },
            _ => return None,
        };
        let first = self.model.variables.len() - self.added.len();
        match id.checked_sub(first) {
            Some(place) if order == 0 => Some(self.added[place]),
            Some(_) => None,
            None => self.places.get(&(id, element, order)).copied(),
        }
    }

    /// The symbols in an expression of the model, in the order of their first
    /// use.
    #[inline]
    pub fn symbols(&self, root: ExprId) -> Vec<usize> {
        let graph = &self.model.graph;
        let mut found = Vec::new();
        for id in graph.reachable(&[root]) {
            let own = match graph.op(id) {
                Op::Element(a, element) => self.symbol_of(graph, graph.op(*a), *element),
                op => self.symbol_of(graph, op, 0),
            };
            // An array alone is no symbol, only its elements are.
            if graph.shape(id).is_scalar() {
                found.extend(own.filter(|own| !found.contains(own)));
            }
        }
        // The operand of a derivative is no use of the variable itself.
        let operands: HashSet<ExprId> = graph
            .reachable(&[root])
            .into_iter()
            .filter_map(|id| match graph.op(id) {
                Op::Derivative(a) => Some(*a),
                _ => None,
            })
            .collect();
        if !operands.is_empty() {
            let used = self.used_directly(root);
            found.retain(|symbol| used.contains(symbol));
        }
        found
    }

    /// Symbols that are reached without going into derivatives.
    #[inline]
    fn used_directly(&self, root: ExprId) -> HashSet<usize> {
        let graph = &self.model.graph;
        let (mut found, mut seen, mut pending) = (HashSet::new(), HashSet::new(), vec![root]);
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            let (atom, element) = match graph.op(id) {
                Op::Element(a, element) if graph.op(*a).is_atom() => (graph.op(*a), *element),
                op => (op, 0),
            };
            if atom.is_atom() {
                found.extend(self.symbol_of(graph, atom, element));
            } else {
                pending.extend(graph.op(id).operands());
            }
        }
        found
    }

    /// How an expression changes with time.
    #[inline]
    fn differentiated(&mut self, root: ExprId) -> Option<ExprId> {
        let hosts = self.model.hosts.clone();
        let mut terms = Vec::new();
        let time = self.model.graph.time();
        let by_time = self.model.graph.differentiate(root, time, &hosts, 100_000).ok()?;
        terms.extend(by_time.expression);
        for symbol in self.symbols(root) {
            let own = self.system.symbol_at(symbol);
            let Some(rate) = self.system.derivative(own) else { continue };
            let atom = self.atom(symbol);
            let slope = self.model.graph.differentiate(root, atom, &hosts, 100_000).ok()?;
            let Some(slope) = slope.expression else { continue };
            let rate = self.atom(rate.index());
            terms.push(self.model.graph.binary(BinaryOp::Multiply, slope, rate));
        }
        let sum = self.model.graph.sum(&terms);
        Some(self.simplified(sum))
    }

    /// The slope of an expression by a symbol, or `None` if it is zero or cannot
    /// be found.
    #[inline]
    pub fn slope(&mut self, root: ExprId, symbol: usize) -> Option<ExprId> {
        let atom = self.atom(symbol);
        let hosts = self.model.hosts.clone();
        self.model.graph.differentiate(root, atom, &hosts, 100_000).ok()?.expression
    }

    #[inline]
    pub fn simplified(&mut self, root: ExprId) -> ExprId {
        self.model.graph.rewrite(&[root], |graph, op, _| simplify(graph, op))[0]
    }
}
