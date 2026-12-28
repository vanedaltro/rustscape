//! The terms of an equation that is solved for one variable.

use std::collections::HashSet;

use rustscape_compile::Host;
use rustscape_ir::{BinaryOp, ExprId, Graph, Number as _, Op, UnaryOp};

use super::whole::Whole;

/// How many active conditions an answer names.
const CONDITIONS: usize = 12;

/// A part of a sum: an expression with its sign and what it is multiplied with
/// or divided by.
#[derive(Debug, Clone)]
struct Leaf {
    negative: bool,
    root: ExprId,
    factors: Vec<(ExprId, bool)>,
}

/// An equation in the form of a sum.
pub(super) struct Sum {
    /// Whether the terms add up to the variable. Otherwise, they add up to zero.
    pub solved: bool,
    /// The terms with their values.
    pub terms: Vec<(ExprId, f64)>,
}

struct Splitter<'a> {
    whole: &'a Whole,
    host: Option<Host<'a>>,
    /// The expressions that contain the variable.
    containing: HashSet<ExprId>,
    leaves: Vec<Leaf>,
}

impl Splitter<'_> {
    fn value(&self, root: ExprId) -> f64 {
        self.whole.evaluate(&[root], self.host)[0]
    }

    fn walk(&mut self, root: ExprId) {
        let mut pending = vec![Leaf { negative: false, root, factors: Vec::new() }];
        while let Some(leaf) = pending.pop() {
            let with = |root: ExprId| Leaf { root, ..leaf.clone() };
            let has = |id: &ExprId| self.containing.contains(id);
            match *self.whole.model.graph.op(leaf.root) {
                Op::Binary(BinaryOp::Add, a, b) => pending.extend([with(b), with(a)]),
                Op::Binary(BinaryOp::Subtract, a, b) => {
                    pending.extend([Leaf { negative: !leaf.negative, ..with(b) }, with(a)]);
                }
                Op::Unary(UnaryOp::Negate, a) => {
                    pending.push(Leaf { negative: !leaf.negative, ..with(a) });
                }
                Op::Unary(UnaryOp::Quiet, a) => pending.push(with(a)),
                Op::Select(..) | Op::Binary(BinaryOp::Minimum | BinaryOp::Maximum, ..) => {
                    let chosen = chosen(&self.whole.model.graph, leaf.root, |id| self.value(id));
                    pending.push(with(chosen.unwrap_or(leaf.root)));
                }
                Op::Binary(BinaryOp::Multiply, a, b) if has(&a) != has(&b) => {
                    let (sum, factor) = if has(&a) { (a, b) } else { (b, a) };
                    let mut next = with(sum);
                    next.factors.push((factor, false));
                    pending.push(next);
                }
                Op::Binary(BinaryOp::Divide, a, b) if has(&a) && !has(&b) => {
                    let mut next = with(a);
                    next.factors.push((b, true));
                    pending.push(next);
                }
                _ => self.leaves.push(leaf),
            }
        }
    }
}

/// The operand whose value a conditional, a minimum or a maximum has.
fn chosen(graph: &Graph, id: ExprId, value: impl Fn(ExprId) -> f64) -> Option<ExprId> {
    match *graph.op(id) {
        Op::Select(condition, yes, no) => Some(if value(condition) == 0.0 { no } else { yes }),
        Op::Binary(op @ (BinaryOp::Minimum | BinaryOp::Maximum), a, b) => {
            let (left, right) = (value(a), value(b));
            Some(if left.binary(op, right).to_bits() == left.to_bits() { a } else { b })
        }
        _ => None,
    }
}

fn product(graph: &mut Graph, leaf: &Leaf) -> ExprId {
    let mut root = leaf.root;
    for (factor, divides) in leaf.factors.iter().rev() {
        let op = if *divides { BinaryOp::Divide } else { BinaryOp::Multiply };
        root = graph.binary(op, root, *factor);
    }
    if leaf.negative { graph.unary(UnaryOp::Negate, root) } else { root }
}

/// Solves an equation for a variable if it is in it in proportion. Conditionals
/// are replaced by what they choose now.
pub(super) fn solve(whole: &mut Whole, residual: ExprId, symbol: usize, host: Option<Host>) -> Sum {
    let atom = whole.atom(symbol);
    let mut containing = HashSet::from([atom]);
    for id in whole.model.graph.reachable(&[residual]) {
        // A derivative is not a use of what it is the derivative of.
        let op = whole.model.graph.op(id);
        if !op.is_atom() && op.operands().iter().any(|own| containing.contains(own)) {
            containing.insert(id);
        }
    }
    let mut splitter = Splitter { whole, host, containing, leaves: Vec::new() };
    splitter.walk(residual);
    let Splitter { containing, leaves, .. } = splitter;
    let (own, others): (Vec<Leaf>, Vec<Leaf>) =
        leaves.into_iter().partition(|leaf| containing.contains(&leaf.root));
    if own.iter().any(|leaf| leaf.root != atom) || own.is_empty() {
        return balance(whole, own.into_iter().chain(others), host);
    }
    let graph = &mut whole.model.graph;
    let one = graph.constant(1.0);
    let factors: Vec<ExprId> =
        own.iter().map(|leaf| product(graph, &Leaf { root: one, ..leaf.clone() })).collect();
    let slope = graph.sum(&factors);
    let slope = whole.simplified(slope);
    let size = whole.evaluate(&[slope], host)[0];
    if size == 0.0 || !size.is_finite() {
        return balance(whole, own.into_iter().chain(others), host);
    }
    let mut terms = Vec::new();
    for leaf in others {
        let graph = &mut whole.model.graph;
        // The term moves to the other side of the equation.
        let turned = Leaf { negative: !leaf.negative, ..leaf };
        let term = match graph.as_constant(slope) {
            Some(own) if own.to_bits() == (-1.0_f64).to_bits() => {
                product(graph, &Leaf { negative: !turned.negative, ..turned })
            }
            _ => {
                let term = product(graph, &turned);
                graph.binary(BinaryOp::Divide, term, slope)
            }
        };
        terms.push(whole.simplified(term));
    }
    Sum { solved: true, terms: with_values(whole, terms, host) }
}

fn balance(whole: &mut Whole, leaves: impl Iterator<Item = Leaf>, host: Option<Host>) -> Sum {
    let terms: Vec<ExprId> = leaves.map(|leaf| product(&mut whole.model.graph, &leaf)).collect();
    let terms = terms.into_iter().map(|term| whole.simplified(term)).collect();
    Sum { solved: false, terms: with_values(whole, terms, host) }
}

/// The terms with their values, without constants that are zero.
fn with_values(whole: &Whole, terms: Vec<ExprId>, host: Option<Host>) -> Vec<(ExprId, f64)> {
    let values = whole.evaluate(&terms, host);
    let mut list: Vec<(ExprId, f64)> = terms.into_iter().zip(values).collect();
    list.retain(|(id, _)| whole.model.graph.as_constant(*id) != Some(0.0));
    list
}

/// The conditions that choose the parts of an equation that hold now, each with
/// whether it is true. For a minimum or a maximum it says which operand counts.
pub(super) fn conditions(
    whole: &mut Whole,
    residual: ExprId,
    host: Option<Host>,
) -> Vec<(ExprId, bool)> {
    let mut found: Vec<(ExprId, bool)> = Vec::new();
    let (mut seen, mut pending) = (HashSet::new(), vec![residual]);
    while let Some(id) = pending.pop() {
        if !seen.insert(id) || found.len() >= CONDITIONS {
            continue;
        }
        let op = whole.model.graph.op(id).clone();
        let value = |id: ExprId| whole.evaluate(&[id], host)[0];
        let Some(next) = chosen(&whole.model.graph, id, value) else {
            pending.extend(op.operands());
            continue;
        };
        pending.push(next);
        let own = match op {
            Op::Select(mut condition, yes, _) => {
                while let Op::Unary(UnaryOp::Quiet, inner) = *whole.model.graph.op(condition) {
                    condition = inner;
                }
                (condition, next == yes)
            }
            Op::Binary(kind, a, b) => {
                let other = if next == a { b } else { a };
                let op = match kind {
                    BinaryOp::Minimum => BinaryOp::LessEqual,
                    _ => BinaryOp::GreaterEqual,
                };
                (whole.model.graph.binary(op, next, other), true)
            }
            _ => continue,
        };
        if whole.model.graph.as_constant(own.0).is_none() && !found.contains(&own) {
            found.push(own);
        }
    }
    found
}
