//! Keeps long steps from missing an oscillation.
//!
//! Steps that are whole numbers of periods of a sine always see the same value
//! of it, and its error estimate is zero. How far the arguments of sines and
//! cosines go in a step is known, however. If that is a good part of a turn,
//! the lengths of the steps vary, so that they meet other phases. An oscillation
//! that matters then makes the step fail, as it should, and one that does not
//! costs next to nothing, however quick it is.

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

/// The arguments of the sines and cosines in the equations that change with
/// time.
pub(super) fn angles(model: &CompiledModel) -> Tape {
    let graph = model.graph();
    let (mut changing, mut done) = (HashSet::new(), HashSet::new());
    let mut list = Vec::new();
    // Operands come before what uses them.
    let mut order = graph.reachable(&model.residuals());
    order.sort_unstable();
    for id in order {
        let op = graph.op(id);
        let operands = op.operands();
        if matches!(op, Op::Time | Op::Variable(_) | Op::Derivative(_))
            || operands.iter().any(|operand| changing.contains(operand))
        {
            changing.insert(id);
        }
        if let Op::Unary(UnaryOp::Sin | UnaryOp::Cos, angle) = op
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
}

/// The most turns between two lists of angles.
fn turns(before: &[f64], after: &[f64]) -> f64 {
    let ways = before.iter().zip(after).map(|(a, b)| (b - a).abs() / TAU);
    ways.filter(|way| way.is_finite()).fold(0.0, f64::max)
}

impl Simulator {
    /// Notes how quickly angles have changed since a time with its values.
    pub(super) fn count_turns(&mut self, start: f64, values: &[f64]) {
        if self.angles.is_empty() {
            return;
        }
        let before = self.run_base(&self.angles, start, values);
        let after = self.run_base(&self.angles, self.state.time, &self.state.values);
        self.state.turning.rate = turns(&before, &after) / (self.state.time - start);
    }

    /// Where a step ends that may take `length` and must not pass `stop`, if it
    /// would otherwise not notice an oscillation.
    pub(super) fn vary_step(&mut self, length: f64, stop: f64) -> Option<f64> {
        if self.angles.is_empty() {
            return None;
        }
        let start = self.state.time;
        let rest = stop - start;
        let length = length.min(rest);
        let now = self.run_base(&self.angles, start, &self.state.values);
        let then = self.run_base(&self.angles, start + length, &self.state.values);
        let Turning { rate, varied, just } = self.state.turning;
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
