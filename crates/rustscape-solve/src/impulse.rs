//! Jumps of states that conserve what flows between components.
//!
//! When two spinning parts lock, their speeds jump. The torque between them is
//! then infinite for no time, but its integral, the impulse, is finite and acts
//! on both with opposite signs. A single step of backward Euler over a time
//! that is almost zero describes exactly this: finite flows and forces have no
//! effect in so short a time, and what remains is the balance of impulses.

use std::collections::BTreeMap;

use rustscape_compile::{CompiledModel, Mode, SymbolKind};
use rustscape_ir::{DEFAULT_SIZE_LIMIT, ExprId};

use crate::constrained::{symbols_in, variable};
use crate::linear::{LinearSolver, Pattern, solver};
use crate::plan::Context;
use crate::tape::Tape;

/// Lengths of the step in seconds. The results of both must agree.
const LENGTHS: [f64; 2] = [1e-20, 1e-22];

/// Largest relative difference between them.
const AGREE: f64 = 1e-10;

/// A symbol to solve for, which can be the derivative of another.
struct Unknown {
    symbol: usize,
    /// Its own derivative, if the model uses it.
    rate: Option<usize>,
    size: f64,
}

/// The balance of impulses in one mode.
pub(crate) struct Balance {
    unknowns: Vec<Unknown>,
    residual: Tape,
    slopes: Tape,
    /// For each slope, the position in the matrix and whether it belongs to a
    /// derivative.
    parts: Vec<(usize, bool)>,
    entries: usize,
    /// The column of each entry of the matrix.
    columns: Vec<usize>,
    solver: Box<dyn LinearSolver>,
}

impl Balance {
    /// Prepares the balance for a mode, or returns `None` if it does not
    /// determine all variables.
    pub fn new(model: &CompiledModel, mode: &Mode, parameters: usize) -> Option<Self> {
        let (mut graph, rows) = model.equations(mode);
        let count = model.symbol_count();
        let mut used = vec![false; count];
        for symbol in rows.iter().flat_map(|row| symbols_in(&graph, *row)) {
            used[symbol] = true;
        }
        let mut orders: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (k, used) in used.iter().enumerate() {
            let info = model.symbol_info(model.symbol_at(k));
            if info.kind == SymbolKind::Unknown && *used {
                let place = orders.entry((info.variable, info.element)).or_default();
                place.push(k);
                place.sort_by_key(|k| model.symbol_info(model.symbol_at(*k)).order);
            }
        }
        // Only the balance of first derivatives is needed: with second ones,
        // the first derivative is a state of its own.
        let mut unknowns = Vec::new();
        for (key, _) in orders {
            let find = |order: u32| {
                (0..count).find(|k| {
                    let info = model.symbol_info(model.symbol_at(*k));
                    (info.variable, info.element) == key && info.order == order
                })
            };
            let highest = (0..).take_while(|order| find(*order).is_some()).last()?;
            let (order, rate) = if highest == 0 { (0, None) } else { (highest - 1, find(highest)) };
            let symbol = find(order)?;
            let size = model.scaling(model.symbol_at(symbol)).0;
            unknowns.push(Unknown { symbol, rate, size });
        }
        if unknowns.len() != rows.len() {
            return None;
        }
        let mut place = BTreeMap::new();
        for (column, unknown) in unknowns.iter().enumerate() {
            place.insert(unknown.symbol, (column, false));
            place.extend(unknown.rate.map(|rate| (rate, (column, true))));
        }
        let mut lists: Vec<BTreeMap<usize, Vec<(ExprId, bool)>>> =
            vec![BTreeMap::new(); unknowns.len()];
        for (row, residual) in rows.iter().enumerate() {
            for symbol in symbols_in(&graph, *residual) {
                let Some((column, is_rate)) = place.get(&symbol).copied() else { continue };
                let atom = variable(&mut graph, symbol);
                let hosts = &model.model().hosts;
                let slope = graph.differentiate(*residual, atom, hosts, DEFAULT_SIZE_LIMIT).ok()?;
                if let Some(slope) = slope.expression {
                    lists[column].entry(row).or_default().push((slope, is_rate));
                }
            }
        }
        let (mut slopes, mut parts, mut columns) = (Vec::new(), Vec::new(), Vec::new());
        for (column, list) in lists.iter().enumerate() {
            for slope in list.values() {
                parts.extend(slope.iter().map(|(_, is_rate)| (columns.len(), *is_rate)));
                slopes.extend(slope.iter().map(|(slope, _)| *slope));
                columns.push(column);
            }
        }
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        Some(Self {
            unknowns,
            residual: Tape::new(&graph, &rows, count, parameters, &[]),
            slopes: Tape::new(&graph, &slopes, count, parameters, &[]),
            parts,
            entries: columns.len(),
            columns,
            solver: solver(Pattern::new(&shape)).ok()?,
        })
    }

    /// The integrated symbols, which are what matters.
    pub fn states(&self) -> impl Iterator<Item = usize> + '_ {
        self.unknowns.iter().filter(|unknown| unknown.rate.is_some()).map(|u| u.symbol)
    }

    /// The states after the jump from the given values, or `None` if the
    /// balance does not determine them.
    pub fn solve(&mut self, context: &Context, before: &[f64]) -> Option<Vec<(usize, f64)>> {
        let first = self.step(context, before, LENGTHS[0])?;
        let second = self.step(context, before, LENGTHS[1])?;
        let sizes: BTreeMap<usize, f64> =
            self.unknowns.iter().map(|u| (u.symbol, u.size)).collect();
        let mut found = Vec::new();
        for symbol in self.states() {
            let (a, b) = (first[symbol], second[symbol]);
            let size = a.abs().max(before[symbol].abs()).max(sizes[&symbol]);
            // Also false for values that are not numbers.
            let agree = (a - b).abs() <= AGREE * size;
            if !agree {
                return None;
            }
            found.push((symbol, a));
        }
        Some(found)
    }

    fn step(&mut self, context: &Context, before: &[f64], length: f64) -> Option<Vec<f64>> {
        let mut values = before.to_vec();
        let mut calm = 0;
        for _ in 0..50 {
            for unknown in &self.unknowns {
                if let Some(rate) = unknown.rate {
                    values[rate] = (values[unknown.symbol] - before[unknown.symbol]) / length;
                }
            }
            let mut change = context.run(&self.residual, &values);
            let slopes = context.run(&self.slopes, &values);
            let mut matrix = vec![0.0; self.entries];
            for ((entry, is_rate), slope) in self.parts.iter().zip(slopes) {
                // Algebraic variables are found as impulses, so that all
                // columns have similar sizes.
                let state = self.unknowns[self.columns[*entry]].rate.is_some();
                matrix[*entry] += if *is_rate || !state { slope / length } else { slope };
            }
            self.solver.factor(&matrix).ok()?;
            self.solver.solve(&mut change);
            let mut largest = 0.0_f64;
            for (unknown, change) in self.unknowns.iter().zip(&change) {
                let state = unknown.rate.is_some();
                let value = &mut values[unknown.symbol];
                *value -= if state { *change } else { change / length };
                if state {
                    largest = largest.max(change.abs() / (value.abs() + unknown.size));
                }
                if !value.is_finite() {
                    return None;
                }
            }
            calm = if largest <= 1e-13 { calm + 1 } else { 0 };
            if calm == 2 {
                return Some(values);
            }
        }
        None
    }
}
