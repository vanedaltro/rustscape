//! Derivatives of expressions at the current moment of a run.

use std::collections::BTreeMap;

use rustscape_ir::{BinaryOp, DEFAULT_SIZE_LIMIT, ExprId, Graph, HostFunction, Op, UnaryOp};
use rustscape_solve::Moment;

use crate::Outcome;

/// What an expression can change with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Atom {
    /// The symbol at this position.
    Symbol(usize),
    /// The adjustable parameter at this position.
    Parameter(usize),
}

/// For each expression, its value and its derivatives that are not zero
/// everywhere.
pub(crate) struct Gradients {
    pub values: Vec<f64>,
    pub slopes: Vec<Vec<(Atom, f64)>>,
}

/// Everything that expressions depend on, sorted.
pub(crate) fn atoms(graph: &Graph, roots: &[ExprId]) -> Vec<(Atom, ExprId)> {
    let mut found = BTreeMap::new();
    for id in graph.reachable(roots) {
        match graph.op(id) {
            Op::Variable(symbol) => found.insert(Atom::Symbol(symbol.index()), id),
            Op::Parameter(parameter) => found.insert(Atom::Parameter(parameter.index()), id),
            _ => None,
        };
    }
    found.into_iter().collect()
}

/// The terms that an expression is a sum of, with their factors.
///
/// Taking a sum apart first matters for the balance of a node with many
/// branches: each term is differentiated only by what it depends on, not the
/// whole sum by everything.
fn terms(graph: &Graph, root: ExprId) -> Vec<(ExprId, f64)> {
    let constant = |id: ExprId| graph.as_constant(id).filter(|value| value.is_finite());
    let mut found = Vec::new();
    // Operands have smaller numbers, so each part is complete when its turn
    // comes.
    let mut pending = BTreeMap::from([(root, 1.0)]);
    while let Some((id, factor)) = pending.pop_last() {
        let mut add = |id: ExprId, factor: f64| *pending.entry(id).or_insert(0.0) += factor;
        match *graph.op(id) {
            Op::Binary(BinaryOp::Add, a, b) => {
                add(a, factor);
                add(b, factor);
            }
            Op::Binary(BinaryOp::Subtract, a, b) => {
                add(a, factor);
                add(b, -factor);
            }
            Op::Unary(UnaryOp::Negate, a) => add(a, -factor),
            Op::Binary(BinaryOp::Multiply, a, b) => match (constant(a), constant(b)) {
                (Some(own), _) => add(b, factor * own),
                (_, Some(own)) => add(a, factor * own),
                _ => found.push((id, factor)),
            },
            _ => found.push((id, factor)),
        }
    }
    found
}

/// Differentiates expressions by everything that is wanted.
pub(crate) fn gradients(
    moment: &Moment,
    graph: &Graph,
    roots: &[ExprId],
    hosts: &[HostFunction],
    wanted: impl Fn(Atom) -> bool,
) -> Outcome<Gradients> {
    let mut graph = graph.clone();
    let (mut slopes, mut places) = (Vec::new(), Vec::new());
    for (row, root) in roots.iter().enumerate() {
        for (term, factor) in terms(&graph, *root) {
            for (atom, id) in atoms(&graph, &[term]) {
                if !wanted(atom) {
                    continue;
                }
                let slope = graph.differentiate(term, id, hosts, DEFAULT_SIZE_LIMIT);
                if let Some(slope) = slope.map_err(|error| vec![error])?.expression {
                    slopes.push(slope);
                    places.push((row, atom, factor));
                }
            }
        }
    }
    let results = moment.evaluate(&graph, &[roots, &slopes[..]].concat());
    let (values, slopes) = results.split_at(roots.len());
    let mut sums = vec![BTreeMap::new(); roots.len()];
    for ((row, atom, factor), slope) in places.into_iter().zip(slopes) {
        *sums[row].entry(atom).or_insert(0.0) += factor * *slope;
    }
    let slopes = sums.into_iter().map(|sum| sum.into_iter().collect()).collect();
    Ok(Gradients { values: values.to_vec(), slopes })
}
