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
//! An integral over whole periods loses waves with the nominal frequency in the
//! same way: the offset itself in an average, and its product with a part that
//! does not alternate in an effective value. The step is then taken with `w` in
//! the place of `2 w`, and with half the pace.
//!
//! Such a value can fall below zero for a moment although `p` cannot. Where a
//! function that is not linear uses it, as a square root, the equation keeps
//! the plain mean, and a run warns if an offset matters there.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use rustscape_ir::{
    Action, Assertion, BinaryOp, Equation, ExprId, Op, Operator, Shape, UnaryOp, Variable,
    VariableId, VariableKind,
};
use rustscape_units::Unit;

use super::build::Builder;
use super::pulsation::{Item, split};
use super::source::{From, Row, Source, Use};
use super::support::{Supports, small_power};
use super::value::{Pair, Rewriter, Value};
use super::{Parts, Place};

/// How often the step is applied.
const STAGES: u32 = 4;

/// How fast `Q` follows, relative to `w`, for twice the nominal frequency.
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
    if !loses(source, supports) {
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

/// Whether any row neglects something that oscillates: a pulsation, or a wave
/// in an integral over whole periods.
pub(super) fn loses(source: &Source, supports: &Supports) -> bool {
    let integrates = |row: &Row| {
        let From::Operator(own) = row.from else { return false };
        matches!(source.model.operators[own].operator, Operator::MovingIntegral { .. })
    };
    supports.pulsating.contains(&true) || source.rows.iter().any(integrates)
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

/// A term of a row, as a factor and something that oscillates with a multiple of
/// the nominal frequency.
pub(super) struct Term {
    pub factor: f64,
    pub harmonic: u32,
    pub pair: Pair,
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
        // Only an integral over whole periods has no use for a wave.
        let harmonics: Vec<u32> =
            value.waves.keys().copied().filter(|k| *k == 2 || !parts.wave).collect();
        if !parts.steady || harmonics.is_empty() {
            return list;
        }
        // Each term by itself, because those of balanced phases cancel: their
        // sum is only as exact as the terms, and nothing says how large they are.
        let mut terms = Vec::new();
        for (factor, term) in split(self.source, root) {
            let own = self.rewriter.value(term);
            for harmonic in &harmonics {
                if let Some(pair) = own.waves.get(harmonic) {
                    terms.push(Term { factor, harmonic: *harmonic, pair: *pair });
                }
            }
        }
        if let Some(more) = self.lost(&terms, value.squares, place, row) {
            list[0] = self.rewriter.binary(BinaryOp::Add, list[0], more);
        }
        list
    }

    /// What a row loses with the pulsations and waves of its terms. If the row must keep
    /// the plain mean, there will be a warning instead.
    pub(super) fn lost(
        &mut self,
        terms: &[Term],
        mut squares: Option<ExprId>,
        place: &Place,
        row: usize,
    ) -> Option<ExprId> {
        let zero = self.rewriter.zero();
        let mut rests: BTreeMap<u32, Vec<(Pair, ExprId)>> = BTreeMap::new();
        for Term { factor, harmonic, pair } in terms {
            if *harmonic == 1 {
                // The squares of a value are only those of pulsations.
                let size = self.rewriter.size(*pair);
                let more = self.rewriter.scaled(*pair, size, *factor).1;
                let old = squares.unwrap_or(zero);
                squares = Some(self.rewriter.binary(BinaryOp::Add, old, more));
            }
            if !self.changes(pair.0) && !self.changes(pair.1) {
                continue;
            }
            let known = self.rests.get(&(*harmonic, *pair)).copied();
            let rest = known.unwrap_or_else(|| self.rest(*harmonic, *pair, place));
            self.rests.insert((*harmonic, *pair), rest);
            // The squares of parts are not needed here.
            let own = self.rewriter.scaled(rest, zero, *factor);
            rests.entry(*harmonic).or_default().push(own);
        }
        let mut sums = Vec::new();
        for (harmonic, parts) in rests {
            let sum = self.rewriter.added(parts);
            sums.extend(sum.map(|(pair, _)| (harmonic, pair)));
        }
        if self.plain.contains(&row) {
            let sizes: Vec<ExprId> =
                sums.into_iter().map(|(_, pair)| self.rewriter.size(pair)).collect();
            let all = sizes.into_iter().reduce(|a, b| self.rewriter.binary(BinaryOp::Add, a, b))?;
            self.warn_of(all, squares.unwrap_or(zero), place);
            return None;
        }
        let mut present = Vec::new();
        for (harmonic, (re, im)) in sums {
            let time = self.rewriter.graph.time();
            let speed = self.rewriter.graph.constant(f64::from(harmonic) * self.speed);
            let angle = self.rewriter.binary(BinaryOp::Multiply, speed, time);
            let cosine = self.rewriter.graph.unary(UnaryOp::Cos, angle);
            let sine = self.rewriter.graph.unary(UnaryOp::Sin, angle);
            // exp(j a) = -j exp(j w t) and exp(2 j a) = -exp(2 j w t)
            let (op, a, b) =
                if harmonic == 1 { (BinaryOp::Add, re, im) } else { (BinaryOp::Subtract, im, re) };
            let a = self.rewriter.binary(BinaryOp::Multiply, a, sine);
            let b = self.rewriter.binary(BinaryOp::Multiply, b, cosine);
            present.push(self.rewriter.binary(op, a, b));
        }
        present.into_iter().reduce(|a, b| self.rewriter.binary(BinaryOp::Add, a, b))
    }

    /// Whether a part of an amplitude can change at all.
    fn changes(&self, part: ExprId) -> bool {
        let graph = &self.rewriter.graph;
        graph
            .reachable(&[part])
            .into_iter()
            .any(|id| matches!(graph.op(id), Op::Variable(_) | Op::Time | Op::Call(..)))
    }

    /// What passes all stages of a pulsation, or of a wave.
    fn rest(&mut self, harmonic: u32, pair: Pair, place: &Place) -> Pair {
        let count = self.rests.len();
        let owner = if place.owner.is_empty() { "" } else { "." };
        let owner = format!("{}{owner}decay#{count}", place.owner);
        let speed = PACE * self.speed * f64::from(harmonic) / 2.0;
        let re = self.passed(pair.0, speed, &format!("{owner}.re"), place);
        let im = self.passed(pair.1, speed, &format!("{owner}.im"), place);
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
    fn passed(&mut self, part: ExprId, speed: f64, name: &str, place: &Place) -> ExprId {
        use BinaryOp::{Add, Multiply, Subtract};
        if !self.changes(part) {
            return self.rewriter.zero();
        }
        let owner = name.rsplit_once('.').map_or("", |(owner, _)| owner);
        let factor = self.rewriter.graph.constant(speed);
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

    fn warn_of(&mut self, size: ExprId, squares: ExprId, place: &Place) {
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
