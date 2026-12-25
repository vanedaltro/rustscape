//! Counts the square of an offset in full.
//!
//! An offset that decays, as that of a current after a fault, is `D exp(-j a)`
//! in the turning frame, with the angle `a` of the network. In a product `p` of
//! two waves, whose pulsation is `Re(P exp(2 j a))`, it belongs half to the mean
//! and half to what pulsates, where `P` turns backwards so that nothing
//! pulsates. Equations that neglect the pulsation would lose this half.
//!
//! With any slow `Q`, the function `s = Re(Q exp(2 j a)/(2 j w))` oscillates
//! around zero, so `p - ds/dt` has the same integral as `p` but for a bounded
//! oscillation. If `Q` follows `P` with `dQ/dt = k (P - Q)`,
//!
//! ```text
//! p - ds/dt = mean + Re( (1 + j k/(2 w)) (P - Q) exp(2 j a) )
//! ```
//!
//! holds without any approximation. At rest `Q` equals `P` and the mean is left.
//! An offset that lasts passes with the factor one, whatever `k` is. The same
//! step is applied to its own result a few times, so that slow changes of an
//! amplitude, which are no offsets, leave next to nothing.
//!
//! Such a value can fall below zero for a moment although `p` cannot. Where a
//! function that is not linear uses it, as a square root, the equation keeps
//! the plain mean, and a run warns if an offset matters there.

use std::collections::{BTreeSet, HashMap, HashSet};

use rustscape_ir::{
    Action, Assertion, BinaryOp, Equation, ExprId, Op, Operator, Shape, UnaryOp, Variable,
    VariableId, VariableKind,
};
use rustscape_units::Unit;

use super::build::Builder;
use super::pulsation::{Item, split};
use super::source::{From, Source, Use};
use super::support::{Supports, small_power};
use super::value::{Pair, Rewriter, Value};
use super::{Parts, Place};

/// How often the step is applied.
const STAGES: u32 = 4;

/// How fast `Q` follows, relative to `w`.
const PACE: f64 = 1.5;

/// From which share of the pulsations on a lost offset is worth a warning.
const LARGE: f64 = 0.1;

/// The rows of the source that must keep the plain mean, because what follows
/// from them is used in a way that is not linear.
pub(super) fn plain_rows(
    source: &Source,
    supports: &Supports,
    rewriter: &mut Rewriter,
    reasons: &HashMap<Item, Vec<usize>>,
) -> HashSet<usize> {
    if !supports.pulsating.contains(&true) {
        return HashSet::new();
    }
    let mut windows: HashMap<VariableId, usize> = HashMap::new();
    for (index, row) in source.rows.iter().enumerate() {
        if let From::Operator(own) = row.from
            && let Operator::MovingIntegral { .. } = source.model.operators[own].operator
        {
            windows.insert(source.model.operators[own].output, index);
        }
    }
    let uses = Uses::find(source, rewriter);
    rewriter.forget();
    let follow = |roots: &BTreeSet<ExprId>| {
        let mut rows: BTreeSet<usize> = BTreeSet::new();
        let mut seen: HashSet<Item> = HashSet::new();
        let mut pending: Vec<Item> = items(source, roots.iter().copied());
        while let Some(item) = pending.pop() {
            if !seen.insert(item) {
                continue;
            }
            let window = windows.get(&item.0).copied();
            for row in window.into_iter().chain(reasons.get(&item).into_iter().flatten().copied()) {
                if rows.insert(row) && window != Some(row) {
                    pending.extend(items(source, source.rows[row].residuals.iter().copied()));
                }
            }
        }
        rows
    };
    let mut plain: HashSet<usize> = follow(&uses.open).into_iter().collect();
    // What a condition keeps above zero may fall below it. The mean over a
    // window does so only while the window begins.
    let guarded = follow(&uses.guarded).into_iter();
    plain.extend(guarded.filter(|row| !windows.values().any(|own| own == row)));
    plain
}

/// The unknowns in some expressions.
fn items(source: &Source, roots: impl Iterator<Item = ExprId>) -> Vec<Item> {
    let mut found = Vec::new();
    let mut pending: Vec<ExprId> = roots.collect();
    let mut seen = HashSet::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if source.atom(id).is_none() {
            pending.extend(source.graph.op(id).operands());
        } else if let Some((id, element, way)) = source.unknown(id) {
            found.push((id, element, way == Use::Rate));
        }
    }
    found
}

/// Expressions of which more than the mean over a period matters.
#[derive(Default)]
struct Uses {
    open: BTreeSet<ExprId>,
    /// Those that only a square root behind a comparison with zero uses.
    guarded: BTreeSet<ExprId>,
}

impl Uses {
    fn find(source: &Source, rewriter: &mut Rewriter) -> Self {
        let mut uses = Self::default();
        uses.open.extend(source.deciding());
        let roots: Vec<ExprId> =
            source.rows.iter().flat_map(|row| &row.residuals).chain(&uses.open).copied().collect();
        let all = source.graph.reachable(&roots);
        let mut skipped: HashSet<ExprId> = HashSet::new();
        for id in &all {
            if let Some((condition, root, inner)) = guard(source, *id) {
                skipped.extend([*id, condition, root]);
                uses.guarded.insert(inner);
            }
        }
        for id in all.into_iter().filter(|id| !skipped.contains(id)) {
            if source.atom(id).is_none() {
                uses.look(source, rewriter, id);
            }
        }
        uses
    }

    /// Notes the operands of an operation that is not linear in them.
    fn look(&mut self, source: &Source, rewriter: &mut Rewriter, id: ExprId) {
        let pulsates = |value: &Value| value.hidden.is_some() || value.unsure;
        match source.graph.op(id) {
            Op::Unary(UnaryOp::Negate | UnaryOp::Quiet, _)
            | Op::Binary(BinaryOp::Add | BinaryOp::Subtract, ..) => {}
            Op::Binary(BinaryOp::Multiply, a, b) => {
                let (x, y) = (rewriter.value(*a), rewriter.value(*b));
                if pulsates(&x) && (pulsates(&y) || !y.waves.is_empty()) {
                    self.open.insert(*a);
                }
                if pulsates(&y) && (pulsates(&x) || !x.waves.is_empty()) {
                    self.open.insert(*b);
                }
            }
            Op::Binary(BinaryOp::Divide, _, b) => {
                self.open.insert(*b);
            }
            Op::Binary(BinaryOp::Power, a, b)
                if small_power(source.graph.as_constant(*b)).is_some() =>
            {
                if pulsates(&rewriter.value(*a)) {
                    self.open.insert(*a);
                }
            }
            Op::Select(condition, ..) => {
                self.open.insert(*condition);
            }
            op => self.open.extend(op.operands()),
        }
    }
}

/// The condition, the square root and its operand in `if x > 0, sqrt(x)`.
fn guard(source: &Source, id: ExprId) -> Option<(ExprId, ExprId, ExprId)> {
    let graph = &source.graph;
    let Op::Select(condition, yes, _) = graph.op(id) else { return None };
    let Op::Unary(UnaryOp::Sqrt, inner) = graph.op(*yes) else { return None };
    let (Op::Binary(BinaryOp::Greater | BinaryOp::GreaterEqual, large, small)
    | Op::Binary(BinaryOp::Less | BinaryOp::LessEqual, small, large)) = graph.op(*condition)
    else {
        return None;
    };
    let holds = large == inner && graph.as_constant(*small).is_some_and(|least| least >= 0.0);
    holds.then_some((*condition, *yes, *inner))
}

impl Builder<'_> {
    /// Like [`Rewriter::balance`] for an expression, with offsets in full where
    /// a mean has them.
    pub(super) fn whole_mean(
        &mut self,
        root: ExprId,
        parts: Parts,
        (place, row): (&Place, usize),
    ) -> Vec<ExprId> {
        let value = self.rewriter.value(root);
        let mut list = self.rewriter.balance(&value, parts);
        if !parts.steady || !value.waves.contains_key(&2) {
            return list;
        }
        // Each term by itself, because those of balanced phases cancel: their
        // sum is only as exact as the terms, and nothing says how large they are.
        let mut terms = Vec::new();
        for (factor, term) in split(self.source, root) {
            let own = self.rewriter.value(term);
            if let Some(pair) = own.waves.get(&2) {
                terms.push((factor, *pair));
            }
        }
        if let Some(more) = self.lost(&terms, value.squares, place, row) {
            list[0] = self.rewriter.binary(BinaryOp::Add, list[0], more);
        }
        list
    }

    /// What a row loses with the pulsations of its terms. If the row must keep
    /// the plain mean, there will be a warning instead.
    pub(super) fn lost(
        &mut self,
        terms: &[(f64, Pair)],
        squares: Option<ExprId>,
        place: &Place,
        row: usize,
    ) -> Option<ExprId> {
        let mut rests = Vec::new();
        for (factor, pair) in terms {
            if !self.changes(pair.0) && !self.changes(pair.1) {
                continue;
            }
            let known = self.rests.get(pair).copied();
            let rest = known.unwrap_or_else(|| self.rest(*pair, place));
            self.rests.insert(*pair, rest);
            // The squares of parts are not needed here.
            let zero = self.rewriter.zero();
            rests.push(self.rewriter.scaled(rest, zero, *factor));
        }
        let ((re, im), _) = self.rewriter.added(rests)?;
        if self.plain.contains(&row) {
            let squares = squares.unwrap_or_else(|| self.rewriter.zero());
            self.warn_of((re, im), squares, place);
            return None;
        }
        // exp(2 j a) = -exp(2 j w t)
        let time = self.rewriter.graph.time();
        let speed = self.rewriter.graph.constant(2.0 * self.speed);
        let angle = self.rewriter.binary(BinaryOp::Multiply, speed, time);
        let cosine = self.rewriter.graph.unary(UnaryOp::Cos, angle);
        let sine = self.rewriter.graph.unary(UnaryOp::Sin, angle);
        let a = self.rewriter.binary(BinaryOp::Multiply, im, sine);
        let b = self.rewriter.binary(BinaryOp::Multiply, re, cosine);
        Some(self.rewriter.binary(BinaryOp::Subtract, a, b))
    }

    /// Whether a part of an amplitude can change at all.
    fn changes(&self, part: ExprId) -> bool {
        let graph = &self.rewriter.graph;
        graph
            .reachable(&[part])
            .into_iter()
            .any(|id| matches!(graph.op(id), Op::Variable(_) | Op::Time | Op::Call(..)))
    }

    /// What passes all stages of a pulsation.
    fn rest(&mut self, pair: Pair, place: &Place) -> Pair {
        let count = self.rests.len();
        let owner = if place.owner.is_empty() { "" } else { "." };
        let owner = format!("{}{owner}decay#{count}", place.owner);
        let re = self.passed(pair.0, &format!("{owner}.re"), &owner, place);
        let im = self.passed(pair.1, &format!("{owner}.im"), &owner, place);
        // The factor of all stages.
        let (mut a, mut b) = (1.0, 0.0);
        for _ in 0..STAGES {
            (a, b) = (a - b * PACE / 2.0, b + a * PACE / 2.0);
        }
        let factor = (self.rewriter.graph.constant(a), self.rewriter.graph.constant(b));
        self.rewriter.complex((re, im), factor, false)
    }

    /// `(1 - F)^n` of one part, where `F` follows with a delay. The variables are
    /// `F`, `F^2` and so on, all as large as the part itself. The differences
    /// of the stages would vanish at rest and could not be computed with a
    /// relative accuracy.
    fn passed(&mut self, part: ExprId, name: &str, owner: &str, place: &Place) -> ExprId {
        use BinaryOp::{Add, Multiply, Subtract};
        if !self.changes(part) {
            return self.rewriter.zero();
        }
        let factor = self.rewriter.graph.constant(PACE * self.speed);
        let (mut before, mut sum, mut binomial) = (part, part, 1.0);
        for (stage, left) in (1..=STAGES).zip((1..=STAGES).rev()) {
            let id = self.follower(format!("{name}.{stage}"), place);
            let state = self.rewriter.graph.variable(id, Shape::SCALAR);
            let equation = |residual| Equation {
                owner: owner.to_owned(),
                residual,
                origin: place.origin.clone(),
            };
            let start = self.rewriter.graph.binary(Subtract, state, before);
            self.starts.push(equation(start));
            let distance = self.rewriter.graph.binary(Subtract, before, state);
            let wanted = self.rewriter.graph.binary(Multiply, factor, distance);
            let rate = self.rewriter.graph.derivative(state);
            let residual = self.rewriter.graph.binary(Subtract, rate, wanted);
            self.equations.push(equation(residual));
            binomial *= -f64::from(left) / f64::from(stage);
            let share = self.rewriter.graph.constant(binomial);
            let term = self.rewriter.binary(Multiply, share, state);
            sum = self.rewriter.binary(Add, sum, term);
            before = state;
        }
        sum
    }

    fn follower(&mut self, name: String, place: &Place) -> VariableId {
        let variable = Variable {
            name,
            unit: Unit::one(),
            shape: Shape::SCALAR,
            kind: VariableKind::Continuous,
            nominal: None,
            bounds: None,
            initial: None,
            origin: place.origin.clone(),
        };
        self.add_variable(variable, None)
    }

    fn warn_of(&mut self, rest: Pair, squares: ExprId, place: &Place) {
        let size = self.rewriter.size(rest);
        let share = self.rewriter.graph.constant(LARGE * LARGE);
        let most = self.rewriter.binary(BinaryOp::Multiply, share, squares);
        self.warn_above(
            size,
            most,
            place,
            "an offset that decays, or a sudden change of an amplitude, counts only in part in \
             the mean of a product, because a function that is not linear uses this mean",
        );
    }

    /// Warns during a run if a size exceeds another one.
    pub(super) fn warn_above(&mut self, size: ExprId, most: ExprId, place: &Place, message: &str) {
        let nothing = self.rewriter.graph.constant(super::build::NOTHING.powi(2));
        let most = self.rewriter.binary(BinaryOp::Add, most, nothing);
        let holds = self.rewriter.binary(BinaryOp::LessEqual, size, most);
        let condition = self.rewriter.graph.unary(UnaryOp::Quiet, holds);
        if self.assertions.iter().any(|own| own.condition == condition) {
            return;
        }
        self.assertions.push(Assertion {
            owner: place.owner.clone(),
            condition,
            message: message.to_owned(),
            action: Action::Warn,
            only_at_start: false,
            origin: place.origin.clone(),
        });
    }
}
