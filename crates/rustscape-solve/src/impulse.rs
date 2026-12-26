//! Jumps of states that conserve what flows between components.
//!
//! When two spinning parts lock, their speeds jump. The torque between them is
//! then infinite for no time, but its integral, the impulse, is finite and acts
//! on both with opposite signs. A single step of backward Euler over a time
//! that is almost zero describes exactly this: finite flows and forces have no
//! effect in so short a time, and what remains is the balance of impulses.

use std::collections::BTreeMap;

use rustscape_compile::{CompiledModel, Mode, SymbolKind};
use rustscape_ir::{BinaryOp, ExprId, HostFunction};

use crate::constrained::{Constrained, Goal, symbols_in, variable};
use crate::linear::{LinearSolver, Pattern, solver};
use crate::plan::{Context, Plan};
use crate::tape::{Slopes, Tape};

/// Lengths of the step in seconds. The results of both must agree.
const LENGTHS: [f64; 2] = [1e-20, 1e-22];

/// Largest relative difference between them.
const AGREE: f64 = 1e-10;

/// Equations between positions that were met this well before the jump, relative
/// to their terms, still hold after it: positions do not jump.
const MET: f64 = 1e-9;

/// A variable that changes more slowly than this during the jump, relative to
/// its typical size and in 1/s, does not take part in it.
const CALM: f64 = 1e6;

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
    /// Its position among the slopes.
    slope: usize,
    entry: usize,
    row: usize,
    column: usize,
    /// Whether it is the slope by the derivative of the unknown.
    is_rate: bool,
}

/// The value of a symbol after a jump.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Landing {
    pub symbol: usize,
    pub value: f64,
    /// Changes up to this size do not matter to the balance.
    pub tolerance: f64,
}

/// What happens during a jump, as if it took a very short time.
#[derive(Debug, Clone)]
pub(crate) struct Passage {
    /// That time in seconds.
    pub length: f64,
    /// A value for each symbol of the model. Forces and other flows that act
    /// suddenly are so large that their product with the length is the impulse.
    pub values: Vec<f64>,
    pub landings: Vec<Landing>,
}

/// The balance of impulses in one mode.
pub(crate) struct Balance {
    unknowns: Vec<Unknown>,
    residual: Tape,
    slopes: Slopes,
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
        let hosts = &model.model().hosts;
        let counts = |symbol: usize| place.contains_key(&symbol);
        let sizes = (count, parameters);
        let (slopes, pairs) = Slopes::new(&mut graph, &rows, hosts, counts, sizes, &[]).ok()?;
        let mut lists: Vec<BTreeMap<usize, Vec<(usize, bool)>>> =
            vec![BTreeMap::new(); unknowns.len()];
        for (position, (row, symbol)) in pairs.into_iter().enumerate() {
            let (column, is_rate) = place[&symbol];
            lists[column].entry(row).or_default().push((position, is_rate));
        }
        let (mut parts, mut entries) = (Vec::new(), 0);
        let mut dynamic = vec![false; rows.len()];
        for (column, list) in lists.iter().enumerate() {
            for (&row, list) in list {
                for &(slope, is_rate) in list {
                    parts.push(Part { slope, entry: entries, row, column, is_rate });
                    dynamic[row] |= is_rate;
                }
                entries += 1;
            }
        }
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        Some(Self {
            unknowns,
            residual: Tape::new(&graph, &rows, count, parameters, &[]),
            slopes,
            parts,
            entries,
            dynamic,
            solver: solver(Pattern::new(&shape)).ok()?,
        })
    }

    /// A slope for each part.
    fn derive(&self, context: &Context, values: &[f64]) -> Vec<f64> {
        let slopes = context.derive(&self.slopes, values);
        self.parts.iter().map(|part| slopes[part.slope]).collect()
    }

    /// The integrated symbols, which are what matters.
    pub fn states(&self) -> impl Iterator<Item = usize> + '_ {
        self.unknowns.iter().filter(|unknown| unknown.rate.is_some()).map(|u| u.symbol)
    }

    /// The highest derivative that the model has of each variable, or the
    /// variable itself. These follow from the equations and are free to jump.
    pub fn highest(&self) -> impl Iterator<Item = usize> + '_ {
        self.unknowns.iter().map(|unknown| unknown.rate.unwrap_or(unknown.symbol))
    }

    /// Variables after the jump from the given values, or `None` if the balance
    /// does not determine the integrated ones. Those that have no finite value
    /// during the jump, such as impacting forces, are left out. `late` is how
    /// many seconds after the exact time of its event the jump may be.
    pub fn solve(&mut self, context: &Context, before: &[f64], late: f64) -> Option<Vec<Landing>> {
        self.pass(context, before, late).map(|passage| passage.landings)
    }

    /// Like [`Balance::solve`], and also tells what acts during the jump.
    pub fn pass(&mut self, context: &Context, before: &[f64], late: f64) -> Option<Passage> {
        let first = self.step(context, before, LENGTHS[0], late)?;
        let second = self.step(context, before, LENGTHS[1], late)?;
        let slopes = self.derive(context, before);
        let drift = self.drift(&slopes, before, late);
        // How far each variable has to move to close these gaps alone.
        let mut gaps = vec![0.0_f64; self.unknowns.len()];
        for (part, slope) in self.parts.iter().zip(&slopes) {
            if !self.dynamic[part.row] && *slope != 0.0 {
                gaps[part.column] = gaps[part.column].max(drift[part.row] / slope.abs());
            }
        }
        let mut found = Vec::new();
        for (unknown, gap) in self.unknowns.iter().zip(gaps) {
            for symbol in [Some(unknown.symbol), unknown.rate].into_iter().flatten() {
                let (a, b) = (first[symbol], second[symbol]);
                let size = a.abs().max(before[symbol].abs()).max(unknown.size);
                // Also false for values that are not numbers.
                if (a - b).abs() <= AGREE * size {
                    let gap = if symbol == unknown.symbol { gap } else { 0.0 };
                    let tolerance = MET * (a.abs() + unknown.size) + gap;
                    found.push(Landing { symbol, value: a, tolerance });
                } else if unknown.rate.is_some_and(|rate| rate != symbol) {
                    return None;
                }
            }
        }
        Some(Passage { length: LENGTHS[0], values: first, landings: found })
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

    /// For each equation, how much its error can grow in a short time. Fast parts
    /// pass the point where they meet by a little until the event is found.
    fn drift(&self, slopes: &[f64], before: &[f64], time: f64) -> Vec<f64> {
        let mut drift = vec![0.0; self.unknowns.len()];
        for (part, slope) in self.parts.iter().zip(slopes).filter(|(part, _)| !part.is_rate) {
            if let Some(rate) = self.unknowns[part.column].rate {
                drift[part.row] += (slope * before[rate]).abs() * time;
            }
        }
        drift
    }

    fn step(
        &mut self,
        context: &Context,
        before: &[f64],
        length: f64,
        late: f64,
    ) -> Option<Vec<f64>> {
        let mut values = before.to_vec();
        self.unknowns.iter().filter_map(|unknown| unknown.rate).for_each(|k| values[k] = 0.0);
        let mut offset = context.run(&self.residual, &values);
        let slopes = self.derive(context, &values);
        let (terms, drift) = (self.terms(&slopes, &values), self.drift(&slopes, before, late));
        let allowed = terms.iter().zip(drift).map(|(terms, drift)| MET * terms + drift);
        for ((offset, allowed), dynamic) in offset.iter_mut().zip(allowed).zip(&self.dynamic) {
            if *dynamic || offset.abs() > allowed {
                *offset = 0.0;
            }
        }
        // Changes of positions are too small to be seen in their values. Half
        // seen, they would only add rounding errors.
        let unseen = |unknown: &Unknown, moved: f64| moved.abs() <= CALM * unknown.size * length;
        let mut moved = vec![0.0; self.unknowns.len()];
        let mut calm = 0;
        for _ in 0..50 {
            let mut change = context.run(&self.residual, &values);
            change.iter_mut().zip(&offset).for_each(|(error, offset)| *error -= offset);
            let slopes = self.derive(context, &values);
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
                    let seen = if unseen(unknown, *moved) { 0.0 } else { *moved };
                    values[unknown.symbol] = before[unknown.symbol] + seen;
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

/// Values of all symbols such that the given ones have wanted values.
///
/// A system can integrate rates that it introduced itself, such as that of a
/// distance. The model does not know them, so a balance does not find them.
/// They follow here from the equations, which include differentiated ones.
/// `count` is the number of symbols of the model. Returns `None` if the system
/// integrates no such rates or if they cannot be found.
pub(crate) fn reach(
    plan: &Plan,
    hosts: &[HostFunction],
    context: &Context,
    values: &[f64],
    (targets, count): (&[Landing], usize),
) -> Option<Vec<f64>> {
    let hidden = plan.states.iter().map(|state| state.symbol).filter(|symbol| *symbol >= count);
    let mut columns: Vec<usize> = hidden.collect();
    if columns.is_empty() {
        return None;
    }
    let known: Vec<usize> = plan.states.iter().map(|state| state.symbol).collect();
    columns.extend(plan.unknowns.iter().map(|id| id.index()));
    let columns: Vec<(usize, f64)> = columns.into_iter().map(|k| (k, plan.sizes[k])).collect();
    let mut graph = plan.graph().clone();
    let definitions: BTreeMap<usize, ExprId> =
        plan.system.eliminated().iter().map(|(id, value)| (id.index(), *value)).collect();
    let mut rows = plan.system.equations().to_vec();
    for target in targets.iter().filter(|target| !known.contains(&target.symbol)) {
        let own = definitions.get(&target.symbol).copied();
        let own = own.unwrap_or_else(|| variable(&mut graph, target.symbol));
        let value = graph.constant(target.value);
        rows.push(graph.binary(BinaryOp::Subtract, own, value));
    }
    let goals: Vec<Goal> =
        columns.iter().map(|(k, _)| Goal { value: values[*k], weight: 1e-9 }).collect();
    let bounds = vec![(f64::NEG_INFINITY, f64::INFINITY); columns.len()];
    let (counts, shift) = ((values.len(), context.parameters.len()), vec![0.0; rows.len()]);
    let mut equations =
        Constrained::new(&mut graph, &rows, columns, hosts, counts, &plan.conditions).ok()?;
    let mut values = values.to_vec();
    equations.solve(context, &mut values, &goals, &bounds, &shift).ok()?;
    Some(values)
}
