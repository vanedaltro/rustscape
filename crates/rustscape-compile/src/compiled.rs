//! Compiling a model and choosing among its modes.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Diagnostic, ExprId, Graph, Model, Op};

use crate::fold::simplify;
use crate::scalar::{Base, Scalar, SymbolId, SymbolKind};
use crate::statistics::Entry;
use crate::system::{Settings, System, analyse};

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
}

impl Default for Options {
    fn default() -> Self {
        Self { adjustable: Vec::new(), tearing: true, share_flows: true, pivot_tolerance: 0.05 }
    }
}

/// The truth of each condition that decides the structure of a model, or
/// `None` where it does not matter because of the others.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Mode(Vec<Option<bool>>);

type Outcome = Result<Arc<System>, Vec<Diagnostic>>;

/// A model prepared for solving.
///
/// It can be shared between threads. Systems for new modes are added as they
/// are reached.
#[derive(Debug)]
pub struct CompiledModel {
    base: Arc<Base>,
    settings: Settings,
    conditions: Vec<ExprId>,
    modes: Mutex<BTreeMap<Mode, Outcome>>,
}

/// Prepares a model.
///
/// # Errors
///
/// Fails if an adjustable parameter does not exist or decides the shape of the
/// model. Problems with the equations are reported by
/// [`CompiledModel::system`], because they can differ between modes.
pub fn compile(model: &Model, options: &Options) -> Result<CompiledModel, Vec<Diagnostic>> {
    let base = Arc::new(Base::new(model, &options.adjustable)?);
    let conditions = structural_conditions(&base);
    let settings = Settings {
        tearing: options.tearing,
        share_flows: options.share_flows,
        pivot_tolerance: options.pivot_tolerance,
    };
    Ok(CompiledModel { base, settings, conditions, modes: Mutex::new(BTreeMap::new()) })
}

/// Conditions that choose between expressions with different unknowns. Other
/// conditionals can stay in the equations.
fn structural_conditions(base: &Base) -> Vec<ExprId> {
    let roots: Vec<ExprId> = base.equations.iter().map(|e| e.residual).collect();
    let mut conditions = Vec::new();
    for id in base.graph.reachable(&roots) {
        if let Op::Select(condition, yes, no) = *base.graph.op(id) {
            let unknowns = |side| base.symbols.unknowns(&base.graph, side);
            if unknowns(yes) != unknowns(no) && !conditions.contains(&condition) {
                conditions.push(condition);
            }
        }
    }
    conditions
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

impl CompiledModel {
    /// The model, including equations made from operators.
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.base.model
    }

    /// The graph that holds the conditions.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.base.graph
    }

    /// Conditions that decide the structure. Their symbols are valid in every
    /// system of the model.
    #[must_use]
    pub fn conditions(&self) -> &[ExprId] {
        &self.conditions
    }

    /// Conditions that trigger events, in the order of the model's events.
    #[must_use]
    pub fn triggers(&self) -> &[ExprId] {
        &self.base.triggers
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

    fn analyse(&self, mode: &Mode) -> Outcome {
        let source = &self.base.graph;
        let roots: Vec<ExprId> = self.base.equations.iter().map(|e| e.residual).collect();
        let mut graph = Graph::default();
        let roots = graph.rewrite_from(source, &roots, |graph, op, old| {
            if let (Op::Select(condition, ..), Op::Select(_, yes, no)) = (source.op(old), op)
                && let Some(index) = self.conditions.iter().position(|c| c == condition)
            {
                return Some(if mode.0[index] == Some(true) { *yes } else { *no });
            }
            simplify(graph, op)
        });
        let equations: Vec<Scalar> = self
            .base
            .equations
            .iter()
            .zip(roots)
            .map(|(equation, residual)| Scalar { residual, ..*equation })
            .collect();
        analyse(&self.base, graph, &equations, self.settings)
    }
}
