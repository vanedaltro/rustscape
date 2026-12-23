//! Collects the conditions that are watched while a model runs.

use std::collections::{HashMap, HashSet};

use rustscape_ir::{
    Action, Assertion, BinaryOp, Diagnostic, ExprId, Graph, Op, Operator, Severity, Shape, UnaryOp,
};

use crate::runtime::{Check, Stage, Subject};
use crate::scalar::{Base, SymbolId};

/// When an expression matters: always, or while a condition holds.
type Demand = Option<ExprId>;

/// Finds out when each expression below `roots` matters. The side of a
/// conditional that is not chosen does not.
fn demands(graph: &mut Graph, roots: &[ExprId]) -> HashMap<ExprId, Demand> {
    let mut demands: HashMap<ExprId, Demand> = roots.iter().map(|root| (*root, None)).collect();
    // Operands come before what uses them, so this visits users first.
    for id in graph.reachable(roots).into_iter().rev() {
        let own = demands.get(&id).copied().flatten();
        let op = graph.op(id).clone();
        let not = |graph: &mut Graph, a| graph.unary(UnaryOp::Not, a);
        let uses: Vec<(ExprId, Demand)> = match op {
            Op::Select(condition, yes, no) => {
                let otherwise = not(graph, condition);
                vec![(condition, None), (yes, Some(condition)), (no, Some(otherwise))]
            }
            Op::Binary(BinaryOp::And, a, b) => vec![(a, None), (b, Some(a))],
            Op::Binary(BinaryOp::Or, a, b) => {
                let otherwise = not(graph, a);
                vec![(a, None), (b, Some(otherwise))]
            }
            op => op.operands().into_iter().map(|operand| (operand, None)).collect(),
        };
        for (operand, further) in uses {
            let new = match (own, further) {
                (Some(own), Some(further)) => Some(graph.binary(BinaryOp::And, own, further)),
                (own, further) => own.or(further),
            };
            let merged = match (demands.get(&operand).copied(), new) {
                (None, new) => new,
                (Some(None), _) | (_, None) => None,
                (Some(Some(old)), Some(new)) if old == new => Some(old),
                (Some(Some(old)), Some(new)) => Some(graph.binary(BinaryOp::Or, old, new)),
            };
            demands.insert(operand, merged);
        }
    }
    demands
}

impl Base {
    /// The expressions that are evaluated in each stage of a run.
    fn evaluated(&mut self) -> Vec<(Stage, Vec<ExprId>)> {
        let charts = self.in_active_modes();
        let model = &self.model;
        // The equations of charts are listed too, but hold only in their mode.
        let own: HashSet<usize> =
            self.alternatives.values().flat_map(|a| a.sources.iter().copied()).collect();
        let equations = model.equations.iter().enumerate().filter(|(k, _)| !own.contains(k));
        let mut always: Vec<ExprId> = equations.map(|(_, e)| e.residual).collect();
        always.extend(charts);
        always.extend(model.parameters.iter().filter_map(|parameter| parameter.value));
        let mut start: Vec<ExprId> = model.initial_equations.iter().map(|e| e.residual).collect();
        start.extend(model.variables.iter().filter_map(|v| v.initial).map(|i| i.value));
        for assertion in model.assertions.iter().filter(|a| a.action != Action::Ignore) {
            let list = if assertion.only_at_start { &mut start } else { &mut always };
            list.push(assertion.condition);
        }
        for instance in &model.operators {
            match &instance.operator {
                // These have become equations.
                Operator::Integral { .. } | Operator::Laplace { .. } => {}
                // The history matters only for times before the start.
                Operator::Delay { input, delay, maximum, .. } => {
                    always.extend([*input, *delay]);
                    always.extend(maximum);
                }
                operator => always.extend(operator.operands()),
            }
        }
        let mut stages = Vec::new();
        for (index, event) in model.events.iter().enumerate() {
            always.extend(event.trigger.operands());
            let values = event.updates.iter().map(|(_, value)| *value).collect();
            stages.push((Stage::Event(index), values));
        }
        for (chart, modes) in model.charts.iter().map(|chart| &chart.modes).enumerate() {
            for (mode, entry) in modes.iter().map(|mode| &mode.entry).enumerate() {
                let values = entry.iter().map(|(_, value)| *value).collect();
                stages.push((Stage::Entry(chart, mode), values));
            }
        }
        for chart in &model.charts {
            start.extend(chart.initial.iter().map(|(_, condition)| *condition));
        }
        // Integrals over a moving window count, but have no reset.
        let integrals = model.operators.iter().filter_map(|instance| match instance.operator {
            Operator::Integral { initial, reset, .. } => Some(Some((initial, reset))),
            Operator::MovingIntegral { .. } => Some(None),
            _ => None,
        });
        for (index, integral) in integrals.enumerate() {
            let Some((initial, reset)) = integral else { continue };
            start.push(initial);
            always.extend(reset);
            stages.push((Stage::Reset(index), vec![initial]));
        }
        stages.insert(0, (Stage::Always, always));
        stages.insert(1, (Stage::Start, start));
        stages
    }

    /// The equations and transitions of all charts, each with the condition
    /// that its mode is active.
    fn in_active_modes(&mut self) -> Vec<ExprId> {
        let mut roots = Vec::new();
        for chart in &self.model.charts {
            let graph = &mut self.model.graph;
            let active = graph.variable(chart.active, Shape::SCALAR);
            let zero = graph.constant(0.0);
            let mut only = |mode: usize, expression: ExprId| {
                let number = graph.constant(f64::from(u32::try_from(mode).unwrap_or(u32::MAX)));
                let here = graph.binary(BinaryOp::Equal, active, number);
                for element in graph.elements(expression) {
                    roots.push(graph.select(here, element, zero));
                }
            };
            for (number, mode) in chart.modes.iter().enumerate() {
                for equation in &mode.equations {
                    only(number, equation.residual);
                }
            }
            for transition in &chart.transitions {
                only(transition.from.index(), transition.condition);
            }
        }
        roots
    }

    /// The past before the start is read at times that no check covers, so a
    /// table there must have values everywhere.
    fn check_histories(&self) -> Result<(), Vec<Diagnostic>> {
        for instance in &self.model.operators {
            let Operator::Delay { history: Some(history), .. } = &instance.operator else {
                continue;
            };
            let reachable = self.model.graph.reachable(&[*history]);
            if let Some(query) = self.model.queries.iter().find(|q| reachable.contains(&q.lookup)) {
                return Err(vec![
                    Diagnostic::new(
                        Severity::Error,
                        "the history of a delay cannot use a table that ends at its data",
                    )
                    .at(&query.origin, "this table is looked up")
                    .at(&instance.origin, "for the history of this delay")
                    .help("choose linear or nearest extrapolation for this table"),
                ]);
            }
        }
        Ok(())
    }

    /// Describes an assertion that fails whatever happens, for example because
    /// a parameter is outside its range.
    fn never_holds(&self, assertion: &Assertion) -> Diagnostic {
        let owner = if assertion.owner.is_empty() { &self.model.name } else { &assertion.owner };
        let text = match assertion.message.as_str() {
            "" => "assertion violated".to_owned(),
            message => format!("assertion violated: {message}"),
        };
        let place = match self.model.expression_text(assertion.condition) {
            Some(condition) => format!("`{owner}` requires {condition}"),
            None => format!("in `{owner}`"),
        };
        Diagnostic::new(Severity::Error, text).at(&assertion.origin, place)
    }

    /// Prepares assertions and the limits of tables. An assertion that can
    /// never hold is an error.
    pub(crate) fn plan_checks(&mut self, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        let mut violated = Vec::new();
        for (index, assertion) in self.model.assertions.clone().into_iter().enumerate() {
            if assertion.action == Action::Ignore {
                continue;
            }
            let stage = if assertion.only_at_start { Stage::Start } else { Stage::Always };
            let condition = self.import(&[assertion.condition], parameters)?[0];
            if assertion.action == Action::Error && self.graph.as_constant(condition) == Some(0.0) {
                violated.push(self.never_holds(&assertion));
            }
            self.add_check(condition, stage, Subject::Assertion(index));
        }
        if !violated.is_empty() {
            return Err(violated);
        }
        if self.model.queries.is_empty() {
            return Ok(());
        }
        self.check_histories()?;
        let mut stages = Vec::new();
        for (stage, roots) in self.evaluated() {
            stages.push((stage, demands(&mut self.model.graph, &roots)));
        }
        for (index, query) in self.model.queries.clone().into_iter().enumerate() {
            let Op::Lookup(table, _, point) = self.model.graph.op(query.lookup).clone() else {
                continue;
            };
            let count = self.model.graph.shape(query.lookup).count();
            let parts: Vec<Vec<ExprId>> =
                point.iter().map(|part| self.model.graph.elements(*part)).collect();
            for (stage, demands) in &stages {
                let Some(demand) = demands.get(&query.lookup).copied() else { continue };
                for element in 0..count {
                    let pick = |list: &Vec<ExprId>| list[if list.len() == 1 { 0 } else { element }];
                    let mut roots: Vec<ExprId> = parts.iter().map(pick).collect();
                    let graph = &mut self.model.graph;
                    let mut condition = graph.inside(table, roots.clone());
                    if let Some(demand) = demand {
                        let idle = graph.unary(UnaryOp::Not, demand);
                        condition = graph.binary(BinaryOp::Or, idle, condition);
                    }
                    roots.push(condition);
                    let table = graph.table(table).clone();
                    let mut point = self.import(&roots, parameters)?;
                    let condition = point.pop().unwrap_or(condition);
                    self.add_check(condition, *stage, Subject::Query { index, table, point });
                }
                if demand.is_none() && *stage == Stage::Always {
                    // The other stages would only find the same again.
                    break;
                }
            }
        }
        Ok(())
    }

    fn add_check(&mut self, condition: ExprId, stage: Stage, subject: Subject) {
        if self.graph.as_constant(condition).is_some_and(|value| value != 0.0) {
            return;
        }
        let fixed = self.graph.reachable(&[condition]).into_iter().all(|id| {
            let op = self.graph.op(id);
            SymbolId::of(op).is_none() && *op != Op::Time
        });
        self.runtime.checks.push(Check { condition, stage, fixed, subject });
    }
}
