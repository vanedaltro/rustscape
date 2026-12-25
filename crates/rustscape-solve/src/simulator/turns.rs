//! Keeps long steps from missing an oscillation.
//!
//! Steps that are whole numbers of periods of a sine always see the same value
//! of it, and its error estimate is zero. How far the arguments of sines and
//! cosines go in a step is known, however. If that is a good part of a turn,
//! the lengths of the steps vary, so that they meet other phases. An oscillation
//! that matters then makes the step fail, as it should, and one that does not
//! costs next to nothing, however quick it is.
//!
//! Nothing fails if a condition changes and changes back within a step. The
//! more an angle in a condition turns, the more places in the step are therefore
//! searched for events. This takes no more steps.

use std::collections::HashSet;
use std::f64::consts::TAU;

use rustscape_compile::CompiledModel;
use rustscape_ir::{ExprId, Graph, Op, UnaryOp};

use super::Simulator;
use crate::tape::Tape;

/// Shorter parts of a turn are seen by several steps.
const SEEN: f64 = 0.35;

/// By which part steps become shorter at least, and by how much more at most. A
/// period that is as long as the step is then met a tenth of a turn before its
/// end or earlier.
const LEAST: f64 = 0.1;
const SPREAD: f64 = 0.2;

/// The fractional parts of its multiples are spread evenly.
const GOLDEN: f64 = 0.618_033_988_749_894_9;

/// How many places in a step are searched for events at least.
const PROBES: u32 = 4;

/// How many there are in each turn of an angle in a condition.
const IN_TURN: f64 = 8.0;

/// The most of them. It is a prime number, so that whole turns in a step do not
/// bring all of them to a few phases.
const MOST_PROBES: u32 = 997;

/// The arguments of the periodic functions of a model.
#[derive(Debug)]
pub(super) struct Angles {
    /// Those in the equations.
    equations: Tape,
    /// Those in what causes events or violates assertions.
    conditions: Tape,
}

impl Angles {
    pub fn new(model: &CompiledModel, triggers: &[ExprId]) -> Self {
        let checks = model.runtime().checks.iter().map(|check| check.condition);
        let watched: Vec<ExprId> = triggers.iter().copied().chain(checks).collect();
        Self { equations: angles(model, &model.residuals()), conditions: angles(model, &watched) }
    }
}

/// The arguments of sines, cosines and tangents in some expressions, if they
/// change with time.
fn angles(model: &CompiledModel, roots: &[ExprId]) -> Tape {
    let graph = model.graph();
    let (mut changing, mut done) = (HashSet::new(), HashSet::new());
    let mut list = Vec::new();
    // Operands come before what uses them.
    let mut order = graph.reachable(roots);
    order.sort_unstable();
    for id in order {
        let op = graph.op(id);
        let operands = op.operands();
        if matches!(op, Op::Time | Op::Variable(_) | Op::Derivative(_))
            || operands.iter().any(|operand| changing.contains(operand))
        {
            changing.insert(id);
        }
        if let Op::Unary(UnaryOp::Sin | UnaryOp::Cos | UnaryOp::Tan, angle) = op
            && changing.contains(angle)
            && done.insert(*angle)
            && is_plain(graph, *angle)
        {
            list.push(*angle);
        }
    }
    Tape::new(graph, &list, model.symbol_count(), model.adjustable().len(), &[])
}

/// Whether nothing outside of the model has to be asked for a value.
fn is_plain(graph: &Graph, id: ExprId) -> bool {
    let outside = |id: &ExprId| {
        matches!(
            graph.op(*id),
            Op::Call(..) | Op::CallDifference(..) | Op::Draw(..) | Op::Previous(_)
        )
    };
    !graph.reachable(&[id]).iter().any(outside)
}

/// What is known about the angles.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Turning {
    /// Turns per second in the last step.
    rate: f64,
    /// How many steps were made shorter.
    varied: u32,
    /// Whether the last one was.
    just: bool,
    /// Turns of an angle in a condition within the last step.
    watched: f64,
}

/// The most turns between two lists of angles.
fn turns(before: &[f64], after: &[f64]) -> f64 {
    let ways = before.iter().zip(after).map(|(a, b)| (b - a).abs() / TAU);
    ways.filter(|way| way.is_finite()).fold(0.0, f64::max)
}

impl Simulator {
    /// Notes how quickly angles have changed since a time with its values.
    pub(super) fn count_turns(&mut self, start: f64, values: &[f64]) {
        let end = self.state.time;
        let count = |tape: &Tape| {
            if tape.is_empty() {
                return 0.0;
            }
            let before = self.run_base(tape, start, values);
            turns(&before, &self.run_base(tape, end, &self.state.values))
        };
        let (own, watched) = (count(&self.angles.equations), count(&self.angles.conditions));
        self.state.turning.rate = own / (end - start);
        self.state.turning.watched = watched;
    }

    /// Relative positions at which the last step is searched for events.
    pub(super) fn probes(&self) -> impl Iterator<Item = f64> + use<> {
        let wanted = (IN_TURN * self.state.turning.watched).ceil();
        let count = wanted.clamp(f64::from(PROBES), f64::from(MOST_PROBES));
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "it is small")]
        let whole = count as u32;
        (1..=whole).map(move |k| f64::from(k) / count)
    }

    /// Where a step ends that may take `length` and must not pass `stop`, if it
    /// would otherwise not notice an oscillation.
    pub(super) fn vary_step(&mut self, length: f64, stop: f64) -> Option<f64> {
        if self.angles.equations.is_empty() {
            return None;
        }
        let start = self.state.time;
        let rest = stop - start;
        let length = length.min(rest);
        let now = self.run_base(&self.angles.equations, start, &self.state.values);
        let then = self.run_base(&self.angles.equations, start + length, &self.state.values);
        let Turning { rate, varied, just, .. } = self.state.turning;
        let hidden = turns(&now, &then).max(rate * length) > SEEN;
        // The end of the run has to be reached at some time.
        self.state.turning.just = hidden && !(just && length >= rest);
        if !self.state.turning.just {
            return None;
        }
        self.state.turning.varied = varied.wrapping_add(1);
        let part = LEAST + SPREAD * (f64::from(varied) * GOLDEN).fract();
        // Not so close to the end that hardly anything is left.
        let part = if length >= rest { 2.0 * part } else { part };
        Some(start + length * (1.0 - part))
    }
}
