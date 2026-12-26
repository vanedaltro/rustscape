//! Searches a step for events.
//!
//! A few places in the step are not enough. A condition such as
//! `t >= a && t < b` can be true for a time so short that it holds at none of
//! them, but each of its parts changes only once and stays that way. So the
//! moments at which parts change are places to look at, too.
//!
//! Between the ends of a step, values are taken from a polynomial. For a value
//! that follows from the states and has a kink there, this can be wrong enough
//! to show an event that does not happen. Handling it changes nothing, and the
//! next step finds it again. After a few events with hardly any time between
//! them, the equations are therefore solved at each place.

use std::collections::HashSet;

use rustscape_compile::CompiledModel;
use rustscape_ir::{BinaryOp, ExprId, Graph, Op, UnaryOp};

use super::crossings::changes;
use super::{Simulator, context};
use crate::plan::conditions;
use crate::signals::{Role, Signals};
use crate::tape::Tape;

/// After this many events in immediate succession, places are looked at exactly.
const DOUBTFUL: usize = 3;

/// The most changes of parts that are looked at between two places.
const MOST_CHANGES: usize = 100;

/// What conditions consist of, as far as it is not watched itself.
pub(super) struct Parts {
    /// Those of conditions that cause something.
    events: Tape,
    /// Those of checks.
    checks: Tape,
}

impl Parts {
    pub fn new(model: &CompiledModel, signals: &Signals) -> Self {
        let mut graph = model.graph().clone();
        let residuals = model.residuals();
        let mut watched = conditions(&graph, &residuals);
        let causes = |role: &Role| !matches!(role, Role::Plain | Role::Structure);
        let own = signals.roots.iter().zip(&signals.roles).filter(|(_, role)| causes(role));
        watched.extend(own.map(|(id, _)| *id));
        let runtime = model.runtime();
        let mut checks = Vec::new();
        for check in runtime.checks.iter().filter(|check| !check.fixed) {
            conjuncts(&graph, check.condition, &mut checks);
        }
        let mut tape = |roots: &[ExprId], conditions: &[ExprId]| {
            let known: HashSet<ExprId> = conditions.iter().map(|id| loud(&graph, *id)).collect();
            let list = changes(&mut graph, roots, conditions, &known);
            Tape::new(&graph, &list, model.symbol_count(), model.adjustable().len(), &[])
        };
        // An event may wait for a variable that such a condition gives.
        let events = if watched.is_empty() { tape(&[], &[]) } else { tape(&residuals, &watched) };
        Self { events, checks: tape(&[], &checks) }
    }
}

/// A condition without the mark that it causes no event.
fn loud(graph: &Graph, id: ExprId) -> ExprId {
    match graph.op(id) {
        Op::Unary(UnaryOp::Quiet, inner) => *inner,
        _ => id,
    }
}

/// The conditions that must all hold for another one to hold.
fn conjuncts(graph: &Graph, id: ExprId, found: &mut Vec<ExprId>) {
    match *graph.op(loud(graph, id)) {
        Op::Binary(BinaryOp::And, a, b) => {
            conjuncts(graph, a, found);
            conjuncts(graph, b, found);
        }
        _ => found.push(id),
    }
}

fn same(a: &[f64], b: &[f64]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// An event: its time and the values there.
type Found = (f64, Vec<f64>);

impl Simulator {
    /// Values at a time within the last step.
    pub(super) fn look(&mut self, time: f64) -> Vec<f64> {
        let mut values = self.interpolate(time);
        if self.state.crowded < DOUBTFUL || time >= self.state.time {
            return values;
        }
        let index = self.current();
        let settings = &self.settings;
        let (relative, absolute) = (settings.relative_tolerance, settings.absolute_tolerance);
        let context = context(&self.state, self.host.as_ref(), time);
        let (plan, factors) = &mut self.plans[index];
        let offsets: Vec<f64> = plan.states.iter().map(|state| values[state.symbol]).collect();
        let sizes = &plan.sizes;
        let weight = |k: usize, value: f64| relative * value.abs() + absolute * sizes[k];
        let mut exact = values.clone();
        factors.coefficient = None;
        let solved = plan.solve(&context, &mut exact, (0.0, &offsets), weight, (30, 1e-3), factors);
        factors.coefficient = None;
        if solved.is_ok() {
            plan.complete(&context, &mut exact);
            values = exact;
        }
        values
    }

    /// The next moment between two places at which a part changes, and the
    /// parts there. `old` are those at the first place.
    fn next_change(
        &self,
        tape: &Tape,
        (mut left, mut right): (f64, f64),
        old: &[f64],
        tolerance: f64,
    ) -> f64 {
        while right - left > tolerance {
            let middle = f64::midpoint(left, right);
            if middle <= left || middle >= right {
                break;
            }
            if same(&self.run_base(tape, middle, &self.interpolate(middle)), old) {
                left = middle;
            } else {
                right = middle;
            }
        }
        right
    }

    /// The times at which a part changes, each just after it, between two
    /// places. `parts` are those at the first place and then at the second.
    fn changes_between(
        &self,
        tape: &Tape,
        (mut left, right): (f64, f64),
        parts: &mut Vec<f64>,
        tolerance: f64,
    ) -> Vec<f64> {
        let mut found = Vec::new();
        let end = self.run_base(tape, right, &self.interpolate(right));
        while found.len() < MOST_CHANGES && !same(parts, &end) {
            let time = self.next_change(tape, (left, right), parts, tolerance);
            if time >= right {
                break;
            }
            found.push(time);
            left = time;
            *parts = self.run_base(tape, time, &self.interpolate(time));
        }
        *parts = end;
        found
    }

    /// Where the last step is searched for violations of checks, from its start
    /// to `end`.
    pub(super) fn places_to_check(&self, start: f64, end: f64, tolerance: f64) -> Vec<f64> {
        let place = |probe: f64| if probe < 1.0 { start + probe * (end - start) } else { end };
        let probes = self.probes().map(place).filter(|time| *time > start);
        let tape = &self.parts.checks;
        if tape.is_empty() {
            return probes.collect();
        }
        let mut places = Vec::new();
        let mut left = start;
        let mut parts = self.run_base(tape, start, &self.interpolate(start));
        for time in probes {
            places.extend(self.changes_between(tape, (left, time), &mut parts, tolerance));
            places.push(time);
            left = time;
        }
        places
    }

    /// Finds the first event in the step from `start` to the present time.
    /// Conditions that become false on the way are noted in `truth`.
    pub(super) fn first_event(&mut self, start: f64, truth: &mut [bool]) -> Option<Found> {
        let end = self.state.time;
        let length = end - start;
        let tolerance = self.settings.event_tolerance.min(1e-3 * length);
        let watching = !self.parts.events.is_empty();
        let mut parts = Vec::new();
        if watching {
            parts = self.run_base(&self.parts.events, start, &self.interpolate(start));
        }
        let mut left = start;
        for probe in self.probes() {
            let time = if probe < 1.0 { start + probe * length } else { end };
            let mut places = Vec::new();
            if watching {
                let own = tolerance.max(self.coarseness(time));
                let tape = &self.parts.events;
                places = self.changes_between(tape, (left, time), &mut parts, own);
            }
            places.push(time);
            for time in places {
                let values = self.look(time);
                if self.interrupts(time, &values, truth, time >= end) {
                    return Some(self.locate(left, (time, values), truth, length));
                }
                self.note_false(time, &values, truth);
                left = time;
            }
        }
        None
    }

    /// Notes which triggers became false, because they can fire again later in
    /// the step.
    fn note_false(&self, time: f64, values: &[f64], truth: &mut [bool]) {
        let now = self.read_signals(time, values);
        let mut sides = Vec::new();
        for k in self.signals.structural..truth.len() {
            match self.signals.roles[k] {
                Role::Side(..) => sides.push((k, self.signals.remembered(k, &now, truth))),
                Role::Watch => {}
                _ => truth[k] &= now[k],
            }
        }
        for (k, side) in sides {
            truth[k] = side;
        }
    }
}
