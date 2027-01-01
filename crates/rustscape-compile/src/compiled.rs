//! Compiling a model and choosing among its modes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{BinaryOp, Diagnostic, Equation, ExprId, Graph, Model, Op, UnaryOp};
use rustscape_units::Unit;

use crate::fold::simplify;
use crate::hybrid::is_chart_condition;
use crate::phasor::{self, Phasor, Phasors};
use crate::runtime::{NominalSource, Runtime};
use crate::scalar::{Base, InputDerivative, Scalar, Symbol, SymbolId, SymbolKind};
use crate::statistics::Entry;
use crate::system::{Settings, System, analyse};
use crate::whole::Whole;

/// How to compile a model.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// Names of parameters that may change without compiling again.
    pub adjustable: Vec<String>,
    /// Whether to reduce simultaneous equations to a few iterated unknowns.
    pub tearing: bool,
    /// Whether flows left open by parallel paths without resistance are shared
    /// between them. Otherwise they are an error.
    pub share_flows: bool,
    /// How close to singular a choice of states may be, relative to typical
    /// values, before the system switches to projection.
    ///
    /// A single time step must not cross this zone, or the solution can leave
    /// a singular point in the wrong direction. Projection is correct
    /// everywhere, only slower, so a wide zone is the safe choice.
    pub pivot_tolerance: f64,
    /// What is known about the time derivatives of inputs. An input that is not
    /// listed may only be used where its derivative is not needed.
    pub input_derivatives: BTreeMap<String, InputDerivative>,
    /// Typical sizes for variables that declare none, by unit.
    pub nominals: Vec<(f64, Unit)>,
    /// Rewrites everything that alternates with one frequency as slowly
    /// changing amplitudes, if given.
    pub phasor: Option<Phasor>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            adjustable: Vec::new(),
            tearing: true,
            share_flows: true,
            pivot_tolerance: 0.05,
            input_derivatives: BTreeMap::new(),
            nominals: Vec::new(),
            phasor: None,
        }
    }
}

/// The truth of each condition that decides the structure of a model, or
/// `None` where it does not matter because of the others.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mode(Vec<Option<bool>>);

impl Mode {
    /// The truth of each entry of [`CompiledModel::conditions`].
    #[must_use]
    pub fn truth(&self) -> &[Option<bool>] {
        &self.0
    }
}

type Outcome = Result<Arc<System>, Vec<Diagnostic>>;

/// A model prepared for solving.
///
/// It can be shared between threads. Systems for new modes are added as they
/// are reached.
#[derive(Debug)]
pub struct CompiledModel {
    pub(crate) base: Arc<Base>,
    pub(crate) settings: Settings,
    pub(crate) conditions: Vec<ExprId>,
    pub(crate) phasors: Option<Phasors>,
    pub(crate) modes: Mutex<BTreeMap<Mode, Outcome>>,
}

/// Prepares a model.
///
/// # Errors
///
/// Fails if an adjustable parameter does not exist or decides the shape of the
/// model. Problems with the equations are reported by
/// [`CompiledModel::system`], because they can differ between modes. With
/// [`Options::phasor`], fails if the model is not suited for amplitudes.
pub fn compile(model: &Model, options: &Options) -> Result<CompiledModel, Vec<Diagnostic>> {
    let (base, phasors) = match &options.phasor {
        None => (Base::new(model, options)?, None),
        Some(phasor) => {
            let (model, phasors) = phasor::transform(model, phasor, options)?;
            (Base::new(&model, options)?, Some(phasors))
        }
    };
    let base = Arc::new(base);
    let conditions = structural_conditions(&base);
    let settings = Settings {
        tearing: options.tearing,
        share_flows: options.share_flows,
        pivot_tolerance: options.pivot_tolerance,
        switches: !conditions.is_empty(),
    };
    Ok(CompiledModel { base, settings, conditions, phasors, modes: Mutex::new(BTreeMap::new()) })
}

/// Conditions that choose between expressions with different unknowns. Other
/// conditionals can stay in the equations.
///
/// So can those with a quiet condition where the equation gives the value of an
/// unknown: it has this unknown in either case. A model of a transistor has
/// many, and a system for every combination would take too long.
pub(crate) fn structural_conditions(base: &Base) -> Vec<ExprId> {
    let graph = &base.graph;
    let (explicit, others): (Vec<ExprId>, Vec<ExprId>) =
        base.equations.iter().map(|e| e.residual).partition(|root| is_explicit(base, *root));
    let mut conditions = Vec::new();
    let mut unknowns = HashMap::new();
    for (roots, calm) in [(others, false), (explicit, true)] {
        for id in graph.reachable(&roots) {
            if !unknowns.contains_key(&id) {
                let own = unknowns_of(base, id, &unknowns);
                unknowns.insert(id, own);
            }
            if let Op::Select(condition, yes, no) = *graph.op(id) {
                let quiet = matches!(graph.op(condition), Op::Unary(UnaryOp::Quiet, _));
                if !(calm && quiet)
                    && unknowns[&yes] != unknowns[&no]
                    && !conditions.contains(&condition)
                {
                    conditions.push(condition);
                }
            }
        }
    }
    // Every mode of a chart gets a system of its own.
    for &condition in base.chart_conditions.iter().flatten() {
        if !conditions.contains(&condition) {
            conditions.push(condition);
        }
    }
    conditions
}

/// The unknowns of an expression in order, from those of its operands. Most
/// expressions share the list with one of them.
fn unknowns_of(
    base: &Base,
    id: ExprId,
    known: &HashMap<ExprId, Rc<Vec<SymbolId>>>,
) -> Rc<Vec<SymbolId>> {
    let op = base.graph.op(id);
    let own = SymbolId::of(op).filter(|id| base.symbols.is_unknown(*id));
    let mut result = Rc::new(own.into_iter().collect::<Vec<_>>());
    for operand in op.operands() {
        let other = &known[&operand];
        if result.is_empty() {
            result = Rc::clone(other);
        } else if !Rc::ptr_eq(&result, other)
            && other.iter().any(|symbol| result.binary_search(symbol).is_err())
        {
            let mut both = [&result[..], &other[..]].concat();
            both.sort_unstable();
            both.dedup();
            result = if both.len() == other.len() { Rc::clone(other) } else { Rc::new(both) };
        }
    }
    result
}

/// Whether an equation has an unknown alone on one side.
fn is_explicit(base: &Base, residual: ExprId) -> bool {
    let graph = &base.graph;
    let Op::Binary(BinaryOp::Subtract, left, right) = *graph.op(residual) else { return false };
    let mut sides = [(left, right), (right, left)].into_iter();
    sides.any(|(alone, other)| {
        let own = SymbolId::of(graph.op(alone)).filter(|id| base.symbols.is_unknown(*id));
        own.is_some_and(|own| !base.symbols.unknowns(graph, other).contains(&own))
    })
}

impl Base {
    /// The conditionals of the equations, as a source of events.
    pub(crate) fn condition_entries(&self) -> Vec<Entry> {
        let mut seen = HashSet::new();
        let mut entries = Vec::new();
        for equation in &self.equations {
            let Some(source) = equation.source.map(|source| &self.model.equations[source]) else {
                continue;
            };
            for id in self.graph.reachable(&[equation.residual]) {
                if let Op::Select(condition, ..) = self.graph.op(id)
                    && !is_chart_condition(self, *condition)
                    && seen.insert(*condition)
                {
                    entries.push(Entry {
                        name: format!("conditional in {}", source.owner),
                        origin: source.origin.clone(),
                    });
                }
            }
        }
        entries
    }
}

/// Writes `mod(a, b)` as `a - b*k` with the whole number `k` of times that `b`
/// fits, which the solver can hold during a step. The remainder itself supplies
/// this number, because it knows about multiples that rounding hides.
pub(crate) fn counted(graph: &mut Graph, op: &Op) -> Option<ExprId> {
    let Op::Binary(op @ BinaryOp::Modulo, a, b) = *op else { return None };
    // The remainder by zero is the number itself.
    let fixed = graph.as_constant(b).is_some_and(|b| b != 0.0);
    let test = (!fixed).then(|| {
        let zero = graph.constant(0.0);
        let test = graph.binary(BinaryOp::Equal, b, zero);
        graph.unary(UnaryOp::Quiet, test)
    });
    let one = graph.constant(1.0);
    let divisor = test.map_or(b, |test| graph.select(test, one, b));
    let remainder = graph.binary(op, a, b);
    let whole = graph.binary(BinaryOp::Subtract, a, remainder);
    let quotient = graph.binary(BinaryOp::Divide, whole, divisor);
    let half = graph.constant(0.5);
    let shifted = graph.binary(BinaryOp::Add, quotient, half);
    let count = graph.unary(UnaryOp::Floor, shifted);
    let whole = graph.binary(BinaryOp::Multiply, b, count);
    Some(graph.binary(BinaryOp::Subtract, a, whole))
}

impl CompiledModel {
    /// The model, including equations made from operators.
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.base.model
    }

    /// What the variables stand for, if the model was compiled with
    /// [`Options::phasor`].
    #[must_use]
    pub fn phasors(&self) -> Option<&Phasors> {
        self.phasors.as_ref()
    }

    /// The graph that holds the conditions.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.base.graph
    }

    /// The residuals of all modes together, in the graph of the conditions.
    #[must_use]
    pub fn residuals(&self) -> Vec<ExprId> {
        self.base.equations.iter().map(|equation| equation.residual).collect()
    }

    /// The equation of the model behind one of [`CompiledModel::residuals`]. If
    /// it depends on the mode of a chart, this is the equation of its first
    /// mode. `None` if the compiler added it.
    #[must_use]
    pub fn equation_behind(&self, residual: usize) -> Option<&Equation> {
        let source = self.base.equations.get(residual)?.source?;
        self.base.model.equations.get(source)
    }

    /// The symbol at a position in [`Point::symbols`](crate::Point::symbols).
    ///
    /// # Panics
    ///
    /// Panics if there is no such symbol.
    #[must_use]
    pub fn symbol_at(&self, position: usize) -> SymbolId {
        assert!(position < self.symbol_count(), "no symbol at this position");
        SymbolId::new(position)
    }

    /// Conditions that decide the structure. Their symbols are valid in every
    /// system of the model.
    #[must_use]
    pub fn conditions(&self) -> &[ExprId] {
        &self.conditions
    }

    /// What a simulation needs besides the equations.
    #[must_use]
    pub fn runtime(&self) -> &Runtime {
        &self.base.runtime
    }

    /// Number of symbols that exist in every mode.
    #[must_use]
    pub fn symbol_count(&self) -> usize {
        self.base.symbols.list.len()
    }

    /// What a symbol stands for.
    #[must_use]
    pub fn symbol_info(&self, id: SymbolId) -> Symbol {
        self.base.symbols.get(id)
    }

    /// The name of a symbol, such as `r.i` or `der(x)`.
    #[must_use]
    pub fn name(&self, id: SymbolId) -> String {
        self.base.symbols.name(&self.base.model, id)
    }

    /// The typical size of a variable in SI units, and where it comes from.
    #[must_use]
    pub fn scaling(&self, id: SymbolId) -> (f64, NominalSource) {
        let variable = self.base.symbols.get(id).variable.index();
        let size = self.base.model.variables[variable].nominal.unwrap_or(1.0);
        let source = self.base.runtime.nominal_sources.get(variable);
        (size, source.copied().unwrap_or(NominalSource::Unit))
    }

    /// Names and default values, in SI units, of the adjustable parameters.
    /// [`Point::parameters`](crate::Point::parameters) has the same order.
    #[must_use]
    pub fn adjustable(&self) -> &[(String, f64)] {
        &self.base.adjustable
    }

    /// Finds a scalar variable, or one element of an array in row order.
    #[must_use]
    pub fn symbol(&self, name: &str, element: u32) -> Option<SymbolId> {
        let id = self.base.model.variable(name)?;
        let count = self.base.model.variables[id.index()].shape.count();
        ((element as usize) < count).then(|| self.base.symbols.find(id, element))
    }

    /// Whether a symbol is an unknown of the equations.
    #[must_use]
    pub fn is_unknown(&self, id: SymbolId) -> bool {
        self.base.symbols.get(id).kind == SymbolKind::Unknown
    }

    /// Determines the mode. `is_true` evaluates one condition and is asked only
    /// about those that matter.
    pub fn mode(&self, mut is_true: impl FnMut(&Graph, ExprId) -> bool) -> Mode {
        let graph = &self.base.graph;
        let mut truth = vec![None; self.conditions.len()];
        if self.conditions.is_empty() {
            return Mode(truth);
        }
        let mut seen = HashSet::new();
        let mut pending: Vec<ExprId> =
            self.base.equations.iter().rev().map(|e| e.residual).collect();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Op::Select(condition, yes, no) = *graph.op(id)
                && let Some(index) = self.conditions.iter().position(|c| *c == condition)
            {
                let chosen = *truth[index].get_or_insert_with(|| is_true(graph, condition));
                pending.push(if chosen { yes } else { no });
                continue;
            }
            pending.extend(graph.op(id).operands());
        }
        Mode(truth)
    }

    /// The system for a mode, analysed on first use.
    ///
    /// # Errors
    ///
    /// Explains why the equations of this mode cannot be solved.
    pub fn system(&self, mode: &Mode) -> Result<Arc<System>, Vec<Diagnostic>> {
        let mut modes = self.modes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = modes.get(mode) {
            return outcome.clone();
        }
        let outcome = self.analyse(mode);
        modes.insert(mode.clone(), outcome.clone());
        outcome
    }

    /// How many modes have been analysed.
    #[must_use]
    pub fn modes_analysed(&self) -> usize {
        self.modes.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// The residuals of the equations that hold in a mode, before any of them
    /// was replaced or differentiated. The symbols are those of the model.
    #[must_use]
    pub fn equations(&self, mode: &Mode) -> (Graph, Vec<ExprId>) {
        let source = &self.base.graph;
        let roots: Vec<ExprId> = self.base.equations.iter().map(|e| e.residual).collect();
        let mut graph = Graph::default();
        let roots = graph.rewrite_from(source, &roots, |graph, op, old| {
            if let (Op::Select(condition, ..), Op::Select(_, yes, no)) = (source.op(old), op)
                && let Some(index) = self.conditions.iter().position(|c| c == condition)
            {
                return Some(if mode.0[index] == Some(true) { *yes } else { *no });
            }
            simplify(graph, op).or_else(|| counted(graph, op))
        });
        (graph, roots)
    }

    /// The equations of all modes together, for solvers that cannot choose
    /// another system while they run.
    ///
    /// # Errors
    ///
    /// Explains why the equations cannot determine all unknowns.
    pub fn whole(&self) -> Result<Whole, Vec<Diagnostic>> {
        Whole::new(&self.base, self.settings.share_flows)
    }

    /// The number of the active mode of each chart, in the order of the model.
    #[must_use]
    pub fn active_modes(&self, mode: &Mode) -> Vec<usize> {
        self.base.active_modes(|id| {
            let index = self.conditions.iter().position(|condition| *condition == id)?;
            mode.0.get(index).copied().flatten()
        })
    }

    /// For each of the [equations](Self::equations) in a mode, the position of
    /// the model equation it comes from. Equations that belong to an operator
    /// have none.
    #[must_use]
    pub fn sources(&self, mode: &Mode) -> Vec<Option<usize>> {
        let base = &self.base;
        let active = self.active_modes(mode);
        let source = |(index, equation): (usize, &Scalar)| {
            let own = base.alternatives.get(&index).map(|a| a.sources[active[a.chart]]);
            own.or(equation.source)
        };
        base.equations.iter().enumerate().map(source).collect()
    }

    /// The chart whose active mode a condition asks for.
    pub(crate) fn chart_of_conditions(&self) -> HashMap<ExprId, usize> {
        let charts = self.base.chart_conditions.iter().enumerate();
        charts.flat_map(|(chart, list)| list.iter().map(move |id| (*id, chart))).collect()
    }

    fn analyse(&self, mode: &Mode) -> Outcome {
        let base = &self.base;
        let (graph, roots) = self.equations(mode);
        let active = self.active_modes(mode);
        let sources = self.sources(mode);
        let equations: Vec<Scalar> = roots
            .into_iter()
            .zip(sources)
            .map(|(residual, source)| Scalar { residual, source })
            .collect();
        analyse(base, graph, &equations, self.settings)
            .map_err(|messages| base.describe_modes(&active, messages))
    }
}
