//! Finds how much variables pulsate that count as slow.
//!
//! Equations keep the mean of a product such as `p == v*i` and neglect that it
//! pulsates with twice the frequency. Where `p` is only added up or integrated,
//! this is what was asked for. But `p*v` has another amplitude with the
//! pulsation than without it, and `sqrt(p)` another mean. To warn about that,
//! the pulsation of each variable is written as an expression of the amplitudes
//! where that is possible: the equations are solved for it, one after the other
//! or a few linear ones together. What is integrated is estimated from its rate.
//! `decay` then treats the part of a pulsation that is none, because it comes
//! from an offset.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_ir::{BinaryOp, ExprId, Op, Operator, UnaryOp, VariableId};

use super::decay;
use super::source::{From, Source, Use};
use super::support::Supports;
use super::value::{Hidden, Pair, Rewriter};

/// An element of a variable, or of its rate if marked.
pub(super) type Item = (VariableId, u32, bool);

/// The most equations that are solved together.
const MOST_TOGETHER: usize = 40;

/// A row as a sum.
struct Sum {
    /// Its position among the rows of the source.
    row: usize,
    terms: Vec<Term>,
    pulsates: bool,
}

struct Term {
    factor: f64,
    expression: ExprId,
    items: BTreeSet<Item>,
}

struct Search<'a, 'b> {
    source: &'a Source,
    rewriter: &'b mut Rewriter<'a>,
    sums: Vec<Sum>,
    /// The sums that contain each item.
    users: BTreeMap<Item, Vec<usize>>,
    known: HashMap<Item, Hidden>,
    /// The sums that each item was found from.
    reasons: HashMap<Item, Vec<usize>>,
}

/// Fills in [`Rewriter::hidden`]. Returns the rows of the source from which
/// each item follows, except for what is integrated.
pub(super) fn find<'a>(
    source: &'a Source,
    supports: &Supports,
    rewriter: &mut Rewriter<'a>,
) -> HashMap<Item, Vec<usize>> {
    if !decay::loses(source, supports) {
        return HashMap::new();
    }
    let sums = sums(source, supports);
    let mut users: BTreeMap<Item, Vec<usize>> = BTreeMap::new();
    for (index, sum) in sums.iter().enumerate() {
        let items: BTreeSet<Item> = sum.terms.iter().flat_map(|own| &own.items).copied().collect();
        for item in items {
            users.entry(item).or_default().push(index);
        }
    }
    // What is integrated has a rate somewhere.
    let states: Vec<(VariableId, u32)> =
        users.keys().filter(|own| own.2).map(|own| (own.0, own.1)).collect();
    let (known, reasons) = (HashMap::new(), HashMap::new());
    let mut search = Search { source, rewriter, sums, users, known, reasons };
    // The pulsation of a rate says how much the integral pulsates, so the first
    // round supposes that integrals are smooth.
    let mut integrals: BTreeMap<(VariableId, u32), Hidden> = BTreeMap::new();
    for _ in 0..2 {
        search.known.clear();
        search.reasons.clear();
        search.rewriter.hidden.clear();
        search.rewriter.forget();
        search.one_by_one();
        for state in &states {
            let item = (state.0, state.1, false);
            if !search.known.contains_key(&item) {
                search.learn(item, integrals.get(state).copied().unwrap_or(Hidden::Nothing));
            }
        }
        search.one_by_one();
        search.together();
        for state in &states {
            if let Some(Hidden::Known { pair, squares }) =
                search.known.get(&(state.0, state.1, true)).copied()
            {
                integrals.insert(*state, search.rewriter.integrated(pair, squares));
            }
        }
    }
    search.rewriter.forget();
    let rows = |list: Vec<usize>| list.into_iter().map(|index| search.sums[index].row).collect();
    search.reasons.into_iter().map(|(item, list)| (item, rows(list))).collect()
}

/// Reads all rows as sums.
fn sums(source: &Source, supports: &Supports) -> Vec<Sum> {
    let mut sums = Vec::new();
    let rows = source.rows.iter().zip(&supports.pulsating).zip(&supports.rows);
    for (index, ((row, pulsates), parts)) in rows.enumerate() {
        // Amplitudes say nothing about a mean value.
        if !parts.steady {
            continue;
        }
        // An integral over a window smooths a pulsation.
        if let From::Operator(own) = row.from
            && matches!(source.model.operators[own].operator, Operator::MovingIntegral { .. })
        {
            continue;
        }
        let mut terms: Vec<Term> = Vec::new();
        if let [residual] = row.residuals[..] {
            for (factor, expression) in split(source, residual) {
                terms.push(Term { factor, expression, items: items(source, supports, expression) });
            }
        } else {
            // The forms in different modes are not added up.
            for id in &row.residuals {
                let items = items(source, supports, *id);
                terms.push(Term { factor: f64::NAN, expression: *id, items });
            }
        }
        sums.push(Sum { row: index, terms, pulsates: *pulsates });
    }
    sums
}

/// The terms of a sum with factors that are numbers.
pub(super) fn split(source: &Source, root: ExprId) -> Vec<(f64, ExprId)> {
    let graph = &source.graph;
    let mut factors: BTreeMap<ExprId, f64> = BTreeMap::new();
    let mut pending = vec![(1.0, root)];
    while let Some((factor, id)) = pending.pop() {
        match *graph.op(id) {
            Op::Unary(UnaryOp::Negate, a) => pending.push((-factor, a)),
            Op::Unary(UnaryOp::Quiet, a) => pending.push((factor, a)),
            Op::Binary(BinaryOp::Add, a, b) => pending.extend([(factor, a), (factor, b)]),
            Op::Binary(BinaryOp::Subtract, a, b) => pending.extend([(factor, a), (-factor, b)]),
            Op::Binary(BinaryOp::Multiply, a, b) if graph.as_constant(a).is_some() => {
                pending.push((factor * graph.as_constant(a).unwrap_or(1.0), b));
            }
            Op::Binary(BinaryOp::Multiply, a, b) if graph.as_constant(b).is_some() => {
                pending.push((factor * graph.as_constant(b).unwrap_or(1.0), a));
            }
            Op::Binary(BinaryOp::Divide, a, b) if graph.as_constant(b).is_some() => {
                pending.push((factor / graph.as_constant(b).unwrap_or(1.0), a));
            }
            _ => *factors.entry(id).or_default() += factor,
        }
    }
    factors.into_iter().map(|(id, factor)| (factor, id)).filter(|own| own.0 != 0.0).collect()
}

/// The unknowns in an expression that have a mean, and so may hide something.
fn items(source: &Source, supports: &Supports, root: ExprId) -> BTreeSet<Item> {
    let mut found = BTreeSet::new();
    let mut seen = BTreeSet::new();
    let mut pending = vec![root];
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        if source.atom(id).is_none() {
            pending.extend(source.graph.op(id).operands());
        } else if let Some((id, element, way)) = source.unknown(id)
            && supports.variables[id.index()].steady
        {
            found.insert((id, element, way == Use::Rate));
        }
    }
    found
}

impl Search<'_, '_> {
    fn learn(&mut self, item: Item, hidden: Hidden) {
        self.known.insert(item, hidden);
        self.rewriter.hidden.insert(item, hidden);
    }

    fn open(&self, sum: &Sum) -> BTreeSet<Item> {
        let items = sum.terms.iter().flat_map(|own| &own.items);
        items.filter(|own| !self.known.contains_key(*own)).copied().collect()
    }

    /// Whether anything in a sum may pulsate, as far as it is known.
    fn moves(&self, sum: &Sum) -> bool {
        let mut items = sum.terms.iter().flat_map(|own| &own.items);
        sum.pulsates
            || items.any(|own| !matches!(self.known.get(own), None | Some(Hidden::Nothing)))
    }

    /// Solves equations that have a single unknown left.
    fn one_by_one(&mut self) {
        let mut waiting: BTreeSet<usize> = (0..self.sums.len()).collect();
        while let Some(index) = waiting.pop_first() {
            let open = self.open(&self.sums[index]);
            let Some(item) = open.first().copied().filter(|_| open.len() == 1) else { continue };
            let Some(hidden) = self.solve(index, item) else { continue };
            self.learn(item, hidden);
            self.reasons.insert(item, vec![index]);
            waiting.extend(self.users[&item].iter().copied());
            // The rate of what is determined follows, if anything uses it.
            let rate = (item.0, item.1, true);
            if !item.2 && self.users.contains_key(&rate) && !self.known.contains_key(&rate) {
                let hidden = match hidden {
                    Hidden::Known { pair, squares } => self.rewriter.rate(pair, squares),
                    own => own,
                };
                self.learn(rate, hidden);
                self.reasons.insert(rate, vec![index]);
                waiting.extend(self.users[&rate].iter().copied());
            }
        }
    }

    /// The pulsation of the only unknown of a sum, or `None` if the sum does not
    /// determine it.
    fn solve(&mut self, index: usize, item: Item) -> Option<Hidden> {
        let sum = &self.sums[index];
        let holders: Vec<(f64, ExprId)> = sum
            .terms
            .iter()
            .filter(|own| own.items.contains(&item))
            .map(|own| (own.factor, own.expression))
            .collect();
        let [(factor, holder)] = holders[..] else { return None };
        if factor.is_nan() {
            return None;
        }
        let (sign, slopes) = self.slope(holder, item)?;
        let mut factors = Vec::new();
        for (id, divides) in slopes {
            let value = self.rewriter.value(id);
            if !value.waves.is_empty() {
                return None;
            }
            factors.push((value, divides));
        }
        if !self.moves(&self.sums[index]) {
            return Some(Hidden::Nothing);
        }
        let Some((pair, squares)) = (match self.rest(index) {
            Ok(rest) => rest,
            Err(()) => return Some(Hidden::Unsure),
        }) else {
            return Some(Hidden::Nothing);
        };
        // Divided by the factor of the unknown, with the other sign.
        let (mut pair, mut squares) = self.rewriter.scaled(pair, squares, -sign / factor);
        for (value, divides) in factors {
            let op = if divides { BinaryOp::Multiply } else { BinaryOp::Divide };
            if value.unsure {
                return Some(Hidden::Unsure);
            }
            let by = self.rewriter.mean(&value, 0.0);
            pair = (self.rewriter.binary(op, pair.0, by), self.rewriter.binary(op, pair.1, by));
            for _ in 0..2 {
                squares = self.rewriter.binary(op, squares, by);
            }
        }
        Some(Hidden::Known { pair, squares })
    }

    /// The sign and the factors before an unknown in a product, and whether each
    /// divides.
    fn slope(&self, holder: ExprId, item: Item) -> Option<(f64, Vec<(ExprId, bool)>)> {
        let graph = &self.source.graph;
        let is_it = |id: ExprId| {
            let own = self.source.unknown(id);
            own.is_some_and(|(id, element, way)| (id, element, way == Use::Rate) == item)
        };
        let (mut sign, mut factors) = (1.0, Vec::new());
        let mut id = holder;
        while !is_it(id) {
            let (next, other, divides) = match *graph.op(id) {
                Op::Binary(BinaryOp::Multiply, a, b) if self.contains(a, item) => (a, b, false),
                Op::Binary(BinaryOp::Multiply, a, b) => (b, a, false),
                Op::Binary(BinaryOp::Divide, a, b) => (a, b, true),
                Op::Unary(UnaryOp::Negate, a) => {
                    sign = -sign;
                    id = a;
                    continue;
                }
                _ => return None,
            };
            if self.contains(other, item) {
                return None;
            }
            factors.push((other, divides));
            id = next;
        }
        Some((sign, factors))
    }

    fn contains(&self, root: ExprId, item: Item) -> bool {
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            match self.source.unknown(id) {
                Some((id, element, way)) if (id, element, way == Use::Rate) == item => return true,
                Some(_) => {}
                None => pending.extend(self.source.graph.op(id).operands()),
            }
        }
        false
    }

    /// The pulsation of the terms of a sum without open unknowns. Fails if its
    /// size is not known.
    fn rest(&mut self, index: usize) -> Result<Option<(Pair, ExprId)>, ()> {
        let terms: Vec<(f64, ExprId)> = self.sums[index]
            .terms
            .iter()
            .filter(|own| own.items.iter().all(|item| self.known.contains_key(item)))
            .map(|own| (own.factor, own.expression))
            .collect();
        let mut parts = Vec::new();
        for (factor, id) in terms {
            let value = self.rewriter.value(id);
            if value.unsure || factor.is_nan() {
                return Err(());
            }
            if let Some((pair, squares)) = self.rewriter.pulsation(&value) {
                parts.push(self.rewriter.scaled(pair, squares, factor));
            }
        }
        Ok(self.rewriter.added(parts))
    }

    /// Solves what is left, in groups of equations that share unknowns.
    fn together(&mut self) {
        let mut seen: BTreeSet<Item> = BTreeSet::new();
        for first in self.users.keys().copied().collect::<Vec<_>>() {
            if self.known.contains_key(&first) || !seen.insert(first) {
                continue;
            }
            let (mut items, mut rows) = (vec![first], BTreeSet::new());
            let mut next = 0;
            while let Some(item) = items.get(next).copied() {
                next += 1;
                for row in &self.users[&item] {
                    if rows.insert(*row) {
                        let open = self.open(&self.sums[*row]);
                        items.extend(open.into_iter().filter(|own| seen.insert(*own)));
                    }
                }
            }
            let rows: Vec<usize> = rows.into_iter().collect();
            let made = if rows.iter().any(|row| self.moves(&self.sums[*row])) {
                self.block(&items, &rows).unwrap_or_else(|| vec![Hidden::Unsure; items.len()])
            } else {
                vec![Hidden::Nothing; items.len()]
            };
            for (item, hidden) in items.into_iter().zip(made) {
                self.learn(item, hidden);
                self.reasons.insert(item, rows.clone());
            }
        }
    }

    /// Solves linear equations with numbers as factors.
    fn block(&mut self, items: &[Item], rows: &[usize]) -> Option<Vec<Hidden>> {
        if items.len() != rows.len() || items.len() > MOST_TOGETHER {
            return None;
        }
        let mut matrix = vec![vec![0.0; items.len()]; rows.len()];
        for (line, row) in matrix.iter_mut().zip(rows) {
            for term in &self.sums[*row].terms {
                if term.items.iter().all(|own| self.known.contains_key(own)) {
                    continue;
                }
                let (id, element, way) = self.source.unknown(term.expression)?;
                let item = (id, element, way == Use::Rate);
                line[items.iter().position(|own| *own == item)?] += term.factor;
            }
        }
        let inverse = inverse(matrix)?;
        let mut rests = Vec::new();
        for row in rows {
            rests.push(self.rest(*row).ok()?);
        }
        let mut made = Vec::new();
        for line in inverse {
            let mut parts = Vec::new();
            for (factor, rest) in line.into_iter().zip(&rests) {
                if let Some((pair, squares)) = rest.filter(|_| factor != 0.0) {
                    parts.push(self.rewriter.scaled(pair, squares, -factor));
                }
            }
            let sum = self.rewriter.added(parts);
            made.push(
                sum.map_or(Hidden::Nothing, |(pair, squares)| Hidden::Known { pair, squares }),
            );
        }
        Some(made)
    }
}

/// The inverse of a matrix, or `None` if it has none that is worth anything.
fn inverse(mut matrix: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    let count = matrix.len();
    for (index, line) in matrix.iter_mut().enumerate() {
        let size = line.iter().fold(0.0, |size: f64, own| size.max(own.abs()));
        if !(size > 0.0 && size.is_finite()) {
            return None;
        }
        // Each line gets the size one, and the same factor on the right.
        for own in line.iter_mut() {
            *own /= size;
        }
        line.extend((0..count).map(|k| if k == index { 1.0 / size } else { 0.0 }));
    }
    for column in 0..count {
        let best = (column..count)
            .max_by(|a, b| matrix[*a][column].abs().total_cmp(&matrix[*b][column].abs()))?;
        matrix.swap(column, best);
        let pivot = matrix[column][column];
        if pivot.abs() < 1e-12 {
            return None;
        }
        for own in &mut matrix[column] {
            *own /= pivot;
        }
        let line = matrix[column].clone();
        for (other, own) in matrix.iter_mut().enumerate() {
            let factor = own[column];
            if other != column && factor != 0.0 {
                own.iter_mut().zip(&line).for_each(|(own, value)| *own -= factor * value);
            }
        }
    }
    Some(matrix.into_iter().map(|mut line| line.split_off(count)).collect())
}
