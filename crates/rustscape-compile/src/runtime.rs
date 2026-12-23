//! What a simulation needs besides the equations.

use std::collections::BTreeMap;

use rustscape_ir::{ExprId, Origin, Priority, Table};

use crate::scalar::SymbolId;

/// Where the typical size of a variable comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NominalSource {
    /// It was declared for the variable.
    Variable,
    /// The table in the compiler options has an entry for its unit.
    Table,
    /// It is one of the variable's unit, expressed in SI base units.
    Unit,
}

/// A wanted initial value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    /// The variable, which can be of any kind.
    pub symbol: SymbolId,
    /// The value.
    pub value: ExprId,
    /// How strongly it is wanted.
    pub priority: Priority,
}

/// Assignments made together at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct EventPlan {
    /// The assignments are made when this becomes true, or at the start if
    /// there is no condition.
    pub condition: Option<ExprId>,
    /// Discrete symbols and their new values.
    pub updates: Vec<(SymbolId, ExprId)>,
    /// Where the event was written.
    pub origin: Origin,
}

/// An integral with its value at the start and after a reset.
#[derive(Debug, Clone, PartialEq)]
pub struct IntegralPlan {
    /// The value of the integral.
    pub output: SymbolId,
    /// The value it starts from.
    pub initial: ExprId,
    /// It starts again when this becomes true.
    pub reset: Option<ExprId>,
    /// Where the integral was written.
    pub origin: Origin,
}

/// When a condition must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// At the start and during the whole run.
    Always,
    /// Only for the values a run starts from.
    Start,
    /// When the event at this position makes its assignments.
    Event(usize),
    /// When the integral at this position starts again.
    Reset(usize),
}

/// What a condition is about.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    /// The assertion at this position in the model.
    Assertion(usize),
    /// A query must stay within its table.
    Query {
        /// Position in the queries of the model.
        index: usize,
        /// The table.
        table: Table,
        /// The coordinates that are looked up.
        point: Vec<ExprId>,
    },
}

/// A condition that must hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// What must be true.
    pub condition: ExprId,
    /// When it must be true.
    pub stage: Stage,
    /// Whether it depends only on parameters.
    pub fixed: bool,
    /// What it is about.
    pub subject: Subject,
}

impl Runtime {
    /// Every expression.
    pub(crate) fn expressions(&self) -> Vec<ExprId> {
        let events = self.events.iter().flat_map(|event| {
            event.condition.into_iter().chain(event.updates.iter().map(|(_, value)| *value))
        });
        let integrals = self.integrals.iter().flat_map(|i| i.reset.into_iter().chain([i.initial]));
        let start = self.initial_equations.iter().map(|(residual, _)| *residual);
        let checks = self.checks.iter().flat_map(|check| {
            let point = match &check.subject {
                Subject::Query { point, .. } => point.as_slice(),
                Subject::Assertion(_) => &[],
            };
            point.iter().copied().chain([check.condition])
        });
        events.chain(integrals).chain(start).chain(checks).collect()
    }
}

/// Everything a simulation needs besides the equations. All expressions are in
/// the graph of the [`CompiledModel`](crate::CompiledModel).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Runtime {
    /// Wanted initial values.
    pub targets: Vec<Target>,
    /// Expressions that are zero at the start, with their position in the
    /// initial equations of the model.
    pub initial_equations: Vec<(ExprId, usize)>,
    /// Events in the order of the model.
    pub events: Vec<EventPlan>,
    /// Integrals in the order of the model.
    pub integrals: Vec<IntegralPlan>,
    /// Conditions that must hold. Ignored assertions are left out.
    pub checks: Vec<Check>,
    /// Results of operators that look at the past.
    pub past: Vec<(SymbolId, Origin)>,
    /// The symbol that receives the value of each input.
    pub inputs: BTreeMap<String, SymbolId>,
    /// Where the typical size of each model variable comes from.
    pub(crate) nominal_sources: Vec<NominalSource>,
}
