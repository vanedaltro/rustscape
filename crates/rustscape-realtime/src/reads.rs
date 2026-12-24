//! Which unknowns each equation of a plan uses, and how.

use std::collections::{BTreeMap, BTreeSet};

use crate::extract::Degree;
use crate::plan::{Role, StepPlan};
use crate::program::Operand;

/// Something that decides the factors of linear equations: a condition that is
/// held or a variable that events set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Key {
    Held(u32),
    Symbol(u32),
}

/// What some equations need to be solved for their own unknowns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Traits {
    /// Newton's method has to iterate.
    pub nonlinear: bool,
    /// Conditions depend on the unknowns, so that they have to be found again.
    pub searches: bool,
    /// The matrix depends on time, inputs or other unknowns.
    pub varies: bool,
    /// What else it depends on.
    pub keys: BTreeSet<Key>,
}

/// An equation.
#[derive(Debug, Default)]
pub(crate) struct Row {
    /// The unknowns that it uses at the same moment: algebraic variables, rates,
    /// and everything that decides one of its conditions.
    pub now: BTreeSet<usize>,
    /// Those of which it uses only integrals. A change of them has an effect in
    /// proportion to the length of the step.
    pub later: BTreeSet<usize>,
    /// Every symbol of an unknown that it uses, also in its conditions.
    pub symbols: BTreeSet<u32>,
    pub held: BTreeSet<u32>,
    operations: Vec<u32>,
}

/// What the slope of an entry of the matrix depends on.
#[derive(Debug, Default)]
struct Slope {
    varies: bool,
    keys: BTreeSet<Key>,
}

pub(crate) struct Reads<'a> {
    plan: &'a StepPlan,
    pub rows: Vec<Row>,
    /// For each symbol its unknown, if it has one.
    pub unknown: Vec<Option<usize>>,
    slopes: Vec<Slope>,
    /// The entries of the matrix in each equation.
    entries: Vec<Vec<usize>>,
    /// The unknowns that decide each condition.
    deciders: Vec<BTreeSet<usize>>,
}

impl<'a> Reads<'a> {
    pub fn new(plan: &'a StepPlan) -> Self {
        // For each symbol its unknown and the integrations between them.
        let mut place: Vec<Option<(usize, u32)>> = vec![None; plan.symbols.len()];
        for (column, unknown) in plan.unknowns.iter().enumerate() {
            place[unknown.symbol as usize] = Some((column, 0));
        }
        for integral in &plan.integrals {
            let rate = place[integral.rate as usize];
            place[integral.value as usize] = rate.map(|(column, count)| (column, count + 1));
        }
        let unknown: Vec<Option<usize>> =
            place.iter().map(|p| p.map(|(column, _)| column)).collect();
        let of = |operand: &Operand| match operand {
            Operand::Symbol(k) => unknown[*k as usize].map(|_| *k),
            _ => None,
        };
        let conditions: Vec<BTreeSet<u32>> = (0..plan.held.len())
            .map(|k| plan.conditions.reads(&[k]).iter().filter_map(of).collect())
            .collect();
        let mut entries = vec![Vec::new(); plan.equations.len()];
        // Of which unknowns an equation uses which integrals smoothly.
        let mut smooth: BTreeSet<(u32, u32, u32)> = BTreeSet::new();
        for (k, entry) in plan.entries.iter().enumerate() {
            entries[entry.row as usize].push(k);
            smooth.insert((entry.row, entry.column, entry.integrations));
        }
        let mut rows = Vec::new();
        for row in 0..plan.equations.len() {
            let mut found = Row { operations: plan.residuals.needed(&[row]), ..Row::default() };
            for operand in plan.residuals.reads(&[row]) {
                match operand {
                    Operand::Symbol(k) => {
                        let Some((column, count)) = place[k as usize] else { continue };
                        found.symbols.insert(k);
                        let position = |k: usize| u32::try_from(k).unwrap_or(u32::MAX);
                        // Without a slope the effect can be a jump.
                        let smooth = smooth.contains(&(position(row), position(column), count));
                        let list =
                            if count > 0 && smooth { &mut found.later } else { &mut found.now };
                        list.insert(column);
                    }
                    Operand::Held(k) => {
                        found.held.insert(k);
                        let symbols = &conditions[k as usize];
                        found.symbols.extend(symbols);
                        found.now.extend(symbols.iter().filter_map(|k| unknown[*k as usize]));
                    }
                    _ => {}
                }
            }
            found.later = &found.later - &found.now;
            rows.push(found);
        }
        let deciders = conditions
            .iter()
            .map(|symbols| symbols.iter().filter_map(|k| unknown[*k as usize]).collect())
            .collect();
        let first = plan.equations.len();
        let slope = |k: usize| {
            let mut slope = Slope::default();
            for operand in plan.linearised.reads(&[first + plan.entries[k].slope as usize]) {
                match operand {
                    Operand::Held(k) => _ = slope.keys.insert(Key::Held(k)),
                    Operand::Symbol(k) if plan.symbols[k as usize].role == Role::Discrete => {
                        slope.keys.insert(Key::Symbol(k));
                    }
                    Operand::Parameter(_) => {}
                    _ => slope.varies = true,
                }
            }
            slope
        };
        let slopes = (0..plan.entries.len()).map(slope).collect();
        Self { plan, rows, unknown, slopes, entries, deciders }
    }

    /// The equations that have an unknown at the same moment with a slope, as
    /// columns by row.
    pub fn immediate(&self) -> Vec<BTreeSet<usize>> {
        let of = |list: &Vec<usize>| {
            let entries = list.iter().map(|k| &self.plan.entries[*k]);
            entries.filter(|entry| entry.integrations == 0).map(|e| e.column as usize).collect()
        };
        self.entries.iter().map(of).collect()
    }

    /// The entries of the matrix in an equation.
    pub fn entries(&self, row: usize) -> &[usize] {
        &self.entries[row]
    }

    /// What it takes to solve some equations for the unknowns for which `own` is
    /// true.
    pub fn traits(&self, rows: &[usize], own: &[bool]) -> Traits {
        let mut memory = vec![Degree::None; self.plan.residuals.operations.len()];
        let mut traits =
            Traits { nonlinear: false, searches: false, varies: false, keys: BTreeSet::new() };
        for row in rows {
            let entry = &self.rows[*row];
            let mine =
                |symbol: u32| self.unknown[symbol as usize].is_some_and(|column| own[column]);
            let residuals = &self.plan.residuals;
            let degree = residuals.degree(*row, &entry.operations, mine, &mut memory);
            traits.nonlinear |= degree > Degree::Linear;
            traits.searches |= entry
                .held
                .iter()
                .any(|held| self.deciders[*held as usize].iter().any(|column| own[*column]));
            for k in &self.entries[*row] {
                if own[self.plan.entries[*k].column as usize] {
                    traits.varies |= self.slopes[*k].varies;
                    traits.keys.extend(&self.slopes[*k].keys);
                }
            }
        }
        traits
    }

    /// For each unknown the equations that use only integrals of it.
    pub fn readers(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut readers: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (row, entry) in self.rows.iter().enumerate() {
            for column in &entry.later {
                readers.entry(*column).or_default().push(row);
            }
        }
        readers
    }
}
