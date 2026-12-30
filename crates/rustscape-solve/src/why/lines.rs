//! Straight lines instead of the equations of one system.
//!
//! Where a quantity moves a little, everything that depends on it moves in
//! proportion. This has the slopes of the equations of a system, and goes back in
//! time with them: from what a small change of each quantity after a piece of a
//! step does to the final result, it finds what it does before the piece.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use rustscape_compile::System;
use rustscape_ir::{Diagnostic, ExprId, Graph, HostFunction, Op};

use super::largest_first;
use crate::constrained::symbols_in;
use crate::linear::{LinearSolver, Pattern, solver};
use crate::plan::Context;
use crate::simulator::Outcome;
use crate::tape::{Slopes, Tape};

/// A symbol by what it stands for: the variable, the element and how many times
/// it is differentiated. Its number differs between systems.
pub(super) type Key = (usize, u32, u32);

#[inline]
pub(super) fn key(system: &System, symbol: usize) -> Key {
    let own = system.symbol(system.symbol_at(symbol));
    (own.variable.index(), own.element, own.order)
}

/// Which part of the matrix a symbol belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    /// Solved for, with its column.
    Unknown(usize),
    /// Integrated, with its place among the states.
    State(usize),
    /// Known beforehand.
    Given,
}

/// How a change of the final result comes about in a piece of a step.
#[derive(Debug, Default)]
pub(super) struct Effects {
    /// What the changes of symbols that are known beforehand add to it.
    pub given: Vec<(usize, f64)>,
    /// What the equations add that contain the time itself.
    pub time: f64,
}

/// The slopes of one system.
pub(super) struct Lines {
    pub system: Arc<System>,
    /// The symbols that the slopes depend on.
    pub needed: Vec<usize>,
    /// Each symbol by what it stands for.
    pub places: HashMap<Key, usize>,
    roles: Vec<Role>,
    /// The symbol and its derivative of each state. One whose derivative is a
    /// state too comes after it.
    states: Vec<(usize, usize)>,
    /// The row of the definition of each replaced symbol that can matter.
    definitions: BTreeMap<usize, usize>,
    slopes: Slopes,
    /// The row and the symbol of each slope.
    pairs: Vec<(usize, usize)>,
    /// The errors of the equations, then the definitions.
    values: Tape,
    /// Slopes by the time, with their rows.
    clock: Option<(Tape, Vec<usize>)>,
    /// How many of the rows are equations.
    equations: usize,
    /// For each slope of an equation the entry of the transposed matrix and the
    /// power of the step length, if there is one.
    entries: Vec<Option<(usize, i32)>>,
    count: usize,
    solver: Box<dyn LinearSolver>,
}

impl Lines {
    /// Prepares the slopes of a system. `asked` are symbols of the system or of
    /// others whose changes matter.
    #[inline]
    pub fn new(
        system: &Arc<System>,
        asked: &[Key],
        hosts: &[HostFunction],
        parameters: usize,
    ) -> Outcome<Self> {
        let symbols = system.symbol_count();
        let places: HashMap<Key, usize> = (0..symbols).map(|k| (key(system, k), k)).collect();
        let mut roles = vec![Role::Given; symbols];
        for (column, id) in system.unknowns().iter().enumerate() {
            roles[id.index()] = Role::Unknown(column);
        }
        let mut states: Vec<(usize, usize)> = system
            .states()
            .iter()
            .map(|own| (own.symbol.index(), own.derivative.index()))
            .collect();
        // Higher derivatives come first.
        largest_first(&mut states, |(symbol, _)| u64::from(key(system, *symbol).2));
        for (place, (symbol, _)) in states.iter().enumerate() {
            roles[*symbol] = Role::State(place);
        }
        let mut graph = system.graph().clone();
        let mut rows: Vec<ExprId> = system.equations().to_vec();
        let equations = rows.len();
        let mut definitions = BTreeMap::new();
        for (id, definition) in system.eliminated() {
            if asked.contains(&key(system, id.index())) {
                definitions.insert(id.index(), rows.len());
                rows.push(*definition);
            }
        }
        let values = Tape::new(&graph, &rows, symbols, parameters, &[]);
        let clock = time_slopes(&mut graph, &rows, hosts)?
            .map(|(roots, rows)| (Tape::new(&graph, &roots, symbols, parameters, &[]), rows));
        let mut needed: Vec<usize> = rows.iter().flat_map(|row| symbols_in(&graph, *row)).collect();
        needed.extend(system.unknowns().iter().map(|id| id.index()));
        needed.extend(states.iter().flat_map(|own| [own.0, own.1]));
        needed.sort_unstable();
        needed.dedup();
        let made = Slopes::new(&mut graph, &rows, hosts, |_| true, (symbols, parameters), &[]);
        let (slopes, pairs) = made.map_err(|error| vec![error])?;

        // Where a slope by a state counts: at the unknown that its change comes
        // from, times the length of the step for each integral in between.
        let end = |mut symbol: usize| {
            let mut power = 0;
            loop {
                match roles[symbol] {
                    Role::Unknown(column) => return Some((column, power)),
                    Role::State(place) => symbol = states[place].1,
                    Role::Given => return None,
                }
                power += 1;
            }
        };
        let mut lists: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); equations];
        let mut wanted = Vec::with_capacity(pairs.len());
        for &(row, symbol) in &pairs {
            let place = if row < equations { end(symbol) } else { None };
            if let Some((column, _)) = place {
                lists[row].insert(column, 0);
            }
            wanted.push(place.map(|(column, power)| (row, column, power)));
        }
        let mut count = 0;
        for entry in lists.iter_mut().flat_map(BTreeMap::values_mut) {
            *entry = count;
            count += 1;
        }
        let entries = wanted
            .into_iter()
            .map(|own| own.map(|(row, column, power)| (lists[row][&column], power)))
            .collect();
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        let solver = solver(Pattern::new(&shape)).map_err(|_| vec![undetermined()])?;
        Ok(Self {
            system: Arc::clone(system),
            needed,
            places,
            roles,
            states,
            definitions,
            slopes,
            pairs,
            values,
            clock,
            equations,
            entries,
            count,
            solver,
        })
    }

    /// The symbols that are integrated, by their derivatives.
    #[inline]
    pub fn derivatives(&self) -> impl Iterator<Item = usize> + '_ {
        self.states.iter().map(|own| own.1)
    }

    /// Solves the equations at one moment, with the states and everything given as
    /// they are in `values`. The solver need not have done that at a moment within a
    /// step where something jumps. Returns the unknowns and the defined symbols with
    /// their values, or nothing if the iteration does not converge.
    #[inline]
    pub fn solved(&self, context: &Context, values: &[f64]) -> Option<Vec<(usize, f64)>> {
        const MOST: usize = 20;
        let mut values = values.to_vec();
        let unknowns: Vec<usize> = self.system.unknowns().iter().map(|id| id.index()).collect();
        // The rows of each column; that of the solver is the transposed one.
        let mut lists: Vec<BTreeMap<usize, usize>> = vec![BTreeMap::new(); unknowns.len()];
        for &(row, symbol) in self.pairs.iter().filter(|own| own.0 < self.equations) {
            if let Role::Unknown(column) = self.roles[symbol] {
                lists[column].insert(row, 0);
            }
        }
        let mut count = 0;
        for entry in lists.iter_mut().flat_map(BTreeMap::values_mut) {
            *entry = count;
            count += 1;
        }
        let shape: Vec<Vec<usize>> = lists.iter().map(|l| l.keys().copied().collect()).collect();
        let mut solver = solver(Pattern::new(&shape)).ok()?;
        let mut first: Option<Vec<f64>> = None;
        for _ in 0..MOST {
            let mut right = context.run(&self.values, &values);
            right.truncate(self.equations);
            let slopes = context.derive(&self.slopes, &values);
            let mut matrix = vec![0.0; count];
            for ((row, symbol), slope) in self.pairs.iter().zip(&slopes) {
                if let (true, Role::Unknown(column)) = (*row < self.equations, self.roles[*symbol])
                {
                    matrix[lists[column][row]] += slope;
                }
            }
            solver.factor(&matrix).ok()?;
            solver.solve(&mut right);
            if right.iter().any(|own| !own.is_finite()) {
                return None;
            }
            for (symbol, change) in unknowns.iter().zip(&right) {
                values[*symbol] -= change;
            }
            let sizes = first.get_or_insert_with(|| right.iter().map(|own| own.abs()).collect());
            let small = |(k, change): (usize, &f64)| {
                change.abs() <= 1e-9 * (values[unknowns[k]].abs() + sizes[k])
            };
            if right.iter().enumerate().all(small) {
                let all = context.run(&self.values, &values);
                let defined = self.definitions.iter().map(|(symbol, row)| (*symbol, all[*row]));
                return Some(
                    unknowns
                        .iter()
                        .map(|symbol| (*symbol, values[*symbol]))
                        .chain(defined)
                        .collect(),
                );
            }
        }
        None
    }

    /// Goes back over a piece of a step of some length, which is zero for a jump
    /// in which no state moves by itself.
    ///
    /// `weights` say by how much the final result changes with the change of each
    /// symbol in this piece. `changes` are those of symbols known beforehand.
    /// `rates` gets for each derivative of a state how much its value before the
    /// piece adds to the result.
    #[inline]
    pub fn back(
        &mut self,
        context: &Context,
        values: &[f64],
        length: f64,
        weights: &[(usize, f64)],
        changes: impl Fn(usize) -> f64,
        rates: &mut [f64],
    ) -> Result<Effects, Diagnostic> {
        let slopes = context.derive(&self.slopes, values);
        let mut matrix = vec![0.0; self.count];
        for (slope, entry) in slopes.iter().zip(&self.entries) {
            if let Some((entry, power)) = entry {
                matrix[*entry] += if *power == 0 { *slope } else { slope * length.powi(*power) };
            }
        }
        let mut total = vec![0.0; values.len()];
        let mut rows = vec![0.0; self.definitions.len()];
        for &(symbol, weight) in weights {
            match self.definitions.get(&symbol) {
                Some(row) => rows[row - self.equations] += weight,
                None => total[symbol] += weight,
            }
        }
        for ((row, symbol), slope) in self.pairs.iter().zip(&slopes) {
            if *row >= self.equations {
                total[*symbol] += rows[row - self.equations] * slope;
            }
        }

        // How the result depends on the errors of the equations.
        let mut right = vec![0.0; self.equations];
        let mut pushed = vec![0.0; self.states.len()];
        for (place, (symbol, derivative)) in self.states.iter().enumerate().rev() {
            pushed[place] += total[*symbol];
            let part = length * pushed[place];
            match self.roles[*derivative] {
                Role::Unknown(column) => right[column] += part,
                Role::State(other) => pushed[other] += part,
                Role::Given => {}
            }
        }
        for (symbol, role) in self.roles.iter().enumerate() {
            if let Role::Unknown(column) = role {
                right[*column] += total[symbol];
            }
        }
        if right.iter().any(|own| *own != 0.0) {
            self.solver.factor(&matrix).map_err(|_| undetermined())?;
            self.solver.solve(&mut right);
        }
        for ((row, symbol), slope) in self.pairs.iter().zip(&slopes) {
            if *row < self.equations && right[*row] != 0.0 {
                total[*symbol] -= right[*row] * slope;
            }
        }

        let mut pushed = vec![0.0; self.states.len()];
        for (place, (symbol, derivative)) in self.states.iter().enumerate().rev() {
            pushed[place] += total[*symbol];
            let part = length * pushed[place];
            rates[*derivative] += part;
            if let Role::State(other) = self.roles[*derivative] {
                pushed[other] += part;
            }
        }
        let mut effects = Effects::default();
        for (symbol, role) in self.roles.iter().enumerate() {
            if *role == Role::Given && total[symbol] != 0.0 {
                let change = changes(symbol);
                if change != 0.0 {
                    effects.given.push((symbol, total[symbol] * change));
                }
            }
        }
        if let Some((tape, places)) = &self.clock {
            for (row, slope) in places.iter().zip(context.run(tape, values)) {
                effects.time += length
                    * match row.checked_sub(self.equations) {
                        Some(definition) => rows[definition] * slope,
                        None => -right[*row] * slope,
                    };
            }
        }
        Ok(effects)
    }
}

/// The derivatives of the rows by the time, as far as they contain it.
#[inline]
fn time_slopes(
    graph: &mut Graph,
    rows: &[ExprId],
    hosts: &[HostFunction],
) -> Outcome<Option<(Vec<ExprId>, Vec<usize>)>> {
    let time = graph.time();
    let (mut roots, mut places) = (Vec::new(), Vec::new());
    for (place, row) in rows.iter().enumerate() {
        if !graph.reachable(&[*row]).iter().any(|id| matches!(graph.op(*id), Op::Time)) {
            continue;
        }
        let slope = graph.differentiate(*row, time, hosts, 1_000_000);
        if let Some(slope) = slope.map_err(|error| vec![error])?.expression {
            roots.push(slope);
            places.push(place);
        }
    }
    Ok((!roots.is_empty()).then_some((roots, places)))
}

#[inline]
fn undetermined() -> Diagnostic {
    let text = "the equations do not determine how everything moves at this moment";
    Diagnostic::error("cannot-explain", text)
}
