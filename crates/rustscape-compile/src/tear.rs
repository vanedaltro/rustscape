//! Reduces a block of simultaneous equations to a few that must be iterated.

use std::collections::{BinaryHeap, HashMap};

use rustscape_ir::{BinaryOp, DEFAULT_SIZE_LIMIT, ExprId, Graph, HostFunction};

use crate::fold::{negate, scale, simplify};
use crate::scalar::SymbolId;

/// Unknowns that are determined together.
///
/// Given values for the `iterated` unknowns, the `assigned` ones follow in
/// order, and then every residual must be zero. A block without `iterated`
/// unknowns is computed directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    /// Every unknown of the block.
    pub unknowns: Vec<SymbolId>,
    /// Positions of its equations in [`System::equations`](crate::System::equations).
    pub equations: Vec<usize>,
    /// Unknowns that must be found by iteration or a linear solve.
    pub iterated: Vec<SymbolId>,
    /// Unknowns computed from earlier ones, in order.
    pub assigned: Vec<(SymbolId, ExprId)>,
    /// Expressions that must be zero, one for each iterated unknown.
    pub residuals: Vec<ExprId>,
}

/// The equations of a block and which of its unknowns each contains.
pub(crate) struct Loop<'a> {
    pub hosts: &'a [HostFunction],
    pub equations: &'a [usize],
    pub residuals: Vec<ExprId>,
    pub unknowns: Vec<SymbolId>,
    /// For each equation, positions in `unknowns`.
    pub incidence: Vec<Vec<usize>>,
}

impl Loop<'_> {
    /// Solves an equation for an unknown if it is linear in it with a constant
    /// factor. Other factors could become zero while the model runs.
    fn solve(&self, graph: &mut Graph, row: usize, column: usize) -> Option<ExprId> {
        let (residual, unknown) = (self.residuals[row], self.unknowns[column]);
        let atom = unknown.expr(graph);
        let slope = graph.differentiate(residual, atom, self.hosts, DEFAULT_SIZE_LIMIT).ok()?;
        let slope = graph.rewrite(&[slope.expression?], |graph, op, _| simplify(graph, op))[0];
        let factor = graph.as_constant(slope).filter(|f| f.is_finite() && *f != 0.0)?;
        let rest = graph.rewrite(&[residual], |graph, op, _| {
            if SymbolId::of(op) == Some(unknown) {
                Some(graph.constant(0.0))
            } else {
                simplify(graph, op)
            }
        })[0];
        Some(if factor.abs() == 1.0 {
            if factor > 0.0 { negate(graph, rest) } else { rest }
        } else if graph.as_constant(rest).is_some() {
            scale(graph, -1.0 / factor, rest)
        } else {
            let divisor = graph.constant(-factor);
            graph.binary(BinaryOp::Divide, rest, divisor)
        })
    }

    pub fn into_block(self, graph: &mut Graph, tearing: bool) -> Block {
        let rows = self.residuals.len();
        let mut users = vec![Vec::new(); self.unknowns.len()];
        for (row, columns) in self.incidence.iter().enumerate() {
            for &column in columns {
                users[column].push(row);
            }
        }
        let mut missing: Vec<usize> = self.incidence.iter().map(Vec::len).collect();
        let mut used = vec![false; rows];
        let mut known = vec![false; self.unknowns.len()];
        let (mut iterated, mut assigned) = (Vec::new(), Vec::new());
        let mut ready: Vec<usize> = (0..rows).filter(|row| missing[*row] == 1).rev().collect();
        // Unknowns in many equations first, then in order of appearance.
        let mut candidates: BinaryHeap<(usize, std::cmp::Reverse<usize>)> =
            users.iter().enumerate().map(|(c, rows)| (rows.len(), std::cmp::Reverse(c))).collect();
        if tearing || rows == 1 {
            loop {
                let column = if let Some(row) = ready.pop() {
                    let open = self.incidence[row].iter().copied().find(|c| !known[*c]);
                    let Some(column) = open.filter(|_| !used[row]) else { continue };
                    let Some(value) = self.solve(graph, row, column) else { continue };
                    used[row] = true;
                    assigned.push((self.unknowns[column], value));
                    column
                } else {
                    let Some((_, std::cmp::Reverse(column))) = candidates.pop() else { break };
                    if known[column] {
                        continue;
                    }
                    iterated.push(self.unknowns[column]);
                    column
                };
                known[column] = true;
                for &row in &users[column] {
                    missing[row] -= 1;
                    if missing[row] == 1 && !used[row] {
                        ready.push(row);
                    }
                }
            }
        } else {
            iterated.clone_from(&self.unknowns);
        }
        let residuals =
            (0..rows).filter(|row| !used[*row]).map(|row| self.residuals[row]).collect();
        Block {
            unknowns: self.unknowns,
            equations: self.equations.to_vec(),
            iterated,
            assigned,
            residuals,
        }
    }
}

/// Positions of symbols in a list.
pub(crate) fn positions(symbols: &[SymbolId]) -> HashMap<SymbolId, usize> {
    symbols.iter().enumerate().map(|(position, id)| (*id, position)).collect()
}
