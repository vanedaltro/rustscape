//! Counts what a run does and what interrupts it.

use std::collections::{BTreeMap, HashSet};
use std::time::Duration;

use rustscape_compile::{SymbolId, System};
use rustscape_ir::{ExprId, Graph, Model, Op, Origin, UnaryOp};

use crate::event::Cause;
use crate::profile::Shared;
use crate::signals::{Role, operands};
use crate::simulator::Simulator;
use crate::why::Failures;

/// How much work a run needed since its start.
///
/// The work done for steps that later failed counts as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunStatistics {
    /// Accepted steps.
    pub steps: u64,
    /// Steps that were computed but thrown away, because their error was too
    /// large, the equations could not be solved, or a delay did not fit.
    pub rejected_steps: u64,
    /// Iterations of Newton's method in steps and after events. The search for
    /// a consistent start uses other methods, which are not counted.
    pub newton_iterations: u64,
    /// Numerical factorisations of the matrix of the equations.
    pub factorisations: u64,
    /// Moments at which an event interrupted the integration.
    pub events: u64,
    /// Time spent in the simulator.
    pub elapsed: Duration,
}

/// A condition of the model and how often it caused an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSource {
    /// What happened, such as `the event on ...`.
    pub description: String,
    /// The component it belongs to; the name of the model for the outermost.
    pub component: String,
    /// Where it was written.
    pub origin: Origin,
    /// How often it caused an event.
    pub count: u64,
}

/// What a count belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Counted {
    Cause(Cause),
    /// A condition of the whole model.
    Signal(usize),
    /// A condition of the equations of one plan.
    Held(usize, usize),
    /// One of a plan that the solver passed without an event, by its place in
    /// [`Plan::passed_conditions`](crate::plan::Plan::passed_conditions).
    Passed(usize, usize),
}

/// Counts since the start.
#[derive(Debug, Clone, Default)]
pub(crate) struct Counts {
    pub attempts: u64,
    pub steps: u64,
    pub events: u64,
    pub elapsed: Duration,
    pub sources: BTreeMap<Counted, u64>,
    /// To whom all of this belongs, if somebody asked.
    pub shared: Option<Shared>,
    /// Steps whose equations could not be solved, if somebody asked.
    pub failures: Failures,
    /// The largest absolute values so far of some symbols.
    pub peaks: Vec<(SymbolId, f64)>,
}

impl Counts {
    pub fn add(&mut self, source: Counted) {
        *self.sources.entry(source).or_insert(0) += 1;
        if let Some(shared) = &mut self.shared {
            shared.cause(source);
        }
    }

    /// Begins to count again.
    pub fn restart(&mut self) {
        let shared = self.shared.as_ref().map(|_| Shared::default());
        let peaks = self.peaks.iter().map(|own| (own.0, 0.0)).collect();
        *self = Self { shared, peaks, ..Self::default() };
    }
}

/// A condition without a text.
const NAMELESS: &str = "a condition";

/// Whether two expressions of different graphs are the same.
fn alike(one: (&Graph, ExprId), other: (&Graph, ExprId)) -> bool {
    let mut pending = vec![(one.1, other.1)];
    let mut seen = HashSet::new();
    while let Some((a, b)) = pending.pop() {
        if !seen.insert((a, b)) {
            continue;
        }
        let (a, b) = (one.0.op(a), other.0.op(b));
        let (left, right) = (a.operands(), b.operands());
        if left.len() != right.len() || std::mem::discriminant(a) != std::mem::discriminant(b) {
            return false;
        }
        let same = match (a, b) {
            (Op::Unary(a, _), Op::Unary(b, _)) => a == b,
            (Op::Binary(a, ..), Op::Binary(b, ..)) => a == b,
            (Op::Element(_, a), Op::Element(_, b)) => a == b,
            // Without operands, an operation is all there is to compare.
            _ => !left.is_empty() || a == b,
        };
        if !same {
            return false;
        }
        pending.extend(left.into_iter().zip(right));
    }
    true
}

/// The conditions of the conditionals in an expression of the model, as text.
/// Generated equations can have hundreds of them, and long ones.
fn conditions_text(model: &Model, root: ExprId) -> String {
    const MOST: usize = 4;
    const LONGEST: usize = 200;
    let mut texts: Vec<String> = Vec::new();
    let mut others = 0;
    for id in model.graph.reachable(&[root]) {
        let Op::Select(condition, ..) = model.graph.op(id) else { continue };
        if matches!(model.graph.op(*condition), Op::Unary(UnaryOp::Quiet, _)) {
            continue;
        }
        let text = model.expression_text(*condition).filter(|own| own.len() <= LONGEST);
        match text {
            Some(text) if texts.contains(&text) => {}
            Some(text) if texts.len() < MOST => texts.push(text),
            _ => others += 1,
        }
    }
    match (texts.as_slice(), others) {
        ([], 0) => NAMELESS.to_owned(),
        ([], _) => "the condition `...`".to_owned(),
        ([only], 0) => format!("the condition `{only}`"),
        (_, 0) => format!("one of the conditions `{}`", texts.join("`, `")),
        _ => format!("one of the conditions `{}` or {others} more", texts.join("`, `")),
    }
}

impl Simulator {
    /// How much work the run needed so far.
    #[must_use]
    pub fn statistics(&self) -> RunStatistics {
        let work = self.plans.iter().map(|(_, factors)| factors.work);
        let (iterations, factorisations) = work.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        RunStatistics {
            steps: self.counts.steps,
            rejected_steps: self.counts.attempts.saturating_sub(self.counts.steps),
            newton_iterations: iterations,
            factorisations,
            events: self.counts.events,
            elapsed: self.counts.elapsed,
        }
    }

    /// The conditions that caused events, the most frequent first.
    ///
    /// Several can be involved in one event. Events without a condition, such
    /// as the end of a ramp or a changed input, are not listed.
    #[must_use]
    pub fn event_sources(&self) -> Vec<EventSource> {
        self.sources_of(&self.counts.sources)
    }

    pub(crate) fn sources_of(&self, sources: &BTreeMap<Counted, u64>) -> Vec<EventSource> {
        let mut list: Vec<EventSource> = Vec::new();
        for (source, count) in sources {
            let (description, component, origin) = self.describe_source(*source);
            let same = |other: &&mut EventSource| {
                other.description == description
                    && other.component == component
                    && other.origin == origin
            };
            if let Some(known) = list.iter_mut().find(same) {
                known.count += count;
            } else {
                list.push(EventSource { description, component, origin, count: *count });
            }
        }
        list.sort_by_key(|source| std::cmp::Reverse(source.count));
        list
    }

    /// Counts the conditions that differ from before, except those that are
    /// counted when their event takes effect.
    pub(crate) fn count_conditions(&mut self) {
        let (time, values) = (self.state.time, &self.state.values);
        let mode = self.state.mode.as_ref().expect("the run has started").truth();
        let now = self.read_signals(time, values);
        let mut found: Vec<Counted> = (0..now.len())
            .filter(|k| matches!(self.signals.roles[*k], Role::Structure | Role::Watch))
            .filter(|k| self.signals.matters(*k, &now, &self.state.truth, mode, values))
            .map(Counted::Signal)
            .collect();
        let current = self.current();
        let live = crate::plan::Context { fixed: &[], ..self.context() };
        let held = live.run(&self.plan(current).watch, values);
        let changed = held.iter().zip(&self.state.held).enumerate();
        found.extend(
            changed
                .filter(|(_, (a, b))| !crate::plan::same_held(&[**a], &[**b]))
                .map(|(k, _)| Counted::Held(current, k)),
        );
        for source in found {
            self.counts.add(source);
        }
    }

    /// The equation of the model that contains a condition of a system.
    fn behind_condition(
        &self,
        system: &System,
        graph: &Graph,
        condition: ExprId,
    ) -> Option<&rustscape_ir::Equation> {
        let own = self.model.graph();
        for (row, root) in self.model.residuals().into_iter().enumerate() {
            let choices = own.reachable(&[root]).into_iter();
            let found: Vec<ExprId> = choices
                .filter_map(|id| match own.op(id) {
                    Op::Select(condition, ..) => Some(*condition),
                    _ => None,
                })
                .collect();
            if found.is_empty() {
                continue;
            }
            let (put, found) = system.express(&found);
            if found.into_iter().any(|id| alike((&put, id), (graph, condition))) {
                return self.model.equation_behind(row);
            }
        }
        None
    }

    pub(crate) fn describe_source(&self, source: Counted) -> (String, String, Origin) {
        let model = self.model.model();
        let equation = |equation: &rustscape_ir::Equation| {
            let owner = &equation.owner;
            // Equations of an operator are named after its result.
            let known = model.variable(owner).is_some() || owner.contains('#');
            let owner =
                if owner.is_empty() || known { model.component_of(owner) } else { owner.clone() };
            (conditions_text(model, equation.residual), owner, equation.origin.clone())
        };
        let uses = |graph: &rustscape_ir::Graph, root: ExprId, condition: ExprId| {
            graph.reachable(&[root]).contains(&condition)
        };
        let unknown = || {
            let origin =
                Origin::Generated { reason: "equations".into(), from: vec![model.name.clone()] };
            (NAMELESS.to_owned(), model.name.clone(), origin)
        };
        match source {
            Counted::Cause(cause) => {
                let (description, origin) = self.describe_cause(cause);
                (description, model.component_of(&self.name_of_cause(cause)), origin)
            }
            Counted::Held(plan, k) => {
                let plan = self.plan(plan);
                let (system, condition) = (&plan.system, plan.conditions[k]);
                let mut rows = system.equations().iter().enumerate();
                let row = rows.find(|(_, row)| uses(plan.graph(), **row, condition));
                let source = row.and_then(|(row, _)| system.source(row));
                let direct = source.map_or_else(unknown, equation);
                if direct.0 != NAMELESS {
                    return direct;
                }
                // The equation with the condition was put into another one.
                let behind = self.behind_condition(system, plan.graph(), condition);
                behind.map_or(direct, equation)
            }
            Counted::Passed(plan, k) => {
                let plan = self.plan(plan);
                let condition = plan.passed_conditions()[k];
                let behind = self.behind_condition(&plan.system, plan.graph(), condition);
                let Some(behind) = behind else { return unknown() };
                let (text, owner, origin) = equation(behind);
                let own = model.equation_text(behind).filter(|own| !own.contains('#'));
                match own {
                    Some(own) if text == NAMELESS => {
                        (format!("a condition in `{own}`"), owner, origin)
                    }
                    _ => (text, owner, origin),
                }
            }
            Counted::Signal(k) => {
                let graph = self.model.graph();
                let condition = self.signals.roots[k];
                let residuals = self.model.residuals();
                let row = residuals.iter().position(|root| uses(graph, *root, condition));
                if let Some(source) = row.and_then(|row| self.model.equation_behind(row)) {
                    return equation(source);
                }
                let runtime = self.model.runtime();
                if !operands(runtime).iter().any(|root| uses(graph, *root, condition)) {
                    return unknown();
                }
                let delays =
                    runtime.delays.iter().map(|d| (d.of, &d.origin, vec![d.input, d.delay]));
                let ramps = runtime.ramps.iter();
                let ramps =
                    ramps.map(|r| (r.output, &r.origin, vec![r.input, r.delay, r.rise, r.fall]));
                let slews = runtime.slews.iter();
                let slews = slews.map(|s| (s.output, &s.origin, vec![s.input, s.rise, s.fall]));
                let mut all = delays.chain(ramps).chain(slews);
                let found =
                    all.find(|(_, _, list)| list.iter().any(|r| uses(graph, *r, condition)));
                found.map_or_else(unknown, |(output, origin, _)| {
                    let name = self.model.name(output);
                    let text = format!("a condition in {}", model.in_words(&name));
                    (text, model.component_of(&name), origin.clone())
                })
            }
        }
    }
}
