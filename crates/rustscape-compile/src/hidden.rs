//! Brings constraints to light that only a sum of equations shows.
//!
//! Three coils that lead into a circuit without another way out have currents
//! that add up to zero. No single equation says so: each balance of currents
//! also has flows of its own, which cancel in the sum of all balances. The
//! structure of the equations then promises that each current can be integrated,
//! and the equations for their rates have no unique solution.
//!
//! Such a sum takes the place of one of its equations here. Index reduction
//! finds the constraint afterwards like any other.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{BinaryOp, ExprId, Graph, Op, UnaryOp};

use crate::fold::{binary, scale};
use crate::scalar::{Scalar, SymbolId, Symbols};

/// Whole factors above this are given up. They stay exact below it, so that a
/// term is only taken to cancel if it does.
const LARGEST: i64 = 1 << 40;

/// Sums may have this many times the terms of the equations before the search
/// ends. Balances of flows get shorter when they are added.
const GROWTH: usize = 4;

/// A part of a sum: an expression and the bits of its positive factor. Whole
/// factors are kept apart, so this is one for them.
type Term = (ExprId, u64);

/// A sum of terms with whole factors.
type Sum = BTreeMap<Term, i64>;

fn whole(value: f64) -> Option<i64> {
    // The bound is far below the size at which whole numbers lose digits.
    #[allow(clippy::cast_possible_truncation)]
    let number = value as i64;
    #[allow(clippy::cast_precision_loss)]
    let same = number as f64 == value;
    (same && number != 0 && number.abs() <= LARGEST).then_some(number)
}

/// Reads an expression as a sum. `None` if its factors are out of bounds.
fn terms(graph: &Graph, root: ExprId) -> Option<Sum> {
    let mut sum = Sum::new();
    // Operands have smaller numbers than what uses them, so that each part is
    // read once with the sum of its factors.
    let mut pending = BTreeMap::from([(root, 1.0)]);
    while let Some((id, factor)) = pending.pop_last() {
        let mut push = |id: ExprId, factor: f64| *pending.entry(id).or_insert(0.0) += factor;
        match *graph.op(id) {
            Op::Unary(UnaryOp::Negate, a) => push(a, -factor),
            Op::Binary(BinaryOp::Add, a, b) => {
                push(a, factor);
                push(b, factor);
            }
            Op::Binary(BinaryOp::Subtract, a, b) => {
                push(a, factor);
                push(b, -factor);
            }
            Op::Binary(BinaryOp::Multiply, a, b) if graph.as_constant(a).is_some() => {
                push(b, factor * graph.as_constant(a)?);
            }
            Op::Binary(BinaryOp::Multiply, a, b) if graph.as_constant(b).is_some() => {
                push(a, factor * graph.as_constant(b)?);
            }
            _ if factor == 0.0 => {}
            _ if !factor.is_finite() => return None,
            _ => {
                let (own, count) = match whole(factor) {
                    Some(count) => (1.0, count),
                    None => (factor.abs(), if factor < 0.0 { -1 } else { 1 }),
                };
                sum.insert((id, own.to_bits()), count);
            }
        }
    }
    Some(sum)
}

fn divisor(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}

/// `sum` without `term`, by means of another sum that has it. `None` if the
/// factors become too large.
fn without(sum: &Sum, pivot: &Sum, term: Term) -> Option<Sum> {
    let (own, other) = (sum[&term], pivot[&term]);
    let common = divisor(own, other);
    let (own, other) = (own / common, other / common);
    let mut result = Sum::new();
    for (key, factor) in sum {
        result.insert(*key, factor.checked_mul(other)?);
    }
    for (key, factor) in pivot {
        let entry = result.entry(*key).or_insert(0);
        *entry = entry.checked_sub(factor.checked_mul(own)?)?;
    }
    result.retain(|_, factor| *factor != 0);
    let common = result.values().fold(0, |common, factor| divisor(common, *factor));
    for factor in result.values_mut() {
        *factor /= common.max(1);
    }
    result.values().all(|factor| factor.abs() <= LARGEST).then_some(result)
}

/// The equations as sums, and where their open terms occur. A term is open if
/// it contains something that the equations have to determine.
struct Search<'a> {
    graph: &'a Graph,
    symbols: &'a Symbols,
    /// The highest derivative of each base symbol.
    highest: HashMap<SymbolId, SymbolId>,
    /// Those that are left. An equation with an open term of its own cannot
    /// vanish in a sum and is dropped.
    rows: BTreeMap<usize, Sum>,
    places: BTreeMap<Term, BTreeSet<usize>>,
    open: HashMap<ExprId, bool>,
}

impl<'a> Search<'a> {
    fn new(graph: &'a Graph, symbols: &'a Symbols, equations: &[Scalar]) -> Self {
        let mut highest: HashMap<SymbolId, SymbolId> = HashMap::new();
        for unknown in equations.iter().flat_map(|e| symbols.unknowns(graph, e.residual)) {
            let top = highest.entry(symbols.base(unknown)).or_insert(unknown);
            if symbols.get(unknown).order > symbols.get(*top).order {
                *top = unknown;
            }
        }
        let (rows, places, open) = (BTreeMap::new(), BTreeMap::new(), HashMap::new());
        let mut search = Self { graph, symbols, highest, rows, places, open };
        for (row, equation) in equations.iter().enumerate() {
            if let Some(sum) = terms(graph, equation.residual) {
                search.insert(row, sum);
            }
        }
        search
    }

    fn is_open(&mut self, id: ExprId) -> bool {
        let (graph, symbols, highest) = (self.graph, self.symbols, &self.highest);
        *self.open.entry(id).or_insert_with(|| {
            let unknowns = symbols.unknowns(graph, id);
            unknowns.iter().any(|unknown| highest.get(&symbols.base(*unknown)) == Some(unknown))
        })
    }

    fn open_terms(&mut self, sum: &Sum) -> Vec<Term> {
        sum.keys().filter(|term| self.is_open(term.0)).copied().collect()
    }

    fn insert(&mut self, row: usize, sum: Sum) {
        for term in self.open_terms(&sum) {
            self.places.entry(term).or_default().insert(row);
        }
        self.rows.insert(row, sum);
    }

    /// Takes an equation out. Returns its open terms.
    fn remove(&mut self, row: usize) -> Vec<Term> {
        let Some(sum) = self.rows.remove(&row) else { return Vec::new() };
        let terms = self.open_terms(&sum);
        for term in &terms {
            if let Some(rows) = self.places.get_mut(term) {
                rows.remove(&row);
            }
        }
        terms
    }

    /// Drops equations as long as one has an open term that no other has.
    fn peel(&mut self, mut suspects: Vec<Term>) {
        while let Some(term) = suspects.pop() {
            let Some(rows) = self.places.get(&term) else { continue };
            match rows.len() {
                0 => drop(self.places.remove(&term)),
                1 => {
                    let row = rows.first().copied().unwrap_or_default();
                    suspects.extend(self.remove(row));
                }
                _ => {}
            }
        }
    }

    fn size(&self) -> usize {
        self.rows.values().map(BTreeMap::len).sum()
    }

    /// Eliminates open terms one after another. Returns the sums that have none
    /// left, each with the equation whose place it can take.
    fn run(mut self) -> Vec<(usize, Sum)> {
        let mut found = Vec::new();
        // An equation without open terms is a constraint already.
        for (row, sum) in self.rows.clone() {
            if self.open_terms(&sum).is_empty() {
                self.remove(row);
            }
        }
        self.peel(self.places.keys().copied().collect());
        let limit = GROWTH * self.size();
        while self.size() <= limit {
            let least = self.places.iter().min_by_key(|(term, rows)| (rows.len(), **term));
            let Some((&term, rows)) = least else { break };
            let rows = rows.clone();
            let Some(&pivot) = rows.iter().min_by_key(|row| (self.rows[row].len(), **row)) else {
                break;
            };
            let sum = self.rows[&pivot].clone();
            let mut suspects = self.remove(pivot);
            for row in rows.into_iter().filter(|row| *row != pivot) {
                let shorter = without(&self.rows[&row], &sum, term);
                suspects.extend(self.remove(row));
                let Some(shorter) = shorter else { continue };
                if self.open_terms(&shorter).is_empty() {
                    found.push((row, shorter));
                } else {
                    self.insert(row, shorter);
                }
            }
            self.peel(suspects);
        }
        let unknown = |sum: &Sum| {
            sum.keys().any(|term| !self.symbols.unknowns(self.graph, term.0).is_empty())
        };
        // A sum of known things is a repetition or a contradiction, which others
        // report.
        found.retain(|(_, sum)| unknown(sum));
        found
    }
}

/// Replaces equations by sums of equations that are constraints between
/// quantities whose derivatives the model uses. Returns whether there were any.
pub(crate) fn expose(graph: &mut Graph, symbols: &Symbols, equations: &mut [Scalar]) -> bool {
    let found = Search::new(graph, symbols, equations).run();
    for (row, sum) in &found {
        let mut residual = graph.constant(0.0);
        for ((id, own), count) in sum {
            #[allow(clippy::cast_precision_loss)]
            let factor = f64::from_bits(*own) * *count as f64;
            let term = scale(graph, factor, *id);
            residual = binary(graph, BinaryOp::Add, residual, term);
        }
        equations[*row].residual = residual;
    }
    !found.is_empty()
}
