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

/// Equations between positions that were met this well before the jump, relative
/// to their terms, still hold after it: positions do not jump.
const MET: f64 = 1e-9;

/// Largest error of an equation at the end, relative to its terms.
const ERROR: f64 = 1e-10;

/// A symbol to solve for, which can be the derivative of another.
struct Unknown {
    symbol: usize,
    /// Its own derivative, if the model uses it.
    rate: Option<usize>,
    size: f64,
}

/// Where a slope belongs.
struct Part {
    entry: usize,
    row: usize,
    column: usize,
    /// Whether it is the slope by the derivative of the unknown.
    is_rate: bool,
}

/// The balance of impulses in one mode.
pub(crate) struct Balance {
    unknowns: Vec<Unknown>,
    residual: Tape,
    slopes: Tape,
    parts: Vec<Part>,
    /// Number of entries of the matrix.
    entries: usize,
    /// Which equations contain derivatives.
    dynamic: Vec<bool>,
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
            let orders = (0..u32::MAX).take_while(|order| find(*order).is_some()).count();
            let highest = u32::try_from(orders).ok()?.checked_sub(1)?;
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
        let (mut slopes, mut parts, mut entries) = (Vec::new(), Vec::new(), 0);
        let mut dynamic = vec![false; rows.len()];
        for (column, list) in lists.iter().enumerate() {
            for (&row, list) in list {
                for &(slope, is_rate) in list {
                    parts.push(Part { entry: entries, row, column, is_rate });
                    slopes.push(slope);
                    dynamic[row] |= is_rate;
                }
                entries += 1;
            }
        }
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        Some(Self {
            unknowns,
            residual: Tape::new(&graph, &rows, count, parameters, &[]),
            slopes: Tape::new(&graph, &slopes, count, parameters, &[]),
            parts,
            entries,
            dynamic,
            solver: solver(Pattern::new(&shape)).ok()?,
        })
    }

    /// The integrated symbols, which are what matters.
    pub fn states(&self) -> impl Iterator<Item = usize> + '_ {
        self.unknowns.iter().filter(|unknown| unknown.rate.is_some()).map(|u| u.symbol)
    }

    /// Variables after the jump from the given values, or `None` if the balance
    /// does not determine the integrated ones. Those that have no finite value
    /// during the jump, such as impacting forces, are left out.
    pub fn solve(&mut self, context: &Context, before: &[f64]) -> Option<Vec<(usize, f64)>> {
        let first = self.step(context, before, LENGTHS[0])?;
        let second = self.step(context, before, LENGTHS[1])?;
        let mut found = Vec::new();
        for unknown in &self.unknowns {
            for symbol in [Some(unknown.symbol), unknown.rate].into_iter().flatten() {
                let (a, b) = (first[symbol], second[symbol]);
                let size = a.abs().max(before[symbol].abs()).max(unknown.size);
                // Also false for values that are not numbers.
                if (a - b).abs() <= AGREE * size {
                    found.push((symbol, a));
                } else if unknown.rate.is_some_and(|rate| rate != symbol) {
                    return None;
                }
            }
        }
        Some(found)
    }

    /// For each equation, how large its terms are.
    fn terms(&self, slopes: &[f64], values: &[f64]) -> Vec<f64> {
        let mut terms = vec![0.0; self.unknowns.len()];
        for (part, slope) in self.parts.iter().zip(slopes) {
            let unknown = &self.unknowns[part.column];
            let symbol = if part.is_rate { unknown.rate } else { None };
            let value = values[symbol.unwrap_or(unknown.symbol)].abs() + unknown.size;
            terms[part.row] += slope.abs() * value;
        }
        terms
    }

    fn step(&mut self, context: &Context, before: &[f64], length: f64) -> Option<Vec<f64>> {
        let mut values = before.to_vec();
        self.unknowns.iter().filter_map(|unknown| unknown.rate).for_each(|k| values[k] = 0.0);
        let mut offset = context.run(&self.residual, &values);
        let terms = self.terms(&context.run(&self.slopes, &values), &values);
        for ((offset, terms), dynamic) in offset.iter_mut().zip(terms).zip(&self.dynamic) {
            if *dynamic || offset.abs() > MET * terms {
                *offset = 0.0;
            }
        }
        // Changes of positions are too small to be seen in their values.
        let mut moved = vec![0.0; self.unknowns.len()];
        let mut calm = 0;
        for _ in 0..50 {
            let mut change = context.run(&self.residual, &values);
            change.iter_mut().zip(&offset).for_each(|(error, offset)| *error -= offset);
            let slopes = context.run(&self.slopes, &values);
            if calm >= 2 {
                let terms = self.terms(&slopes, &values);
                let met = change.iter().zip(terms).all(|(e, terms)| e.abs() <= ERROR * terms);
                return met.then_some(values);
            }
            let mut matrix = vec![0.0; self.entries];
            for (part, slope) in self.parts.iter().zip(slopes) {
                // Algebraic variables are found as impulses, so that all
                // columns have similar sizes.
                let state = self.unknowns[part.column].rate.is_some();
                matrix[part.entry] += if part.is_rate || !state { slope / length } else { slope };
            }
            self.solver.factor(&matrix).ok()?;
            self.solver.solve(&mut change);
            let mut largest = 0.0_f64;
            for ((unknown, change), moved) in self.unknowns.iter().zip(&change).zip(&mut moved) {
                *moved -= change;
                if let Some(rate) = unknown.rate {
                    values[unknown.symbol] = before[unknown.symbol] + *moved;
                    values[rate] = *moved / length;
                    let size = values[unknown.symbol].abs() + unknown.size;
                    largest = largest.max(change.abs() / size);
                } else {
                    values[unknown.symbol] = before[unknown.symbol] + *moved / length;
                }
                if !values[unknown.symbol].is_finite() {
                    return None;
                }
            }
            calm = if largest <= 1e-13 { calm + 1 } else { 0 };
        }
        None
    }
}
