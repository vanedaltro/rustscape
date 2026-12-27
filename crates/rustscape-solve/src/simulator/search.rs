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

/// How many changes of one part are looked at beyond those that it regains with
/// each step. A part such as the number of periods of a fast carrier can change
/// thousands of times in each step, and to find every moment would take far
/// longer than the steps themselves.
const CREDIT: u32 = 1000;

/// The same for all parts together, where there are many.
const SHARED_CREDIT: u32 = 10_000;

/// Regained with each step.
const REGAINED: u32 = 2;

/// How many changes of each part may still be looked at.
#[derive(Debug, Clone, Default)]
pub(crate) struct Credit {
    events: Vec<u32>,
    checks: Vec<u32>,
}

/// The most that a part can have if there are so many.
fn most_credit(parts: usize) -> u32 {
    let parts = u32::try_from(parts).unwrap_or(u32::MAX).max(1);
    (SHARED_CREDIT / parts).clamp(REGAINED, CREDIT)
}

fn regain(credit: &mut [u32]) {
    let most = most_credit(credit.len());
    for own in credit {
        *own = (*own + REGAINED).min(most);
    }
}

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

    pub fn credit(&self) -> Credit {
        let full = |tape: &Tape| vec![most_credit(tape.len()); tape.len()];
        Credit { events: full(&self.events), checks: full(&self.checks) }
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

/// Whether no part differs that still has credit.
fn same(a: &[f64], b: &[f64], credit: &[u32]) -> bool {
    a.iter().zip(b).zip(credit).all(|((a, b), credit)| a.to_bits() == b.to_bits() || *credit == 0)
}

/// A time and the values there, if they are known.
type Place = (f64, Option<Vec<f64>>);

/// An event: its time and the values there.
pub(super) type Found = (f64, Vec<f64>);

impl Simulator {
    /// Values at a time within the last step.
    pub(super) fn look(&mut self, time: f64) -> Vec<f64> {
        let values = self.interpolate(time);
        self.look_closely(time, values)
    }

    /// The same, if the `values` of the polynomial are known.
    fn look_closely(&mut self, time: f64, mut values: Vec<f64>) -> Vec<f64> {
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

    /// The next moment between two places at which a part changes. `old` are the
    /// parts at the first place.
    fn next_change(
        &self,
        tape: &Tape,
        (mut left, mut right): (f64, f64),
        (old, credit): (&[f64], &[u32]),
        tolerance: f64,
    ) -> f64 {
        while right - left > tolerance {
            let middle = f64::midpoint(left, right);
            if middle <= left || middle >= right {
                break;
            }
            if same(&self.run_base(tape, middle, &self.interpolate(middle)), old, credit) {
                left = middle;
            } else {
                right = middle;
            }
        }
        right
    }

    /// The times at which a part changes, each just after it, between two
    /// places. `parts` are those at the first place and then at the second, where
    /// the values are `last`. Parts without `credit` do not count.
    fn changes_between(
        &self,
        tape: &Tape,
        (mut left, (right, last)): (f64, (f64, &[f64])),
        (parts, credit): (&mut Vec<f64>, &mut [u32]),
        tolerance: f64,
    ) -> Vec<f64> {
        let mut found = Vec::new();
        let end = self.run_base(tape, right, last);
        while found.len() < MOST_CHANGES && !same(parts, &end, credit) {
            let time = self.next_change(tape, (left, right), (parts, credit), tolerance);
            if time >= right {
                break;
            }
            found.push(time);
            left = time;
            let now = self.run_base(tape, time, &self.interpolate(time));
            for ((credit, now), before) in credit.iter_mut().zip(&now).zip(&*parts) {
                *credit = credit.saturating_sub(u32::from(now.to_bits() != before.to_bits()));
            }
            *parts = now;
        }
        *parts = end;
        found
    }

    /// Where the last step is searched for violations of checks, from its start
    /// to `end`, with the values there if they are known.
    pub(super) fn places_to_check(&mut self, start: f64, end: f64, tolerance: f64) -> Vec<Place> {
        let mut credit = std::mem::take(&mut self.state.credit.checks);
        let places = self.checked_places((start, end), tolerance, &mut credit);
        regain(&mut credit);
        self.state.credit.checks = credit;
        places
    }

    fn checked_places(
        &self,
        (start, end): (f64, f64),
        tolerance: f64,
        credit: &mut [u32],
    ) -> Vec<Place> {
        let place = |probe: f64| if probe < 1.0 { start + probe * (end - start) } else { end };
        let probes = self.probes().map(place).filter(|time| *time > start);
        let tape = &self.parts.checks;
        if tape.is_empty() {
            return probes.map(|time| (time, None)).collect();
        }
        let mut places = Vec::new();
        let mut left = start;
        let mut parts = self.run_base(tape, start, &self.interpolate(start));
        for time in probes {
            let found = (&mut parts, &mut *credit);
            let last = self.interpolate(time);
            let changes = self.changes_between(tape, (left, (time, &last)), found, tolerance);
            places.extend(changes.into_iter().map(|time| (time, None)));
            places.push((time, Some(last)));
            left = time;
        }
        places
    }

    /// Finds the first event in the step from `start` to the present time.
    /// Conditions that become false on the way are noted in `truth`.
    pub(super) fn first_event(&mut self, start: f64, truth: &mut [bool]) -> Option<Found> {
        let mut credit = std::mem::take(&mut self.state.credit.events);
        let found = self.search_step(start, truth, &mut credit);
        regain(&mut credit);
        self.state.credit.events = credit;
        found
    }

    fn search_step(&mut self, start: f64, truth: &mut [bool], credit: &mut [u32]) -> Option<Found> {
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
            let last = self.interpolate(time);
            let mut places = Vec::new();
            if watching {
                let own = tolerance.max(self.coarseness(time));
                let (tape, both) = (&self.parts.events, (left, (time, &last[..])));
                places = self.changes_between(tape, both, (&mut parts, credit), own);
            }
            let known = places.len();
            places.push(time);
            let mut last = Some(last);
            for (k, time) in places.into_iter().enumerate() {
                let values = match last.take_if(|_| k == known) {
                    Some(last) => self.look_closely(time, last),
                    None => self.look(time),
                };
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
