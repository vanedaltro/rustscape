//! Finds which variables alternate.
//!
//! Variables that an equation adds up have the same parts: if one of them has
//! an amplitude, the equation holds for the amplitudes too, and all others need
//! one to balance it. So they form groups, and each equation belongs to the
//! group of its variables. What a product or a sine contributes follows from
//! its factors.

use std::collections::{BTreeSet, HashMap};

use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Op, UnaryOp, VariableId};

use super::source::{Row, Source};
use super::turning::{Turning, Wave};
use super::{Parts, is_unknown};

/// A set of harmonics: bit 0 is the part that does not alternate, bit 1 the
/// nominal frequency, and so on. Those that no bit has are neglected here.
type Harmonics = u16;

const STEADY: Harmonics = 1;
const WAVE: Harmonics = 2;
const PULSATION: Harmonics = 4;

/// What every variable and every row consists of.
#[derive(Debug)]
pub(super) struct Supports {
    pub variables: Vec<Parts>,
    /// Of each row of the source.
    pub rows: Vec<Parts>,
    /// Which rows contain a product that oscillates with twice the frequency.
    pub pulsating: Vec<bool>,
}

/// Sets of variables that are merged step by step.
struct Groups {
    parent: Vec<usize>,
    members: Vec<Vec<usize>>,
    harmonics: Vec<Harmonics>,
    /// Number of equations minus that of unknowns.
    surplus: Vec<isize>,
}

impl Groups {
    fn find(&mut self, mut item: usize) -> usize {
        while self.parent[item] != item {
            self.parent[item] = self.parent[self.parent[item]];
            item = self.parent[item];
        }
        item
    }

    /// Merges two groups. Returns the members whose harmonics changed.
    fn join(&mut self, a: usize, b: usize) -> Vec<usize> {
        let (a, b) = (self.find(a), self.find(b));
        if a == b {
            return Vec::new();
        }
        let (large, small) =
            if self.members[a].len() < self.members[b].len() { (b, a) } else { (a, b) };
        let all = self.harmonics[a] | self.harmonics[b];
        let mut changed = Vec::new();
        for group in [large, small] {
            if self.harmonics[group] != all {
                changed.extend_from_slice(&self.members[group]);
            }
        }
        let moved = std::mem::take(&mut self.members[small]);
        self.members[large].extend(moved);
        self.parent[small] = large;
        self.harmonics[large] = all;
        self.surplus[large] += self.surplus[small];
        changed
    }

    /// Adds harmonics to a group. Returns the members if this changed it.
    fn add(&mut self, item: usize, harmonics: Harmonics) -> Vec<usize> {
        let group = self.find(item);
        if self.harmonics[group] | harmonics == self.harmonics[group] {
            return Vec::new();
        }
        self.harmonics[group] |= harmonics;
        self.members[group].clone()
    }
}

/// How a row uses the unknowns.
#[derive(Default)]
struct Terms {
    /// Those that it adds up, with factors that do not depend on unknowns.
    linear: Vec<usize>,
    /// Those in a product, with the other factor.
    factors: Vec<(usize, ExprId)>,
}

struct Division<'a> {
    source: &'a Source,
    turning: &'a Turning,
    /// Which expressions depend on unknowns or alternate by themselves.
    varying: Vec<bool>,
    groups: Groups,
    terms: Vec<Terms>,
    /// The rows that use each variable.
    users: Vec<Vec<usize>>,
}

/// Decides for all variables whether they alternate.
pub(super) fn divide(source: &Source, turning: &Turning) -> Result<Supports, Vec<Diagnostic>> {
    let mut division = Division::new(source, turning);
    division.settle();
    let result = division.supports();
    division.check(&result)?;
    Ok(result)
}

/// The harmonics of a product.
fn product(a: Harmonics, b: Harmonics) -> Harmonics {
    let mut all = 0;
    for m in (0..Harmonics::BITS).filter(|m| a >> m & 1 == 1) {
        for n in (0..Harmonics::BITS).filter(|n| b >> n & 1 == 1) {
            all |= 1 << m.abs_diff(n);
            all |= if m + n < Harmonics::BITS { 1 << (m + n) } else { 0 };
        }
    }
    all
}

/// A whole power that is written as a product.
pub(super) fn small_power(exponent: Option<f64>) -> Option<u32> {
    [1_u32, 2, 3, 4].into_iter().find(|n| exponent == Some(f64::from(*n)))
}

impl<'a> Division<'a> {
    fn new(source: &'a Source, turning: &'a Turning) -> Self {
        let model = &source.model;
        let count = model.variables.len();
        let scalars = |index: usize| {
            let shape = model.variables[index].shape;
            isize::try_from(shape.count()).unwrap_or(isize::MAX)
        };
        let groups = Groups {
            parent: (0..count).collect(),
            members: (0..count).map(|index| vec![index]).collect(),
            harmonics: vec![0; count],
            surplus: (0..count).map(|index| -scalars(index)).collect(),
        };
        let mut varying: Vec<bool> = Vec::with_capacity(source.graph.len());
        for id in (0..source.graph.len()).filter_map(|k| u32::try_from(k).ok()) {
            let id = ExprId::from_index(id);
            let op = source.graph.op(id);
            let own = match op {
                Op::Variable(id) => is_unknown(model, *id),
                _ => matches!(turning.waves.get(&id), Some(Wave::Nominal { .. })),
            };
            varying.push(own || op.operands().into_iter().any(|a| varying[a.index()]));
        }
        let mut division = Self {
            source,
            turning,
            varying,
            groups,
            terms: Vec::new(),
            users: vec![Vec::new(); count],
        };
        for (index, row) in source.rows.iter().enumerate() {
            for id in source.graph.reachable(&row.residuals) {
                if let Op::Variable(id) = source.graph.op(id) {
                    division.users[id.index()].push(index);
                }
            }
            let terms = division.terms_of(row);
            division.terms.push(terms);
        }
        division
    }

    /// Reads the sum that a row consists of.
    fn terms_of(&self, row: &Row) -> Terms {
        let graph = &self.source.graph;
        let mut terms = Terms::default();
        // Expressions with the varying factor before them, if there is one.
        let mut pending: Vec<(ExprId, Option<ExprId>)> =
            row.residuals.iter().map(|id| (*id, None)).collect();
        let mut seen = BTreeSet::new();
        while let Some((id, factor)) = pending.pop() {
            if !self.varying[id.index()] || !seen.insert((id, factor)) {
                continue;
            }
            if let Some((id, ..)) = self.source.unknown(id) {
                match factor {
                    None => terms.linear.push(id.index()),
                    Some(other) => terms.factors.push((id.index(), other)),
                }
                continue;
            }
            match *graph.op(id) {
                Op::Unary(UnaryOp::Negate | UnaryOp::Quiet, a) => pending.push((a, factor)),
                Op::Binary(BinaryOp::Add | BinaryOp::Subtract, a, b) | Op::Select(_, a, b) => {
                    pending.extend([(a, factor), (b, factor)]);
                }
                Op::Binary(BinaryOp::Multiply, a, b) => {
                    for (own, other) in [(a, b), (b, a)] {
                        // Products of three factors never decide anything.
                        if !self.varying[other.index()] {
                            pending.push((own, factor));
                        } else if factor.is_none() {
                            pending.push((own, Some(other)));
                        }
                    }
                }
                Op::Binary(BinaryOp::Divide, a, b) => {
                    if !self.varying[b.index()] {
                        pending.push((a, factor));
                    } else if factor.is_none() {
                        pending.push((a, Some(b)));
                    }
                }
                _ => {}
            }
        }
        terms
    }

    /// The harmonics of expressions that equations keep.
    fn harmonics(&mut self, roots: &[ExprId]) -> Harmonics {
        self.all_harmonics(roots) & (STEADY | WAVE)
    }

    /// The harmonics of expressions, given those of the variables.
    fn all_harmonics(&mut self, roots: &[ExprId]) -> Harmonics {
        let graph = &self.source.graph;
        let mut known: HashMap<ExprId, Harmonics> = HashMap::new();
        for id in graph.reachable(roots) {
            let of = |id: ExprId| known.get(&id).copied().unwrap_or(0);
            let own = match graph.op(id) {
                Op::Constant(_) if graph.as_constant(id) == Some(0.0) => 0,
                Op::Variable(id) if is_unknown(&self.source.model, *id) => {
                    let group = self.groups.find(id.index());
                    self.groups.harmonics[group]
                }
                Op::Derivative(a)
                | Op::Element(a, _)
                | Op::Unary(UnaryOp::Negate | UnaryOp::Quiet, a)
                | Op::Binary(BinaryOp::Divide, a, _) => of(*a),
                Op::Unary(UnaryOp::Sin | UnaryOp::Cos, _) => match self.turning.waves.get(&id) {
                    Some(Wave::Nominal { .. }) => WAVE,
                    _ => STEADY,
                },
                Op::Binary(BinaryOp::Add | BinaryOp::Subtract, a, b) | Op::Select(_, a, b) => {
                    of(*a) | of(*b)
                }
                Op::Binary(BinaryOp::Multiply, a, b) => product(of(*a), of(*b)),
                Op::Binary(BinaryOp::Power, a, b) => small_power(graph.as_constant(*b))
                    .map_or(STEADY, |exponent| {
                        (1..exponent).fold(of(*a), |all, _| product(all, of(*a)))
                    }),
                _ => STEADY,
            };
            known.insert(id, own);
        }
        roots.iter().fold(0, |all, root| all | known[root])
    }

    fn settle(&mut self) {
        for index in 0..self.source.rows.len() {
            let linear = self.terms[index].linear.clone();
            let Some(first) = linear.first() else { continue };
            for other in &linear[1..] {
                let _ = self.groups.join(*first, *other);
            }
            let group = self.groups.find(*first);
            self.groups.surplus[group] += 1;
        }
        let mut dirty: BTreeSet<usize> = (0..self.source.rows.len()).collect();
        loop {
            self.spread(&mut dirty);
            if self.follow_products(&mut dirty) || self.fill_empty(&mut dirty) {
                continue;
            }
            return;
        }
    }

    /// Passes harmonics from equations to variables until nothing changes.
    fn spread(&mut self, dirty: &mut BTreeSet<usize>) {
        while let Some(index) = dirty.pop_first() {
            let Some(first) = self.terms[index].linear.first().copied() else { continue };
            let found = self.harmonics(&self.source.rows[index].residuals);
            let changed = self.groups.add(first, found);
            self.mark(&changed, dirty);
        }
    }

    fn mark(&self, variables: &[usize], dirty: &mut BTreeSet<usize>) {
        for variable in variables {
            dirty.extend(self.users[*variable].iter().copied());
        }
    }

    /// If an equation alternates and has a product of two unknowns, one of them
    /// can have an amplitude that nothing else shows, as the current in
    /// `v == R*i` with a resistance that varies. It is the one whose group has
    /// too few equations of its own.
    fn follow_products(&mut self, dirty: &mut BTreeSet<usize>) -> bool {
        let mut found = false;
        for index in 0..self.terms.len() {
            if self.terms[index].factors.is_empty() {
                continue;
            }
            let own = self.harmonics(&self.source.rows[index].residuals);
            if own & WAVE == 0 {
                continue;
            }
            for (variable, other) in std::mem::take(&mut self.terms[index].factors) {
                let group = self.groups.find(variable);
                let lacks = own & !self.groups.harmonics[group];
                let open = self.groups.surplus[group] < 0;
                if lacks & WAVE == 0 || !open || self.harmonics(&[other]) & WAVE != 0 {
                    self.terms[index].factors.push((variable, other));
                    continue;
                }
                found = true;
                let changed = match self.terms[index].linear.first().copied() {
                    Some(first) => self.groups.join(first, variable),
                    None => self.groups.add(variable, own),
                };
                self.mark(&changed, dirty);
            }
        }
        found
    }

    /// Variables without any harmonic so far are ordinary ones.
    fn fill_empty(&mut self, dirty: &mut BTreeSet<usize>) -> bool {
        let mut found = false;
        // Those that their own equations determine come first.
        for only_closed in [true, false] {
            for index in 0..self.users.len() {
                let group = self.groups.find(index);
                let closed = self.groups.surplus[group] >= 0;
                let unknown = is_unknown(
                    &self.source.model,
                    VariableId::from_index(u32::try_from(index).unwrap_or(u32::MAX)),
                );
                if unknown && self.groups.harmonics[group] == 0 && (closed || !only_closed) {
                    found = true;
                    let changed = self.groups.add(index, STEADY);
                    self.mark(&changed, dirty);
                }
            }
            if found {
                break;
            }
        }
        found
    }

    fn supports(&mut self) -> Supports {
        let parts = |harmonics: Harmonics| Parts {
            steady: harmonics & STEADY != 0 || harmonics & WAVE == 0,
            wave: harmonics & WAVE != 0,
            rate: 0.0,
        };
        let mut variables = Vec::new();
        for index in (0..self.users.len()).filter_map(|index| u32::try_from(index).ok()) {
            let id = VariableId::from_index(index);
            let group = self.groups.find(id.index());
            let rate = self.turning.rates.get(&id).copied().unwrap_or(0.0);
            variables.push(Parts { rate, ..parts(self.groups.harmonics[group]) });
        }
        let (mut rows, mut pulsating) = (Vec::new(), Vec::new());
        for (index, row) in self.source.rows.iter().enumerate() {
            let harmonics = match self.terms[index].linear.first().copied() {
                Some(first) => {
                    let group = self.groups.find(first);
                    self.groups.harmonics[group]
                }
                None => self.harmonics(&row.residuals),
            };
            rows.push(parts(harmonics));
            pulsating.push(self.all_harmonics(&row.residuals) & PULSATION != 0);
        }
        Supports { variables, rows, pulsating }
    }

    /// Amplitudes need as many equations as there are unknowns.
    fn check(&mut self, supports: &Supports) -> Result<(), Vec<Diagnostic>> {
        let model = &self.source.model;
        let mut errors = Vec::new();
        for id in self.turning.rates.keys() {
            if supports.variables[id.index()].wave {
                let own = &model.variables[id.index()];
                let text = format!("the angle `{}` alternates itself", own.name);
                errors
                    .push(Diagnostic::error("phasor-angle", text).at(&own.origin, "declared here"));
            }
        }
        let size = |parts: &Parts| usize::from(parts.steady) + 2 * usize::from(parts.wave);
        let unknown =
            |index: &usize| model.variables[*index].kind == rustscape_ir::VariableKind::Continuous;
        let own = (0..model.variables.len()).filter(unknown);
        let (mut single, mut unknowns) = (0, 0);
        for index in own {
            let count = model.variables[index].shape.count();
            single += count;
            unknowns += count * size(&supports.variables[index]);
        }
        let equations: usize = supports.rows.iter().map(size).sum();
        // If the model itself has too few equations, compiling it says so.
        if single == supports.rows.len() && equations != unknowns {
            errors.push(self.undetermined(supports, equations > unknowns));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Names the equations that fix only a mean product, and the amplitudes
    /// that they leave open.
    fn undetermined(&mut self, supports: &Supports, too_many: bool) -> Diagnostic {
        let model = &self.source.model;
        let mut open = Vec::new();
        for (index, own) in model.variables.iter().enumerate() {
            let group = self.groups.find(index);
            let off = self.groups.surplus[group];
            if supports.variables[index].wave && if too_many { off > 0 } else { off < 0 } {
                open.push(format!("`{}`", own.name));
            }
        }
        open.truncate(5);
        let what = if too_many { "overdetermined" } else { "not determined" };
        let text = if open.is_empty() {
            format!("the amplitudes of this model are {what}")
        } else {
            format!("the amplitudes of {} are {what}", open.join(", "))
        };
        let mut error = Diagnostic::error("phasor-undetermined", text).help(
            "an equation for a product, such as a power, says nothing about the phase between \
             its factors. Give a load by its impedance or its current, and a machine by currents \
             that follow from those of its rotor and voltages that lead to those of its rotor",
        );
        let mut shown = 0;
        for index in 0..self.source.rows.len() {
            let row = &self.source.rows[index];
            let alone = self.terms[index].linear.is_empty();
            let harmonics = self.harmonics(&row.residuals);
            let factors = std::mem::take(&mut self.terms[index].factors);
            let mixes = !supports.rows[index].wave || alone;
            let used = factors.iter().any(|(variable, _)| supports.variables[*variable].wave);
            if shown < 5 && mixes && used && harmonics != 0 {
                let name = row.place.name(model);
                error = error.at(&row.place.origin, format!("a product in `{name}`"));
                shown += 1;
            }
            self.terms[index].factors = factors;
        }
        error
    }
}
