//! Chooses the parts into which a system of equations is split.
//!
//! An equation uses an unknown either at the same moment, or only through an
//! integral. Within a step, the second kind has an effect in proportion to the
//! length of the step. Only there a system can be cut: one side uses a value that
//! is continued from the step before.
//!
//! Equations that need each other at the same moment stay together. All others
//! are parts at first, and parts that are solved in the same way are joined
//! again, because that saves nothing but costs accuracy. Then the error that
//! comes back to a continued value through the other parts is calculated, with a
//! bound that holds for all examined situations and any sequence of them. Where
//! it is too large, the cut is taken back.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_compile::structure::{Incidence, Matching};
use rustscape_solve::linear::{Pattern, solver};

use crate::plan::{MatrixEntry, StepPlan};
use crate::reads::{Reads, Traits};
use crate::sample::{HUGE, View};
use crate::stable::unstable;

/// If a change of a continued value has more than this share of its full effect
/// already within the time of a jump, the connection is rigid.
const RIGID: f64 = 0.1;

/// Smaller effects than this do not count as rigid.
const NOTHING: f64 = 1e-9;

/// After as many attempts, the system stays whole.
const ATTEMPTS: usize = 40;

/// More continued values than this are not examined.
const MOST: usize = 300;

/// Equations with as many unknowns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub rows: Vec<usize>,
    pub columns: Vec<usize>,
    pub traits: Traits,
}

/// Why something could not be cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Obstacle {
    /// The error of the unknown comes back with this factor.
    Feedback(usize, f64),
    /// The unknown moves others at once.
    Rigid(usize),
    /// The unknown changes so fast that continuing it would make the run unstable.
    Fast(usize),
    /// Without this unknown, a part is not determined.
    Open(usize),
    /// There are too many connections.
    Many(usize),
}

/// The parts in the order in which they are solved.
#[derive(Debug, Default)]
pub(crate) struct Cut {
    pub groups: Vec<Group>,
    /// Unknowns whose integrals are continued from the step before, with the
    /// error that comes back to them.
    pub delayed: BTreeMap<usize, f64>,
    /// What prevented a finer division, the most important first.
    pub obstacles: Vec<Obstacle>,
    /// Number of sets of equations that need each other at the same moment.
    pub atoms: usize,
}

/// The division while it is looked for.
struct Search<'a> {
    reads: &'a Reads<'a>,
    /// For each unknown the equations that use only integrals of it.
    readers: BTreeMap<usize, Vec<usize>>,
    /// Which unknown belongs to which equation.
    pairs: Matching,
    /// For each equation, unknowns that must not be continued for it although it
    /// uses only their integrals.
    fixed: Vec<BTreeSet<usize>>,
}

/// Everything in one part.
pub(crate) fn whole(reads: &Reads, size: usize) -> Cut {
    let all: Vec<usize> = (0..size).collect();
    let traits = reads.traits(&all, &vec![true; size]);
    let groups = vec![Group { rows: all.clone(), columns: all, traits }];
    Cut { groups, ..Cut::default() }
}

/// Divides the equations of a plan. The error that comes back to a continued
/// value stays below `limit` times itself.
pub(crate) fn cut(plan: &StepPlan, reads: &Reads, views: &[View], limit: f64) -> Cut {
    let size = plan.unknowns.len();
    let mut search = Search {
        reads,
        readers: reads.readers(),
        pairs: Matching { rows: Vec::new(), columns: Vec::new() },
        fixed: vec![BTreeSet::new(); size],
    };
    let mut obstacles: Vec<Obstacle> = Vec::new();
    for _ in 0..ATTEMPTS {
        if !search.pair() {
            break;
        }
        let (atoms, groups) = search.divide();
        let delayed = delayed(reads, &groups);
        let found = if delayed.len() > MOST {
            Err((vec![Obstacle::Many(delayed.len())], delayed.into_iter().collect()))
        } else {
            examine(plan, reads, views, &groups, &delayed.into_iter().collect::<Vec<_>>(), limit)
        };
        match found {
            Ok(delayed) => return Cut { groups, delayed, obstacles, atoms },
            Err((mut reasons, columns)) => {
                reasons.append(&mut obstacles);
                obstacles = reasons;
                if !search.fix(&columns) {
                    break;
                }
            }
        }
    }
    Cut { obstacles, ..whole(reads, size) }
}

impl Search<'_> {
    /// Finds which equation determines which unknown. An equation that limits
    /// integrals only, such as one between two positions, needs them at once.
    fn pair(&mut self) -> bool {
        loop {
            let mut rows = self.reads.immediate();
            for (row, fixed) in rows.iter_mut().zip(&self.fixed) {
                row.extend(fixed);
            }
            let columns = rows.len();
            let rows = rows.into_iter().map(|row| row.into_iter().collect()).collect();
            let incidence = Incidence { rows, columns };
            self.pairs = incidence.matching();
            if self.pairs.size() == columns {
                return true;
            }
            let mut more = false;
            for row in (0..columns).filter(|row| self.pairs.rows[*row].is_none()) {
                for other in incidence.alternating(&self.pairs.columns, row).0 {
                    let later = &self.reads.rows[other].later;
                    more |= later.iter().fold(false, |more, c| self.fixed[other].insert(*c) | more);
                }
            }
            if !more {
                return false;
            }
        }
    }

    /// Requires the present values of unknowns everywhere. Returns whether that
    /// changes anything.
    fn fix(&mut self, columns: &[usize]) -> bool {
        let mut more = false;
        for column in columns {
            for row in self.readers.get(column).into_iter().flatten() {
                more |= self.fixed[*row].insert(*column);
            }
        }
        more
    }

    /// The unknowns that an equation needs at the same moment.
    fn now(&self, row: usize) -> BTreeSet<usize> {
        &self.reads.rows[row].now | &self.fixed[row]
    }

    /// Finds the smallest sets of equations that need each other at once, and
    /// joins those that are solved alike. Returns the number of sets and the
    /// groups in order.
    fn divide(&self) -> (usize, Vec<Group>) {
        let size = self.reads.rows.len();
        let all = |row: usize| &self.now(row) | &self.reads.rows[row].later;
        let blocks = |rows: Vec<Vec<usize>>| Incidence { rows, columns: size }.blocks(&self.pairs);
        let atoms = blocks((0..size).map(|row| self.now(row).into_iter().collect()).collect());
        let loops = blocks((0..size).map(|row| all(row).into_iter().collect()).collect());
        let (mut atom_of, mut loop_of) = (vec![0; size], vec![0; size]);
        for (of, list) in [(&mut atom_of, &atoms), (&mut loop_of, &loops)] {
            for (k, rows) in list.iter().enumerate() {
                for row in rows {
                    of[*row] = k;
                }
            }
        }
        // The atoms that each atom uses. A connection through an integral only
        // counts if nothing leads back, because then no cut is needed.
        let mut uses = vec![BTreeSet::new(); atoms.len()];
        for row in 0..size {
            let now = self.now(row);
            for column in all(row) {
                let Some(other) = self.pairs.columns[column] else { continue };
                if now.contains(&column) || loop_of[row] != loop_of[other] {
                    uses[atom_of[row]].insert(atom_of[other]);
                }
            }
        }
        let groups = self.join(&atoms, &uses);
        let mut group_of = vec![0; atoms.len()];
        for (k, group) in groups.iter().enumerate() {
            for atom in group {
                group_of[*atom] = k;
            }
        }
        let row_group: Vec<usize> = atom_of.iter().map(|atom| group_of[*atom]).collect();
        let order = self.order(groups.len(), &row_group);
        let sorted = order.into_iter().map(|k| {
            let mut rows: Vec<usize> =
                groups[k].iter().flat_map(|atom| atoms[*atom].iter().copied()).collect();
            rows.sort_unstable();
            self.group(rows)
        });
        (atoms.len(), sorted.collect())
    }

    fn group(&self, rows: Vec<usize>) -> Group {
        let mut columns: Vec<usize> = rows.iter().filter_map(|row| self.pairs.rows[*row]).collect();
        columns.sort_unstable();
        let mut own = vec![false; self.reads.rows.len()];
        for column in &columns {
            own[*column] = true;
        }
        let traits = self.reads.traits(&rows, &own);
        Group { rows, columns, traits }
    }

    /// Joins atoms that are solved alike, unless something else has to be solved
    /// between them.
    fn join(&self, atoms: &[Vec<usize>], uses: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
        let mut groups: Vec<(Vec<usize>, Group)> = Vec::new();
        let mut group_of: Vec<Option<usize>> = vec![None; atoms.len()];
        for (atom, rows) in atoms.iter().enumerate() {
            let own = self.group(rows.clone());
            let mut joined = None;
            for (k, (_, group)) in groups.iter().enumerate() {
                if !alike(&group.traits, &own.traits) {
                    continue;
                }
                let rows = [&group.rows[..], &own.rows].concat();
                // What is not linear stays so in a larger set. Finding out again would
                // take very long for a large model.
                let both = if own.traits.nonlinear {
                    let columns = [&group.columns[..], &own.columns].concat();
                    Group { rows, columns, traits: own.traits.clone() }
                } else {
                    self.group(rows)
                };
                if alike(&both.traits, &own.traits)
                    && !is_between(atom, k, uses, &group_of, &groups)
                {
                    joined = Some((k, both));
                    break;
                }
            }
            if let Some((k, both)) = joined {
                groups[k].0.push(atom);
                groups[k].1 = both;
                group_of[atom] = Some(k);
            } else {
                group_of[atom] = Some(groups.len());
                groups.push((vec![atom], own));
            }
        }
        groups.into_iter().map(|(atoms, _)| atoms).collect()
    }

    /// An order in which every group finds what it needs at the same moment, and
    /// few values have to be continued.
    fn order(&self, count: usize, group_of: &[usize]) -> Vec<usize> {
        let mut needs = vec![BTreeSet::new(); count];
        let mut likes = vec![BTreeSet::new(); count];
        for (row, group) in group_of.iter().enumerate() {
            let of = |column: &usize| self.pairs.columns[*column].map(|row| group_of[row]);
            needs[*group].extend(self.now(row).iter().filter_map(of));
            let later = self.reads.rows[row].later.iter();
            likes[*group].extend(later.filter_map(|c| of(c).map(|other| (other, *c))));
        }
        let mut order: Vec<usize> = Vec::new();
        let mut open: BTreeSet<usize> = (0..count).collect();
        while !open.is_empty() {
            let ready =
                |k: &&usize| needs[**k].iter().all(|other| other == *k || !open.contains(other));
            let missing = |k: &&usize| {
                let others = likes[**k].iter();
                others.filter(|(other, _)| other != *k && open.contains(other)).count()
            };
            // Joining never makes a circle, so that one is always ready.
            let next = open.iter().filter(ready).min_by_key(missing).or(open.first()).copied();
            let Some(next) = next else { break };
            open.remove(&next);
            order.push(next);
        }
        order
    }
}

/// Whether sets of equations are solved in the same way, so that nothing is saved
/// by solving them one after the other. Linear ones with different conditions
/// are not alike: together they have more modes, each with its own factors.
fn alike(a: &Traits, b: &Traits) -> bool {
    a.nonlinear == b.nonlinear
        && (a.nonlinear || (a.searches == b.searches && a.varies == b.varies && a.keys == b.keys))
}

/// Whether an atom needs a group through others, or the other way round.
fn is_between(
    atom: usize,
    group: usize,
    uses: &[BTreeSet<usize>],
    group_of: &[Option<usize>],
    groups: &[(Vec<usize>, Group)],
) -> bool {
    let inside = |k: usize| group_of[k] == Some(group);
    let members = |k: usize| match group_of[k] {
        Some(group) => groups[group].0.clone(),
        None => vec![k],
    };
    let reaches = |from: &[usize], goal: &dyn Fn(usize) -> bool, own: &dyn Fn(usize) -> bool| {
        let mut seen = BTreeSet::new();
        // A direct connection does no harm.
        let mut pending: Vec<usize> =
            from.iter().flat_map(|k| &uses[*k]).copied().filter(|k| !goal(*k)).collect();
        while let Some(next) = pending.pop() {
            if goal(next) {
                return true;
            }
            if !own(next) && seen.insert(next) {
                for member in members(next) {
                    seen.insert(member);
                    pending.extend(&uses[member]);
                }
            }
        }
        false
    };
    let own = [atom];
    reaches(&own, &inside, &|k| k == atom) || reaches(&groups[group].0, &|k| k == atom, &inside)
}

/// The place of each equation and of each unknown in the order.
pub(crate) fn places(groups: &[Group], size: usize) -> (Vec<usize>, Vec<usize>) {
    let (mut rows, mut columns) = (vec![0; size], vec![0; size]);
    for (k, group) in groups.iter().enumerate() {
        for row in &group.rows {
            rows[*row] = k;
        }
        for column in &group.columns {
            columns[*column] = k;
        }
    }
    (rows, columns)
}

/// The unknowns that an equation uses before they are found.
fn delayed(reads: &Reads, groups: &[Group]) -> BTreeSet<usize> {
    let (row_place, column_place) = places(groups, reads.rows.len());
    let mut delayed = BTreeSet::new();
    for (row, entry) in reads.rows.iter().enumerate() {
        delayed.extend(entry.later.iter().filter(|c| column_place[**c] > row_place[row]));
    }
    delayed
}

/// How strongly continued values act on each other through one step.
struct Influence {
    /// The largest effect of an error of each of them on each, by row and
    /// column, over all situations.
    back: Vec<Vec<f64>>,
    /// The largest effect on any integral, in proportion to its typical size: at
    /// the length of a step, and at that of a jump.
    moved: Vec<BTreeMap<usize, (f64, f64)>>,
}

type Failure = (Vec<Obstacle>, Vec<usize>);

/// Examines a division. Returns the error that comes back to each continued
/// value, or what is wrong and the unknowns that must not be continued.
fn examine(
    plan: &StepPlan,
    reads: &Reads,
    views: &[View],
    groups: &[Group],
    delayed: &[usize],
    limit: f64,
) -> Result<BTreeMap<usize, f64>, Failure> {
    let influence = match influence(plan, views, groups, delayed) {
        Ok(influence) => influence,
        Err(column) => {
            // The equations around it need more of what they use.
            let (_, places) = places(groups, plan.unknowns.len());
            let group = &groups[places[column]];
            let mut around: BTreeSet<usize> = group.columns.iter().copied().collect();
            for row in &group.rows {
                around.extend(&reads.rows[*row].later);
            }
            return Err((vec![Obstacle::Open(column)], around.into_iter().collect()));
        }
    };
    let rigid = influence.moved.iter().zip(delayed).filter(|(moved, _)| {
        let strong = |(step, jump): &(f64, f64)| *jump > NOTHING && *jump > RIGID * step;
        moved.values().any(strong)
    });
    let rigid: Vec<usize> = rigid.map(|(_, column)| *column).collect();
    if plan.events.is_some() && !rigid.is_empty() {
        return Err((rigid.iter().map(|column| Obstacle::Rigid(*column)).collect(), rigid));
    }
    let back = &influence.back;
    let (radius, shares) = radius(back);
    // Also true for what is not a number.
    let good = radius <= limit;
    if !good {
        let largest = shares.iter().copied().fold(0.0, f64::max);
        let worst = shares.iter().enumerate().filter(|(_, share)| **share >= 0.5 * largest);
        let worst: Vec<usize> = worst.map(|(k, _)| delayed[k]).collect();
        let worst = if worst.is_empty() { delayed.to_vec() } else { worst };
        let reasons = worst.iter().map(|column| Obstacle::Feedback(*column, radius)).collect();
        return Err((reasons, worst));
    }
    if let Some(column) = unstable(plan, views, groups, delayed) {
        return Err((vec![Obstacle::Fast(column)], vec![column]));
    }
    let returned = |k: usize| {
        let pairs = (0..delayed.len()).map(|j| (back[k][j] * back[j][k]).sqrt());
        pairs.fold(0.0, f64::max)
    };
    Ok(delayed.iter().enumerate().map(|(k, column)| (*column, returned(k))).collect())
}

/// Calculates the influence, or returns an unknown that the parts do not
/// determine although the whole system does.
fn influence(
    plan: &StepPlan,
    views: &[View],
    groups: &[Group],
    delayed: &[usize],
) -> Result<Influence, usize> {
    let size = plan.unknowns.len();
    let count = delayed.len();
    let mut influence =
        Influence { back: vec![vec![0.0; count]; count], moved: vec![BTreeMap::new(); count] };
    let Some(first) = views.first() else { return Ok(influence) };
    let (row_place, column_place) = places(groups, size);
    let kept = |(column, row): (u32, u32)| column_place[column as usize] <= row_place[row as usize];
    let mut pattern = vec![Vec::new(); size];
    for (column, row) in first.matrix.keys().filter(|place| kept(**place)) {
        pattern[*column as usize].push(*row as usize);
    }
    let mut solver = solver(Pattern::new(&pattern)).map_err(|singular| singular.column)?;
    let mut solution = vec![0.0; size];
    // Nobody can expect accuracy without any inductance, for example.
    for view in views.iter().filter(|view| !view.extreme) {
        let values = view.matrix.iter().filter(|(place, _)| kept(**place));
        let values: Vec<f64> = values.map(|(_, value)| *value).collect();
        solver.factor(&values).map_err(|singular| singular.column)?;
        for (k, column) in delayed.iter().enumerate() {
            solution.fill(0.0);
            let position = u32::try_from(*column).unwrap_or(u32::MAX);
            let own = view.matrix.range((position, 0)..=(position, u32::MAX));
            for ((_, row), value) in own.filter(|(place, _)| !kept(**place)) {
                solution[*row as usize] = *value;
            }
            solver.solve(&mut solution);
            let bad = solution.iter().position(|x| !x.is_finite() || x.abs() > HUGE);
            if let Some(column) = bad {
                return Err(column);
            }
            for (j, other) in delayed.iter().enumerate() {
                influence.back[j][k] = influence.back[j][k].max(solution[*other].abs());
            }
            for (other, value) in solution.iter().enumerate().filter(|(_, value)| **value != 0.0) {
                if plan.unknowns[other].integrated.is_some() {
                    let largest = influence.moved[k].entry(other).or_insert((0.0, 0.0));
                    let is_jump = view.length > 0 && view.length + 1 == view.lengths;
                    let largest = if is_jump { &mut largest.1 } else { &mut largest.0 };
                    *largest = largest.max(value.abs());
                }
            }
        }
    }
    Ok(influence)
}

/// A bound for the largest eigenvalue of a matrix without negative entries, and
/// how much each row and column takes part in it.
///
/// For any positive vector `x` the largest `(A x)_k / x_k` is such a bound (Collatz
/// and Wielandt). Multiplying again and again makes it narrow. Because the entries
/// are the largest of all situations, the bound also holds for products of
/// different ones.
fn radius(matrix: &[Vec<f64>]) -> (f64, Vec<f64>) {
    let size = matrix.len();
    if size == 0 {
        return (0.0, Vec::new());
    }
    let mut bound = f64::INFINITY;
    let mut follow = |entry: &dyn Fn(usize, usize) -> f64| {
        let mut x = vec![1.0_f64; size];
        for _ in 0..200 {
            let product = |row: usize| (0..size).map(|k| entry(row, k) * x[k]).sum::<f64>();
            let product: Vec<f64> = (0..size).map(product).collect();
            let ratio = product.iter().zip(&x).map(|(y, x)| y / x).fold(0.0, f64::max);
            bound = bound.min(ratio);
            if ratio == 0.0 || !ratio.is_finite() {
                break;
            }
            // Adding the old vector keeps it positive and stops it from turning
            // round in circles.
            let next: Vec<f64> = product.iter().zip(&x).map(|(y, x)| y / ratio + x).collect();
            let largest = next.iter().copied().fold(0.0, f64::max);
            x = next.iter().map(|value| (value / largest).max(1e-200)).collect();
        }
        x
    };
    let right = follow(&|row, column| matrix[row][column]);
    let left = follow(&|row, column| matrix[column][row]);
    let shares = right.iter().zip(&left).map(|(a, b)| a * b).collect();
    (bound, shares)
}

/// The entries of the matrix that belong to a group, with positions in it.
pub(crate) fn inner(plan: &StepPlan, reads: &Reads, group: &Group) -> Vec<(usize, MatrixEntry)> {
    let mut entries = Vec::new();
    for (row, position) in (0..).zip(&group.rows) {
        for k in reads.entries(*position) {
            let entry = plan.entries[*k];
            if let Ok(column) = group.columns.binary_search(&(entry.column as usize)) {
                let column = u32::try_from(column).unwrap_or(u32::MAX);
                entries.push((entry.slope as usize, MatrixEntry { row, column, ..entry }));
            }
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::radius;

    #[test]
    fn the_bound_for_eigenvalues_is_narrow() {
        // The eigenvalues are plus and minus 0.02.
        let (bound, shares) = radius(&[vec![0.0, 4.0], vec![1e-4, 0.0]]);
        assert!((0.02 - 1e-12..0.0201).contains(&bound), "{bound}");
        assert!((shares[0] / shares[1] - 1.0).abs() < 1e-3);
        // Nothing comes back here, whatever the size of the entries.
        let (bound, _) = radius(&[vec![0.0, 1000.0], vec![0.0, 0.0]]);
        assert!(bound < 0.01, "{bound}");
    }
}
