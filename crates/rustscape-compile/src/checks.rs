//! Collects the conditions that are watched while a model runs.

use std::collections::{HashMap, HashSet};

use rustscape_ir::{
    Action, Assertion, BinaryOp, Diagnostic, ExprId, Graph, Op, Operator, Shape, UnaryOp,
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
        // Whoever adds up energies needs them at any time.
        always.extend(model.energies.iter().map(|term| term.value));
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
                // The history matters only until the delay has passed.
                Operator::Delay { input, delay, maximum, .. } => {
                    always.extend([*input, *delay]);
                    always.extend(maximum);
                }
                operator => always.extend(operator.operands()),
            }
        }
        let bounds = model.analog.step_bounds.iter().map(|bound| bound.longest);
        always.extend(
            bounds.chain(model.analog.noises.iter().flat_map(|n| n.kind.operands()).copied()),
        );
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
            Operator::Integral { initial, reset, .. } => {
                let restarts = model.analog.restarts.iter();
                let mut again = restarts.filter(|(id, _)| *id == instance.output).map(|(_, v)| *v);
                Some(Some((initial, reset, again.next_back().unwrap_or(initial))))
            }
            Operator::MovingIntegral { .. } => Some(None),
            _ => None,
        });
        for (index, integral) in integrals.enumerate() {
            let Some((initial, reset, again)) = integral else { continue };
            start.push(initial);
            always.extend(reset);
            stages.push((Stage::Reset(index), vec![again]));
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
                    Diagnostic::error(
                        "invalid-history",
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

    /// The parts of a condition that fail for every run. A condition on all
    /// elements of an array has one part for each, and most of them can hold.
    fn failed_parts(
        &mut self,
        condition: ExprId,
        parameters: &[ExprId],
    ) -> Result<Vec<ExprId>, Vec<Diagnostic>> {
        let (mut open, mut failed) = (vec![condition], Vec::new());
        while let Some(part) = open.pop() {
            if let Op::Binary(BinaryOp::And, left, right) = *self.model.graph.op(part) {
                let sides = self.import(&[right, left], parameters)?;
                let known = [right, left].into_iter().zip(sides);
                let fails = known.filter(|(_, side)| self.graph.as_constant(*side) == Some(0.0));
                open.extend(fails.map(|(part, _)| part));
            } else {
                failed.push(part);
            }
        }
        Ok(failed)
    }

    /// Describes an assertion that no run can satisfy, by its parts that fail.
    fn impossible(&self, assertion: &Assertion, parts: &[ExprId]) -> Diagnostic {
        let text = match assertion.message.as_str() {
            "" => "assertion violated".to_owned(),
            message => format!("assertion violated: {message}"),
        };
        let name = &self.model.name;
        let owner = if assertion.owner.is_empty() { name } else { &assertion.owner };
        // The first ones are enough to find the mistake.
        let shown: Option<Vec<String>> =
            parts.iter().take(3).map(|part| self.model.expression_text(*part)).collect();
        // Without a name, the condition was computed before, as in `0 > 1`.
        let named = |shown: &Vec<String>| {
            !shown.is_empty() && shown.iter().all(|text| text.contains(char::is_alphabetic))
        };
        let place = shown.filter(named).map_or_else(
            || format!("in `{owner}`"),
            |shown| format!("`{owner}` requires {}", shown.join(" and ")),
        );
        let message = Diagnostic::error("assertion", text).at(&assertion.origin, place);
        match parts.len().saturating_sub(3) {
            0 => message,
            more => message.help(format!("{more} more parts of the condition fail")),
        }
    }

    /// Prepares assertions and the limits of tables. Assertions about
    /// parameters that cannot be adjusted are decided here.
    pub(crate) fn plan_checks(&mut self, parameters: &[ExprId]) -> Result<(), Vec<Diagnostic>> {
        let mut errors = Vec::new();
        for (index, assertion) in self.model.assertions.clone().into_iter().enumerate() {
            if assertion.action == Action::Ignore {
                continue;
            }
            let stage = if assertion.only_at_start { Stage::Start } else { Stage::Always };
            let condition = self.import(&[assertion.condition], parameters)?[0];
            if assertion.action == Action::Error && self.graph.as_constant(condition) == Some(0.0) {
                let parts = self.failed_parts(assertion.condition, parameters)?;
                errors.push(self.impossible(&assertion, &parts));
            }
            self.add_check(condition, stage, Subject::Assertion(index));
        }
        if !errors.is_empty() {
            return Err(errors);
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
