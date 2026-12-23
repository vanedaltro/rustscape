//! Derivatives of expressions at the current moment of a run.

use std::collections::BTreeMap;

use rustscape_ir::{DEFAULT_SIZE_LIMIT, ExprId, Graph, HostFunction, Op};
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
        for (atom, id) in atoms(&graph, &[*root]) {
            if !wanted(atom) {
                continue;
            }
            let slope = graph.differentiate(*root, id, hosts, DEFAULT_SIZE_LIMIT);
            if let Some(slope) = slope.map_err(|error| vec![error])?.expression {
                slopes.push(slope);
                places.push((row, atom));
            }
        }
    }
    let results = moment.evaluate(&graph, &[roots, &slopes[..]].concat());
    let (values, slopes) = results.split_at(roots.len());
    let mut lists = vec![Vec::new(); roots.len()];
    for ((row, atom), slope) in places.into_iter().zip(slopes) {
        lists[row].push((atom, *slope));
    }
    Ok(Gradients { values: values.to_vec(), slopes: lists })
}
