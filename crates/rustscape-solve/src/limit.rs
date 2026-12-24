//! Limits on how far the search for a solution moves at once.

use rustscape_compile::Runtime;
use rustscape_ir::{ExprId, Graph};

use crate::plan::Context;
use crate::tape::Tape;

/// How many iterations may be shortened. They do not count for other limits.
pub(crate) const LIMITED: usize = 200;

/// The smallest part of a step that is made.
const LEAST: f64 = 1e-4;

/// Computes how much of a step is allowed.
pub(crate) struct Limits {
    arguments: Tape,
    limited: Tape,
    /// Where the proposed value and the one before go.
    places: Vec<(usize, usize)>,
}

/// What limits are computed from: all arguments, then all limited values.
pub(crate) fn roots(runtime: &Runtime) -> Vec<ExprId> {
    let arguments = runtime.limits.iter().map(|limit| limit.argument);
    arguments.chain(runtime.limits.iter().map(|limit| limit.limited)).collect()
}

impl Limits {
    /// `roots` are those of [`roots`] in the graph. Returns `None` if there are
    /// no limits.
    pub fn new(
        graph: &Graph,
        runtime: &Runtime,
        roots: &[ExprId],
        (symbols, parameters): (usize, usize),
        fixed: &[ExprId],
    ) -> Option<Self> {
        if runtime.limits.is_empty() {
            return None;
        }
        let (arguments, limited) = roots.split_at(runtime.limits.len());
        let tape = |roots: &[ExprId]| Tape::new(graph, roots, symbols, parameters, fixed);
        let places = runtime.limits.iter().map(|l| (l.proposed.index(), l.before.index()));
        Some(Self { arguments: tape(arguments), limited: tape(limited), places: places.collect() })
    }

    /// The part of a step between two lists of values that no limit forbids.
    /// Limits that make no sense for these values are ignored.
    pub fn part(&self, context: &Context, before: &[f64], proposed: &[f64]) -> f64 {
        let (old, new) =
            (context.run(&self.arguments, before), context.run(&self.arguments, proposed));
        let mut values = before.to_vec();
        for ((to_new, to_old), (new, old)) in self.places.iter().zip(new.iter().zip(&old)) {
            values[*to_new] = *new;
            values[*to_old] = *old;
        }
        let limited = context.run(&self.limited, &values);
        let mut part = 1.0_f64;
        for ((new, old), limited) in new.iter().zip(&old).zip(limited) {
            let (whole, allowed) = (new - old, limited - old);
            // Rounding in a limit that changes nothing must not count.
            if (new - limited).abs() <= 1e-12 * new.abs().max(old.abs()) {
                continue;
            }
            let own = allowed / whole;
            if own.is_finite() {
                part = part.min(own);
            }
        }
        part.max(LEAST)
    }
}
