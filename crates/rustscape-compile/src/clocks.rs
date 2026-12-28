//! A model in which each equation has a clock of its own.
//!
//! Whoever wants to know what an equation that contains the time contributes
//! must tell it from the others. In the reduced equations that is not possible
//! any more: a voltage that alternates has been put where it is used. If the time
//! is an input of its own in each equation of the model, it keeps its name.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use rustscape_ir::{ExprId, Graph, Op, Shape, Variable, VariableId, VariableKind};
use rustscape_units::Unit;

use crate::compiled::{CompiledModel, structural_conditions};
use crate::scalar::{Base, Input, InputDerivative, Scalar, Symbol, SymbolId, SymbolKind};

/// The time as one equation of a model sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// Has the value of the time. Its first derivative is one, and higher ones
    /// are zero.
    pub symbol: SymbolId,
    /// The position of the equation in the model.
    pub equation: usize,
}

/// Whether the value of an expression follows the time between events.
fn follows_time(graph: &Graph, root: ExprId) -> bool {
    let mut seen = HashSet::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        match graph.op(id) {
            Op::Time => return true,
            Op::Select(_, yes, no) => pending.extend([*yes, *no]),
            op => op.each_operand(|operand| pending.push(operand)),
        }
    }
    false
}

impl CompiledModel {
    /// The same model with a clock for each equation that contains the time, or
    /// `None` if there is no such equation. Symbols of the model keep their
    /// numbers; those of the clocks come after them.
    ///
    /// It is meant for the equations between events: its runtime and its events
    /// still use the time itself.
    #[must_use]
    pub fn with_clocks(&self) -> Option<(Self, Vec<Clock>)> {
        let old = &self.base;
        let mut clocks: BTreeMap<usize, Clock> = BTreeMap::new();
        let mut model = old.model.clone();
        let (mut graph, mut symbols) = (old.graph.clone(), old.symbols.clone());
        let mut equations: Vec<Scalar> = old.equations.clone();
        for scalar in &mut equations {
            let Some(source) = scalar.source.filter(|_| follows_time(&graph, scalar.residual))
            else {
                continue;
            };
            let clock = *clocks.entry(source).or_insert_with(|| {
                let place = u32::try_from(model.variables.len()).unwrap_or(u32::MAX);
                let variable = VariableId::from_index(place);
                let equation = &model.equations[source];
                let (name, origin) = (format!("time#{source}"), equation.origin.clone());
                model.variables.push(Variable {
                    name: name.clone(),
                    unit: Unit::one(),
                    shape: Shape::SCALAR,
                    kind: VariableKind::Input,
                    nominal: Some(1.0),
                    bounds: None,
                    initial: None,
                    origin: origin.clone(),
                });
                let derivative = Some(InputDerivative::Supplied);
                let input = Input { name, origin, derivative };
                let kind = SymbolKind::Input;
                let symbol = symbols.add(Symbol { variable, element: 0, order: 0, kind }, input);
                Clock { symbol, equation: source }
            });
            let mut known: HashMap<ExprId, ExprId> = HashMap::new();
            let time = graph.time();
            known.insert(time, clock.symbol.expr(&mut graph));
            // Conditions are held between events and may ask for the time itself.
            for id in graph.reachable(&[scalar.residual]) {
                if let Op::Select(condition, ..) = graph.op(id) {
                    known.insert(*condition, *condition);
                }
            }
            scalar.residual = graph.rewrite_again(scalar.residual, &mut known, |_, _| None);
        }
        if clocks.is_empty() {
            return None;
        }
        let base = Arc::new(Base {
            model,
            graph,
            symbols,
            equations,
            alternatives: old.alternatives.clone(),
            chart_conditions: old.chart_conditions.clone(),
            runtime: old.runtime.clone(),
            adjustable: old.adjustable.clone(),
        });
        let conditions = structural_conditions(&base);
        let own = Self {
            base,
            settings: self.settings,
            conditions,
            phasors: self.phasors.clone(),
            modes: Mutex::new(BTreeMap::new()),
        };
        Some((own, clocks.into_values().collect()))
    }
}
