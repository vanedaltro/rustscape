//! Collects the conditions that are watched while a model runs.

use std::collections::HashMap;

use rustscape_ir::{Action, BinaryOp, Diagnostic, ExprId, Graph, Op, Operator, Trigger, UnaryOp};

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
    fn evaluated(&self) -> Vec<(Stage, Vec<ExprId>)> {
        let model = &self.model;
        let mut always: Vec<ExprId> = model.equations.iter().map(|e| e.residual).collect();
        always.extend(model.parameters.iter().filter_map(|parameter| parameter.value));
        let mut start: Vec<ExprId> = model.initial_equations.iter().map(|e| e.residual).collect();
        start.extend(model.variables.iter().filter_map(|v| v.initial).map(|i| i.value));
        for assertion in model.assertions.iter().filter(|a| a.action != Action::Ignore) {
            let list = if assertion.only_at_start { &mut start } else { &mut always };
            list.push(assertion.condition);
        }
        for instance in &model.operators {
            // The others have become equations.
            if !matches!(instance.operator, Operator::Integral { .. } | Operator::Laplace { .. }) {
                always.extend(instance.operator.operands());
            }
        }
        let mut stages = Vec::new();
        for (index, event) in model.events.iter().enumerate() {
            if let Trigger::BecomesTrue(condition) = event.trigger {
                always.push(condition);
            }
            let values = event.updates.iter().map(|(_, value)| *value).collect();
            stages.push((Stage::Event(index), values));
        }
        let integrals = model.operators.iter().filter_map(|instance| match instance.operator {
            Operator::Integral { initial, reset, .. } => Some((initial, reset)),
            _ => None,
        });
        for (index, (initial, reset)) in integrals.enumerate() {
            start.push(initial);
            always.extend(reset);
            stages.push((Stage::Reset(index), vec![initial]));
        }
        stages.insert(0, (Stage::Always, always));
        stages.insert(1, (Stage::Start, start));
        stages
    }

    /// Prepares assertions and the limits of tables.
    pub(crate) fn plan_checks(&mut self, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        for (index, assertion) in self.model.assertions.clone().into_iter().enumerate() {
            if assertion.action == Action::Ignore {
                continue;
            }
            let stage = if assertion.only_at_start { Stage::Start } else { Stage::Always };
            let condition = self.import(&[assertion.condition], parameters)?[0];
            self.add_check(condition, stage, Subject::Assertion(index));
        }
        if self.model.queries.is_empty() {
            return Ok(());
        }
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
