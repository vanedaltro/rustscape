//! Removes unknowns that equal a constant or a multiple of another unknown.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use rustscape_ir::{BinaryOp, DEFAULT_SIZE_LIMIT, ExprId, Graph, HostFunction, Op, UnaryOp};

use crate::fold::{binary, scale, simplify};
use crate::scalar::{Scalar, SymbolId, SymbolKind, Symbols};

/// Equations with more unknowns than this are left alone until most of their
/// unknowns are known, so that large sums are not searched again and again.
const LONG: usize = 64;

/// `sum of factor * symbol + sum of factor * known expression + constant`.
#[derive(Debug, Clone, Default)]
struct Affine {
    symbols: BTreeMap<SymbolId, f64>,
    known: BTreeMap<ExprId, f64>,
    constant: f64,
    /// Sum of the sizes of the added constants, to recognise round-off.
    size: f64,
}

impl Affine {
    fn add(&mut self, other: &Self, factor: f64) {
        for (id, value) in &other.symbols {
            accumulate(&mut self.symbols, *id, value * factor);
        }
        for (id, value) in &other.known {
            accumulate(&mut self.known, *id, value * factor);
        }
        self.constant += other.constant * factor;
        self.size += other.size * factor.abs();
    }

    fn number(value: f64) -> Self {
        Self { constant: value, size: value.abs(), ..Self::default() }
    }

    fn is_zero(&self) -> bool {
        self.symbols.is_empty() && self.known.is_empty() && self.constant.abs() <= 1e-12 * self.size
    }
}

fn accumulate<K: Ord>(terms: &mut BTreeMap<K, f64>, key: K, value: f64) {
    let old = terms.get(&key).copied().unwrap_or(0.0);
    let sum = old + value;
    if sum == 0.0 || sum.abs() <= 1e-12 * old.abs().max(value.abs()) {
        terms.remove(&key);
    } else {
        terms.insert(key, sum);
    }
}

/// The result of the elimination.
#[derive(Debug, Default)]
pub(crate) struct Reduced {
    pub equations: Vec<Scalar>,
    /// Removed symbols in terms of remaining ones, at every derivative order
    /// that is used.
    pub eliminated: Vec<(SymbolId, ExprId)>,
    /// Equations that follow from others.
    pub redundant: Vec<Scalar>,
    /// Equations that contradict others.
    pub conflicts: Vec<Scalar>,
}

struct Elimination<'a> {
    graph: &'a mut Graph,
    symbols: &'a mut Symbols,
    hosts: &'a [HostFunction],
    /// What each removed base symbol equals.
    removed: HashMap<SymbolId, Affine>,
    known: HashMap<ExprId, bool>,
    /// Base symbols whose derivatives matter.
    integrated: HashSet<SymbolId>,
    /// Whether no function of time or of events may replace these at all.
    strict: bool,
    /// Whether the equations can change during a run.
    switches: bool,
}

/// Unknowns with this rank are never removed.
pub(crate) const ALWAYS: u8 = u8::MAX;

/// `keep` orders unknowns by how much they are wanted as remaining ones. With
/// `integrate`, an unknown whose derivative is used is not replaced by a known
/// function: a formula with constant steps integrates the derivative of the
/// function only roughly, and misses its jumps.
///
/// Such an unknown is never replaced by the difference between a known function
/// and something that may jump. The voltage `v` of a capacitor behind a coil
/// with `e(t) - v = l der(i)` must stay: with `der(i)` in its place, a step of
/// `e` would move `v`.
///
/// If the equations can change during a run (`switches`), nothing that may jump
/// replaces it at all. When a mode with `v = -l der(i)` begins, `der(i)` still has
/// its value from the mode before, and would move `v`.
pub(crate) fn eliminate(
    graph: &mut Graph,
    symbols: &mut Symbols,
    equations: &[Scalar],
    hosts: &[HostFunction],
    keep: impl Fn(SymbolId) -> u8,
    integrate: bool,
    switches: bool,
) -> Reduced {
    let mut result = Reduced::default();
    let mut occurrences: HashMap<SymbolId, Vec<usize>> = HashMap::new();
    let mut remaining = Vec::new();
    for (index, equation) in equations.iter().enumerate() {
        let mut bases: Vec<SymbolId> = symbols
            .unknowns(graph, equation.residual)
            .into_iter()
            .map(|id| symbols.base(id))
            .collect();
        bases.sort_unstable();
        bases.dedup();
        remaining.push(bases.len());
        for base in bases {
            occurrences.entry(base).or_default().push(index);
        }
    }
    let integrated =
        occurrences.keys().copied().filter(|base| symbols.next(*base).is_some()).collect();
    let (removed, known) = (HashMap::new(), HashMap::new());
    let mut work = Elimination {
        graph,
        symbols,
        hosts,
        removed,
        known,
        integrated,
        strict: integrate,
        switches,
    };
    let mut queue: VecDeque<usize> = (0..equations.len()).collect();
    let mut queued = vec![true; equations.len()];
    let mut done = vec![false; equations.len()];
    while let Some(index) = queue.pop_front() {
        queued[index] = false;
        if done[index] || remaining[index] > LONG {
            continue;
        }
        let Some(form) = work.affine(equations[index].residual) else { continue };
        if form.symbols.is_empty() {
            done[index] = true;
            let list = if form.is_zero() { &mut result.redundant } else { &mut result.conflicts };
            list.push(equations[index]);
            continue;
        }
        let Some(target) = work.target(&form, &keep) else { continue };
        done[index] = true;
        let factor = form.symbols[&target];
        let mut value = Affine::default();
        value.add(&form, -1.0 / factor);
        value.symbols.remove(&target);
        let other = value.symbols.keys().next().map(|id| work.symbols.base(*id));
        if work.integrated.contains(&target) {
            work.integrated.extend(other);
        }
        work.removed.insert(target, value);
        let mut affected = occurrences.remove(&target).unwrap_or_default();
        // Finished equations would otherwise pile up along chains.
        affected.retain(|equation| !done[*equation]);
        for &equation in &affected {
            if other.is_none() {
                remaining[equation] -= 1;
            }
            if !std::mem::replace(&mut queued[equation], true) {
                queue.push_back(equation);
            }
        }
        if let Some(other) = other {
            occurrences.entry(other).or_default().extend(affected);
        }
    }
    work.finish(equations, &done, &mut result);
    result
}

impl Elimination<'_> {
    /// The unknown to remove, if the equation has at most two and one of them
    /// may be expressed by the rest. Derivatives are kept: they make states.
    ///
    /// Between equally wanted unknowns the one with the larger factor goes.
    /// The other way round, rounding errors would grow along chains.
    fn target(&self, form: &Affine, keep: &impl Fn(SymbolId) -> u8) -> Option<SymbolId> {
        if form.symbols.len() > 2 {
            return None;
        }
        let ids: Vec<SymbolId> = form.symbols.keys().copied().collect();
        if ids.len() == 2 && self.symbols.base(ids[0]) == self.symbols.base(ids[1]) {
            return None;
        }
        let varies = form.known.keys().any(|id| self.varies(*id));
        let fixed = |id: &SymbolId| {
            // What is integrated keeps its value while the known part or the mode jumps.
            let steady = |other: &SymbolId| {
                self.symbols.get(*other).order == 0 && self.integrated.contains(other)
            };
            let loose =
                (varies || self.switches) && ids.iter().any(|other| other != id && !steady(other));
            self.integrated.contains(id) && (loose || self.strict && !form.known.is_empty())
        };
        let removable =
            |id: &SymbolId| self.symbols.get(*id).order == 0 && keep(*id) != ALWAYS && !fixed(id);
        ids.iter().copied().filter(removable).min_by(|a, b| {
            let size = |id| form.symbols[id].abs();
            keep(*a).cmp(&keep(*b)).then(size(b).total_cmp(&size(a))).then(b.cmp(a))
        })
    }

    /// Whether a known expression can change during a run.
    fn varies(&self, id: ExprId) -> bool {
        let mut parts = self.graph.reachable(&[id]).into_iter();
        parts.any(|id| {
            let op = self.graph.op(id);
            matches!(op, Op::Time) || SymbolId::of(op).is_some()
        })
    }

    /// Whether an expression is fixed by time, parameters and events alone.
    fn is_known(&mut self, id: ExprId) -> bool {
        if let Some(&known) = self.known.get(&id) {
            return known;
        }
        let known = self.graph.reachable(&[id]).into_iter().all(|id| {
            let op = self.graph.op(id);
            SymbolId::of(op).is_none_or(|s| self.symbols.get(s).kind == SymbolKind::Discrete)
                && !matches!(op, Op::Previous(_))
        });
        self.known.insert(id, known);
        known
    }

    /// Reads an expression as a sum, or `None` if it is not linear with
    /// constant factors.
    fn affine(&mut self, root: ExprId) -> Option<Affine> {
        let mut result = Affine::default();
        // Operands have smaller numbers than what uses them. So the largest
        // number comes first, and a shared part is read once, with the sum of
        // its factors. Reading it for each use could take for ever.
        let mut pending = BTreeMap::from([(root, 1.0)]);
        while let Some((id, factor)) = pending.pop_last() {
            let mut push = |id: ExprId, factor: f64| *pending.entry(id).or_insert(0.0) += factor;
            match *self.graph.op(id) {
                Op::Constant(bits) => result.add(&Affine::number(f64::from_bits(bits)), factor),
                Op::Unary(UnaryOp::Negate, a) => push(a, -factor),
                Op::Binary(BinaryOp::Add, a, b) => {
                    push(a, factor);
                    push(b, factor);
                }
                Op::Binary(BinaryOp::Subtract, a, b) => {
                    push(a, factor);
                    push(b, -factor);
                }
                Op::Binary(BinaryOp::Multiply, a, b) if self.graph.as_constant(a).is_some() => {
                    push(b, factor * self.graph.as_constant(a)?);
                }
                Op::Binary(BinaryOp::Multiply | BinaryOp::Divide, a, b)
                    if self.graph.as_constant(b).is_some() =>
                {
                    let number = self.graph.as_constant(b)?;
                    let product = matches!(self.graph.op(id), Op::Binary(BinaryOp::Multiply, ..));
                    push(a, if product { factor * number } else { factor / number });
                }
                ref op => match SymbolId::of(op) {
                    Some(symbol) if self.symbols.is_unknown(symbol) => {
                        let value = self.resolve(symbol);
                        result.add(&value, factor);
                    }
                    _ if self.is_known(id) => accumulate(&mut result.known, id, factor),
                    _ => return None,
                },
            }
            if result.symbols.len() > LONG {
                return None;
            }
        }
        result.constant.is_finite().then_some(result)
    }

    /// The value of an unknown in terms of remaining ones.
    fn resolve(&mut self, symbol: SymbolId) -> Affine {
        // Shorten a long chain from its far end, so that the recursion below
        // stays shallow. Each value has at most one unknown.
        let mut path = vec![self.symbols.base(symbol)];
        while let Some(value) = path.last().and_then(|last| self.removed.get(last))
            && let Some(next) = value.symbols.keys().next()
        {
            path.push(self.symbols.base(*next));
        }
        if path.len() > 2 {
            for base in path.into_iter().skip(1).rev() {
                self.substitute(base);
            }
        }
        self.substitute(symbol)
    }

    fn substitute(&mut self, symbol: SymbolId) -> Affine {
        let base = self.symbols.base(symbol);
        let Some(value) = self.removed.get(&base).cloned() else {
            return Affine { symbols: BTreeMap::from([(symbol, 1.0)]), ..Affine::default() };
        };
        // Follow the chain once and remember the end of it.
        let mut end = Affine { symbols: BTreeMap::new(), ..value.clone() };
        for (id, factor) in &value.symbols {
            let inner = self.resolve(*id);
            end.add(&inner, *factor);
        }
        self.removed.insert(base, end.clone());
        for _ in 0..self.symbols.get(symbol).order {
            end = self.differentiate(&end);
        }
        // Differentiating may lead to symbols that were removed themselves.
        let mut result = Affine { symbols: BTreeMap::new(), ..end.clone() };
        for (id, factor) in &end.symbols {
            if self.removed.contains_key(&self.symbols.base(*id)) {
                let inner = self.resolve(*id);
                result.add(&inner, *factor);
            } else {
                accumulate(&mut result.symbols, *id, *factor);
            }
        }
        result
    }

    fn differentiate(&mut self, value: &Affine) -> Affine {
        let mut result = Affine::default();
        for (id, factor) in &value.symbols {
            accumulate(&mut result.symbols, self.symbols.derivative(*id), *factor);
        }
        let time = self.graph.time();
        for (id, factor) in &value.known {
            // The size limit cannot be reached by one known term.
            let slope = self.graph.differentiate(*id, time, self.hosts, DEFAULT_SIZE_LIMIT);
            if let Some(slope) = slope.ok().and_then(|d| d.expression) {
                match self.graph.as_constant(slope) {
                    Some(number) => result.add(&Affine::number(number), *factor),
                    None => accumulate(&mut result.known, slope, *factor),
                }
            }
        }
        result
    }

    fn expression(&mut self, value: &Affine) -> ExprId {
        let mut sum = self.graph.constant(value.constant);
        let known: Vec<(ExprId, f64)> = value.known.iter().map(|(id, f)| (*id, *f)).collect();
        let symbols: Vec<(SymbolId, f64)> = value.symbols.iter().map(|(id, f)| (*id, *f)).collect();
        for (id, factor) in known {
            let term = scale(self.graph, factor, id);
            sum = binary(self.graph, BinaryOp::Add, sum, term);
        }
        for (id, factor) in symbols {
            let id = id.expr(self.graph);
            let term = scale(self.graph, factor, id);
            sum = binary(self.graph, BinaryOp::Add, sum, term);
        }
        sum
    }

    /// Rewrites the remaining equations and records what was removed.
    fn finish(&mut self, equations: &[Scalar], done: &[bool], result: &mut Reduced) {
        let left: Vec<Scalar> =
            equations.iter().zip(done).filter(|(_, done)| !**done).map(|(e, _)| *e).collect();
        let mut bases: Vec<SymbolId> = self.removed.keys().copied().collect();
        bases.sort_unstable();
        let mut replacements: HashMap<SymbolId, ExprId> = HashMap::new();
        for base in bases {
            let mut symbol = Some(base);
            while let Some(id) = symbol {
                let value = self.resolve(id);
                let expression = self.expression(&value);
                replacements.insert(id, expression);
                result.eliminated.push((id, expression));
                symbol = self.symbols.next(id);
            }
        }
        let roots: Vec<ExprId> = left.iter().map(|e| e.residual).collect();
        let roots = self.graph.rewrite(&roots, |graph, op, _| {
            SymbolId::of(op)
                .and_then(|id| replacements.get(&id).copied())
                .or_else(|| simplify(graph, op))
        });
        result.equations = left
            .into_iter()
            .zip(roots)
            .map(|(equation, residual)| Scalar { residual, ..equation })
            .collect();
    }
}
