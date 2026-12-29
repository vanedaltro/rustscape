//! Index reduction and the choice of states.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, Environment, ExprId, Graph, HostFunction, HostId, Op,
    Partial, Table,
};

use crate::fold::{binary, simplify};
use crate::scalar::{Point, Scalar, SymbolId, Symbols};
use crate::structure::{Incidence, Matching};

/// Differentiating an equation more often than this means that the model is
/// singular in a way the structure does not show.
const MAX_ORDER: u32 = 30;

/// How much rather a quantity is computed than integrated if the model has no
/// derivative of it. Such a quantity may jump at an event, as the current `s*i`
/// of a switch does, while the solver keeps what it integrates.
const COMPUTED: f64 = 10.0;

/// What rounding leaves of numbers that cancel is a smaller share of them.
const SMALL_BUT_LEFT: f64 = 1e-9;

/// The preference counts only for entries of at least this size.
const RELIABLE: f64 = 0.05;

/// An equation, possibly the time derivative of another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reduced {
    pub scalar: Scalar,
    /// How many times the model equation was differentiated.
    pub order: u32,
    /// The time derivative of this equation, if it was needed.
    pub next: Option<usize>,
    pub unknowns: Vec<SymbolId>,
}

/// A row of the matrix that decides which derivatives can be computed from
/// differentiated constraints.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    order: u32,
    entries: Vec<(SymbolId, ExprId)>,
    /// Typical size of the entries, unless they come from a host function, whose
    /// values are not known before the run.
    size: Option<f64>,
}

/// How a system avoids drifting away from its constraints.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Selection {
    /// These derivatives are computed from differentiated constraints instead
    /// of being integrated. All constraints hold at every step.
    Dummies(BTreeSet<SymbolId>),
    /// Everything is integrated and must be moved back onto the constraints
    /// after each step. Used where no valid choice of states exists.
    Projection,
}

/// A structurally solvable system before states are chosen.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Index {
    pub equations: Vec<Reduced>,
    /// The highest derivative of each remaining unknown.
    pub highest: Vec<SymbolId>,
    /// Constraint rows of each block that has any.
    constraints: Vec<Vec<Row>>,
    /// Whether entries far below the largest one of a constraint count, too.
    lenient: bool,
    /// Derivatives that only the differentiated equations have.
    added: BTreeSet<SymbolId>,
}

/// The time derivative of an expression.
fn total_derivative(
    graph: &mut Graph,
    symbols: &mut Symbols,
    hosts: &[HostFunction],
    root: ExprId,
    notes: &mut Vec<Diagnostic>,
) -> Result<ExprId, Diagnostic> {
    let mut atoms = Vec::new();
    for id in graph.reachable(&[root]) {
        let Some(symbol) = SymbolId::of(graph.op(id)) else { continue };
        if symbols.changes(symbol)? {
            atoms.push((id, Some(symbol)));
        }
    }
    atoms.push((graph.time(), None));
    let mut sum = graph.constant(0.0);
    for (atom, symbol) in atoms {
        let slope = graph.differentiate(root, atom, hosts, DEFAULT_SIZE_LIMIT)?;
        notes.extend(slope.notes);
        let Some(mut term) = slope.expression else { continue };
        if let Some(symbol) = symbol {
            let rate = symbols.derivative(symbol).expr(graph);
            term = binary(graph, BinaryOp::Multiply, term, rate);
        }
        sum = binary(graph, BinaryOp::Add, sum, term);
    }
    Ok(graph.rewrite(&[sum], |graph, op, _| simplify(graph, op))[0])
}

impl Index {
    /// Differentiates constraints with Pantelides' algorithm until the highest
    /// derivatives can all be determined.
    ///
    /// The equations must be matchable when derivatives count as the unknown
    /// they belong to. Derivatives in `demanded` are determined even if no
    /// equation contains them. `nominal` gives the typical size of each base symbol.
    #[allow(clippy::too_many_arguments)]
    pub fn reduce(
        graph: &mut Graph,
        symbols: &mut Symbols,
        hosts: &[HostFunction],
        equations: Vec<Scalar>,
        bases: &[SymbolId],
        demanded: &[SymbolId],
        nominal: &impl Fn(SymbolId) -> f64,
        parameters: &[f64],
        notes: &mut Vec<Diagnostic>,
    ) -> Result<Self, Diagnostic> {
        let mut equations: Vec<Reduced> = equations
            .into_iter()
            .map(|scalar| {
                let unknowns = symbols.unknowns(graph, scalar.residual);
                Reduced { scalar, order: 0, next: None, unknowns }
            })
            .collect();
        let mut highest: HashMap<SymbolId, SymbolId> = bases.iter().map(|b| (*b, *b)).collect();
        for &unknown in equations.iter().flat_map(|e| &e.unknowns).chain(demanded) {
            let top = highest.entry(symbols.base(unknown)).or_insert(unknown);
            if symbols.get(unknown).order > symbols.get(*top).order {
                *top = unknown;
            }
        }

        let own = highest.clone();

        // Most equations need no differentiation and are matched at once.
        let columns: Vec<SymbolId> = bases.iter().map(|b| highest[b]).collect();
        let position: HashMap<SymbolId, usize> =
            columns.iter().enumerate().map(|(i, s)| (*s, i)).collect();
        let rows = equations
            .iter()
            .map(|e| e.unknowns.iter().filter_map(|u| position.get(u).copied()).collect())
            .collect();
        let start = Incidence { rows, columns: columns.len() }.matching();
        let mut matched: HashMap<SymbolId, usize> = start
            .rows
            .iter()
            .enumerate()
            .filter_map(|(row, column)| column.map(|column| (columns[column], row)))
            .collect();

        for first in (0..equations.len()).filter(|row| start.rows[*row].is_none()) {
            let mut row = first;
            loop {
                let (rows, unknowns, end) = search(&equations, symbols, &highest, &matched, row);
                if let Some(path) = end {
                    for (equation, unknown) in path {
                        matched.insert(unknown, equation);
                    }
                    break;
                }
                if equations[row].order >= MAX_ORDER {
                    return Err(Diagnostic::error(
                        "unsolvable",
                        "these equations cannot be solved however often they are differentiated",
                    ));
                }
                for &unknown in &unknowns {
                    let rate = symbols.derivative(unknown);
                    highest.insert(symbols.base(unknown), rate);
                }
                for &equation in &rows {
                    let Reduced { scalar, order, .. } = equations[equation];
                    let residual = total_derivative(graph, symbols, hosts, scalar.residual, notes)?;
                    equations[equation].next = Some(equations.len());
                    equations.push(Reduced {
                        scalar: Scalar { residual, ..scalar },
                        order: order + 1,
                        next: None,
                        unknowns: symbols.unknowns(graph, residual),
                    });
                }
                for unknown in unknowns {
                    if let Some(equation) = matched.remove(&unknown) {
                        let rate = symbols.derivative(unknown);
                        matched.insert(rate, equations[equation].next.unwrap_or(equation));
                    }
                }
                row = equations[row].next.unwrap_or(row);
            }
        }
        let highest: Vec<SymbolId> = bases.iter().map(|b| highest[b]).collect();
        let added = bases.iter().zip(&highest).filter(|(base, top)| own[*base] != **top);
        let added = added.map(|(_, top)| *top).collect();
        let mut index = Self { equations, highest, constraints: Vec::new(), lenient: false, added };
        index.collect_constraints(graph, symbols, hosts, &matched, nominal, parameters, notes)?;
        Ok(index)
    }

    /// Whether some states are tied to each other.
    pub fn has_constraints(&self) -> bool {
        !self.constraints.is_empty()
    }

    /// Whether the slopes that decide the choice of states depend on time or
    /// on anything that is computed.
    pub fn slopes_vary(&self, graph: &Graph) -> bool {
        let entries = self.constraints.iter().flatten().flat_map(|row| &row.entries);
        let slopes: Vec<ExprId> = entries.map(|(_, slope)| *slope).collect();
        let mut parts = graph.reachable(&slopes).into_iter();
        parts.any(|id| matches!(graph.op(id), Op::Time | Op::Variable(_)))
    }

    /// Whether these slopes depend on nothing but adjustable parameters.
    pub fn slopes_are_fixed(&self, graph: &Graph) -> bool {
        let entries = self.constraints.iter().flatten().flat_map(|row| &row.entries);
        let slopes: Vec<ExprId> = entries.map(|(_, slope)| *slope).collect();
        graph.reachable(&slopes).into_iter().all(|id| {
            matches!(
                graph.op(id),
                Op::Constant(_)
                    | Op::Parameter(_)
                    | Op::Unary(..)
                    | Op::Binary(..)
                    | Op::Select(..)
                    | Op::Lookup(..)
                    | Op::Inside(..)
            )
        })
    }

    /// Positions of the equations that determine the highest derivatives.
    pub fn top(&self) -> Vec<usize> {
        (0..self.equations.len()).filter(|e| self.equations[*e].next.is_none()).collect()
    }

    /// Finds the matrix entries needed to choose states, block by block.
    #[allow(clippy::too_many_arguments)]
    fn collect_constraints(
        &mut self,
        graph: &mut Graph,
        symbols: &Symbols,
        hosts: &[HostFunction],
        matched: &HashMap<SymbolId, usize>,
        nominal: &impl Fn(SymbolId) -> f64,
        parameters: &[f64],
        notes: &mut Vec<Diagnostic>,
    ) -> Result<(), Diagnostic> {
        if self.equations.iter().all(|e| e.next.is_none()) {
            return Ok(());
        }
        let top = self.top();
        let row_of: HashMap<usize, usize> = top.iter().enumerate().map(|(i, e)| (*e, i)).collect();
        let column_of: HashMap<SymbolId, usize> =
            self.highest.iter().enumerate().map(|(i, s)| (*s, i)).collect();
        let rows = top
            .iter()
            .map(|e| {
                let unknowns = &self.equations[*e].unknowns;
                unknowns.iter().filter_map(|u| column_of.get(u).copied()).collect()
            })
            .collect();
        let incidence = Incidence { rows, columns: self.highest.len() };
        let mut pairs =
            Matching { rows: vec![None; top.len()], columns: vec![None; self.highest.len()] };
        for (unknown, equation) in matched {
            if let (Some(&row), Some(&column)) = (row_of.get(equation), column_of.get(unknown)) {
                pairs.rows[row] = Some(column);
                pairs.columns[column] = Some(row);
            }
        }
        let point = generic_point(symbols, nominal);
        let point = Point { time: 0.1, symbols: &point, parameters, host: None };
        let point = Typical(point);
        for block in incidence.blocks(&pairs) {
            let mut list = Vec::new();
            for &row in &block {
                let equation = &self.equations[top[row]];
                if equation.order == 0 {
                    continue;
                }
                let mut entries = Vec::new();
                for &column in &block {
                    let unknown = self.highest[column_for(&pairs, column)];
                    if !equation.unknowns.contains(&unknown) {
                        continue;
                    }
                    let atom = unknown.expr(graph);
                    let slope = graph.differentiate(
                        equation.scalar.residual,
                        atom,
                        hosts,
                        DEFAULT_SIZE_LIMIT,
                    )?;
                    notes.extend(slope.notes);
                    entries.extend(slope.expression.map(|slope| (unknown, slope)));
                }
                let size = entries
                    .iter()
                    .map(|(u, slope)| graph.evaluate(*slope, &point) * nominal(symbols.base(*u)))
                    .filter(|size| size.is_finite())
                    .fold(0.0, |largest: f64, size| largest.max(size.abs()));
                let size = (size > 0.0).then_some(size);
                list.push(Row { order: equation.order, entries, size });
            }
            if !list.is_empty() {
                self.constraints.push(list);
            }
        }
        Ok(())
    }

    /// Lets small entries count, unless they are what rounding leaves of larger ones,
    /// and forgets the typical size of the constraints. Where sources hold a junction at
    /// some volts, its slope at typical values is so large that nothing else counts
    /// beside it, although the constraints do not depend on each other.
    pub fn accept_small(&mut self) {
        self.lenient = true;
        self.constraints.iter_mut().flatten().for_each(|row| row.size = None);
    }

    /// Chooses states at a point. Returns the choice and how far it is from
    /// being singular, or `None` if every choice is closer than `tolerance`.
    pub fn choose(
        &self,
        graph: &Graph,
        symbols: &Symbols,
        point: &impl Environment<f64>,
        weight: &impl Fn(SymbolId) -> f64,
        tolerance: f64,
    ) -> Option<(BTreeSet<SymbolId>, f64)> {
        self.pivot(graph, symbols, point, weight, tolerance, None)
    }

    /// How far an earlier choice is from being singular at a point.
    pub fn quality(
        &self,
        graph: &Graph,
        symbols: &Symbols,
        point: &impl Environment<f64>,
        weight: &impl Fn(SymbolId) -> f64,
        chosen: &BTreeSet<SymbolId>,
    ) -> f64 {
        self.pivot(graph, symbols, point, weight, 0.0, Some(chosen)).map_or(0.0, |(_, q)| q)
    }

    /// Eliminates the constraint rows, taking the largest entry of each as the
    /// derivative it determines, with a preference for those the model lacks.
    /// Lower orders of the same constraint have the same entries, one
    /// derivative down.
    fn pivot(
        &self,
        graph: &Graph,
        symbols: &Symbols,
        point: &impl Environment<f64>,
        weight: &impl Fn(SymbolId) -> f64,
        tolerance: f64,
        allowed: Option<&BTreeSet<SymbolId>>,
    ) -> Option<(BTreeSet<SymbolId>, f64)> {
        let mut dummies = BTreeSet::new();
        let mut quality = f64::INFINITY;
        for block in &self.constraints {
            let mut rows: Vec<(u32, BTreeMap<SymbolId, f64>)> = Vec::new();
            for (number, row) in block.iter().enumerate() {
                let slopes: Vec<ExprId> = row.entries.iter().map(|(_, slope)| *slope).collect();
                let mut values = graph.evaluate_all(&slopes, point);
                for (value, (unknown, _)) in values.iter_mut().zip(&row.entries) {
                    *value *= weight(symbols.base(*unknown));
                }
                let size = row.size.unwrap_or_else(|| largest(&values));
                let entries = row.entries.iter().zip(values).map(|((unknown, _), value)| {
                    // An entry that cannot be evaluated here is taken to be
                    // of typical size.
                    let value = value / size;
                    let is_known = value.is_finite();
                    (*unknown, if is_known { value } else { generic_slope(number, *unknown) })
                });
                rows.push((row.order, entries.collect()));
            }
            self.level_columns(&mut rows);
            // Symbols still available at this level, by highest derivative.
            let mut available: Option<BTreeSet<SymbolId>> = None;
            let mut level = 0;
            while rows.iter().any(|(order, _)| *order > level) {
                let mut taken: Vec<(SymbolId, BTreeMap<SymbolId, f64>)> = Vec::new();
                // Where each pivot is in this list.
                let mut place: HashMap<SymbolId, usize> = HashMap::new();
                for (_, row) in rows.iter().filter(|(order, _)| *order > level) {
                    let mut row = row.clone();
                    // The largest number that each entry was computed from.
                    let mut origin = if self.lenient { row.clone() } else { BTreeMap::new() };
                    // Only few earlier rows matter in a large network. A row has none
                    // of the pivots before its own, so that all come in order.
                    let mut due: BTreeSet<usize> =
                        row.keys().filter_map(|unknown| place.get(unknown).copied()).collect();
                    while let Some(next) = due.pop_first() {
                        let (pivot, other) = &taken[next];
                        let Some(factor) = row.remove(pivot) else { continue };
                        let factor = factor / other[pivot];
                        for (unknown, value) in other {
                            if unknown != pivot {
                                *row.entry(*unknown).or_insert(0.0) -= factor * value;
                                if self.lenient {
                                    let largest = origin.entry(*unknown).or_insert(0.0);
                                    *largest = largest.abs().max((factor * value).abs());
                                }
                                due.extend(place.get(unknown));
                            }
                        }
                    }
                    let mut best: Option<(SymbolId, f64)> = None;
                    let worth = |unknown: SymbolId, size: f64| {
                        let preferred = size > RELIABLE && self.added.contains(&unknown);
                        if preferred { COMPUTED * size } else { size }
                    };
                    for (unknown, value) in &row {
                        let lowered = lower(symbols, *unknown, level);
                        let open = available.as_ref().is_none_or(|a| a.contains(unknown))
                            && lowered.is_some_and(|l| {
                                symbols.get(l).order > 0 && allowed.is_none_or(|a| a.contains(&l))
                            });
                        let own = worth(*unknown, value.abs());
                        if open && best.is_none_or(|(other, size)| own > worth(other, size)) {
                            best = Some((*unknown, value.abs()));
                        }
                    }
                    let (pivot, size) = best?;
                    let is_left = origin
                        .get(&pivot)
                        .is_some_and(|origin| size > SMALL_BUT_LEFT * origin.abs());
                    if size <= tolerance && !is_left {
                        return None;
                    }
                    quality = quality.min(size);
                    place.insert(pivot, taken.len());
                    taken.push((pivot, row));
                }
                for (pivot, _) in &taken {
                    dummies.extend(lower(symbols, *pivot, level));
                }
                available = Some(taken.into_iter().map(|(pivot, _)| pivot).collect());
                level += 1;
            }
        }
        Some((dummies, quality))
    }
}

impl Index {
    /// Nobody knows the typical size of a derivative that the model lacks, so
    /// its largest entry counts as one.
    fn level_columns(&self, rows: &mut [(u32, BTreeMap<SymbolId, f64>)]) {
        for unknown in &self.added {
            let column = || rows.iter().filter_map(|(_, row)| row.get(unknown));
            let largest = column().fold(0.0_f64, |largest, value| largest.max(value.abs()));
            if largest > 1e-12 {
                let own = rows.iter_mut().filter_map(|(_, row)| row.get_mut(unknown));
                own.for_each(|value| *value /= largest);
            }
        }
    }
}

/// The symbol `steps` derivatives below another.
fn lower(symbols: &Symbols, symbol: SymbolId, steps: u32) -> Option<SymbolId> {
    let order = symbols.get(symbol).order.checked_sub(steps)?;
    (0..order).try_fold(symbols.base(symbol), |id, _| symbols.next(id))
}

fn column_for(pairs: &Matching, row: usize) -> usize {
    pairs.rows[row].unwrap_or(row)
}

/// Looks for an unmatched highest derivative that `start` can use, possibly by
/// giving matched equations other partners. Returns the visited equations and
/// unknowns, and the new pairs if the search succeeds.
#[allow(clippy::type_complexity)]
fn search(
    equations: &[Reduced],
    symbols: &Symbols,
    highest: &HashMap<SymbolId, SymbolId>,
    matched: &HashMap<SymbolId, usize>,
    start: usize,
) -> (Vec<usize>, Vec<SymbolId>, Option<Vec<(usize, SymbolId)>>) {
    let mut rows = vec![start];
    let mut unknowns = Vec::new();
    // The unknown through which each equation was reached, and from where.
    let mut parent: HashMap<usize, (usize, SymbolId)> = HashMap::new();
    let mut seen: BTreeSet<SymbolId> = BTreeSet::new();
    let mut position = 0;
    while let Some(&row) = rows.get(position) {
        position += 1;
        for &unknown in &equations[row].unknowns {
            if highest[&symbols.base(unknown)] != unknown || !seen.insert(unknown) {
                continue;
            }
            unknowns.push(unknown);
            let Some(&other) = matched.get(&unknown) else {
                let mut path = vec![(row, unknown)];
                let mut at = row;
                while let Some(&(previous, unknown)) = parent.get(&at) {
                    path.push((previous, unknown));
                    at = previous;
                }
                return (rows, unknowns, Some(path));
            };
            parent.insert(other, (row, unknown));
            rows.push(other);
        }
    }
    (rows, unknowns, None)
}

/// The largest finite size in a list, or 1 if there is nothing but zeros.
fn largest(values: &[f64]) -> f64 {
    let sizes = values.iter().map(|value| value.abs()).filter(|size| size.is_finite());
    let largest = sizes.fold(0.0, f64::max);
    if largest > 0.0 { largest } else { 1.0 }
}

/// A slope of typical size for a row and an unknown. No two are the same, so
/// that rows without any known slope do not look like each other.
fn generic_slope(row: usize, unknown: SymbolId) -> f64 {
    let mixed = (row as u64 + 1)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .wrapping_add(unknown.index() as u64 + 1)
        .wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 31)).wrapping_mul(0x94d0_49bb_1331_11eb);
    let part = u32::try_from(mixed >> 32).unwrap_or(u32::MAX);
    0.6 + 0.4 * f64::from(part) / f64::from(u32::MAX)
}

/// A generic point at which tables have slopes of typical size. Their actual
/// slope there says nothing: the point may lie outside the data, where a table
/// can be constant.
pub(crate) struct Typical<'a>(pub Point<'a>);

impl Environment<f64> for Typical<'_> {
    fn atom(&self, graph: &Graph, atom: &Op, element: u32) -> f64 {
        self.0.atom(graph, atom, element)
    }

    fn call(&self, host: HostId, arguments: &[f64]) -> f64 {
        self.0.call(host, arguments)
    }

    fn lookup(&self, table: &Table, partial: Partial, point: &[f64]) -> f64 {
        table.typical(partial, point)
    }
}

/// Values of typical size with no special relation to each other, so that
/// nothing cancels by accident.
pub(crate) fn generic_point(symbols: &Symbols, nominal: &impl Fn(SymbolId) -> f64) -> Vec<f64> {
    let mut fraction = 0.0_f64;
    (0..symbols.list.len())
        .map(|index| {
            fraction = (fraction + 0.618_033_988_749_894_9).fract();
            nominal(symbols.base(SymbolId::new(index))) * (0.6 + 0.4 * fraction)
        })
        .collect()
}
