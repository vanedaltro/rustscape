//! Values that come closest to equations which cannot all hold.
//!
//! The sum of the squared errors is made as small as possible. At such a point
//! the errors, each multiplied by the slopes of its equation, cancel out for
//! every unknown. They show which equations contradict each other: any others
//! have no error there or do not take part in the balance.

use std::collections::BTreeSet;

use rustscape_ir::{DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, HostFunction};

use crate::constrained::{symbols_in, variable};
use crate::linear::{LinearSolver, Pattern, solver};
use crate::plan::Context;
use crate::tape::Tape;

const ITERATIONS: usize = 400;

/// Equations hold if their errors in typical sizes are this small.
const EXACT: f64 = 1e-8;

/// Something takes part in a balance if its share is at least this large
/// compared with that of the one through which it was found.
const SHARE: f64 = 1e-4;

/// Shares below this part of the pull are due to rounding. Where the slopes of
/// an equation change, the closest point is only known to half of all digits.
const NOISE: f64 = 1e-9;
const BENT_NOISE: f64 = 1e-6;

/// An unknown with its typical size and its bounds.
#[derive(Debug, Clone, Copy)]
pub(super) struct Column {
    pub symbol: usize,
    pub size: f64,
    pub bounds: (f64, f64),
}

/// Where an entry of the matrix comes from.
#[derive(Clone, Copy)]
enum Entry {
    Column(usize),
    Slope(usize),
    Row(usize),
}

pub(super) struct Least {
    columns: Vec<Column>,
    rows: Tape,
    count: usize,
    slopes: Tape,
    /// Row and column of each slope.
    places: Vec<(usize, usize)>,
    entries: Vec<Entry>,
    solver: Box<dyn LinearSolver>,
    /// Whether the slopes of each row are the same everywhere.
    linear: Vec<bool>,
}

/// The point that was found.
#[derive(Debug, Clone)]
pub(super) struct Closest {
    pub values: Vec<f64>,
    /// The error of each equation relative to its largest slope.
    pub errors: Vec<f64>,
    /// The same with the slopes at this point instead of the first one. This is
    /// how far away a solution is, in typical sizes.
    distances: Vec<f64>,
    /// Whether the slopes of each row are the same everywhere.
    linear: Vec<bool>,
    /// How strongly each equation pulls.
    pulls: Vec<f64>,
    /// The slopes with their places.
    slopes: Vec<(usize, usize, f64)>,
    /// For each column that is held by a bound, how strongly.
    held: Vec<Option<f64>>,
}

impl Closest {
    /// Whether the first equations all hold.
    pub fn holds(&self, count: usize) -> bool {
        self.distances[..count].iter().all(|error| error.abs() <= EXACT)
    }

    /// Whether some rows only have terms in proportion to the unknowns. If
    /// they cannot hold together near one point, they cannot anywhere.
    pub fn is_linear(&self, rows: &[usize]) -> bool {
        rows.iter().all(|row| self.linear[*row])
    }

    /// Prepares the search for what is in balance with what.
    pub fn balance(&self) -> Balance<'_> {
        let mut by_row = vec![Vec::new(); self.pulls.len()];
        let mut by_column = vec![Vec::new(); self.held.len()];
        for &(row, column, slope) in &self.slopes {
            let share = (slope * self.pulls[row]).abs();
            by_row[row].push((column, share));
            by_column[column].push((row, share));
        }
        Balance { point: self, by_row, by_column }
    }
}

/// How strongly equations pull at the unknowns.
pub(super) struct Balance<'c> {
    point: &'c Closest,
    /// The columns of each row.
    by_row: Vec<Vec<(usize, f64)>>,
    /// The rows of each column.
    by_column: Vec<Vec<(usize, f64)>>,
}

impl Balance<'_> {
    /// Everything that is in balance with an equation: equations, and columns
    /// that are held by a bound. Takes no longer than what it finds is large.
    pub fn around(&self, row: usize) -> (Vec<usize>, Vec<usize>) {
        let point = self.point;
        let mut found = BTreeSet::from([row]);
        let mut limits = BTreeSet::new();
        let mut pending = vec![row];
        while let Some(row) = pending.pop() {
            let noise = if point.linear[row] { NOISE } else { BENT_NOISE };
            let noise = noise * point.pulls[row].abs();
            for &(column, own) in self.by_row[row].iter().filter(|(_, own)| *own > noise) {
                if point.held[column].is_some_and(|pull| pull.abs() >= SHARE * own) {
                    limits.insert(column);
                }
                for &(other, share) in &self.by_column[column] {
                    if share >= SHARE * own && found.insert(other) {
                        pending.push(other);
                    }
                }
            }
        }
        (found.into_iter().collect(), limits.into_iter().collect())
    }
}

/// Values, errors and the sum of the weighted squares.
struct Place {
    values: Vec<f64>,
    errors: Vec<f64>,
    sum: f64,
}

impl Least {
    /// `symbols` and `parameters` are the numbers of values that expressions
    /// may refer to. Returns `None` if there is nothing to solve.
    pub fn new(
        graph: &mut Graph,
        rows: &[ExprId],
        columns: Vec<Column>,
        hosts: &[HostFunction],
        (symbols, parameters): (usize, usize),
    ) -> Result<Option<Self>, Diagnostic> {
        let mut position = vec![usize::MAX; symbols];
        for (index, column) in columns.iter().enumerate() {
            position[column.symbol] = index;
        }
        let (mut slopes, mut places) = (Vec::new(), Vec::new());
        let mut linear = vec![true; rows.len()];
        for (row, &root) in rows.iter().enumerate() {
            for symbol in symbols_in(graph, root) {
                if position[symbol] == usize::MAX {
                    continue;
                }
                let atom = variable(graph, symbol);
                let slope = graph.differentiate(root, atom, hosts, DEFAULT_SIZE_LIMIT)?;
                if let Some(slope) = slope.expression {
                    let used = symbols_in(graph, slope);
                    linear[row] &= used.iter().all(|symbol| position[*symbol] == usize::MAX);
                    slopes.push(slope);
                    places.push((row, position[symbol]));
                }
            }
        }
        // The matrix is [pull, J'; J, -weights].
        let (width, count) = (columns.len(), rows.len());
        let mut lists: Vec<Vec<(usize, Entry)>> = Vec::new();
        lists.extend((0..width).map(|k| vec![(k, Entry::Column(k))]));
        lists.extend((0..count).map(|k| vec![(width + k, Entry::Row(k))]));
        for (index, &(row, column)) in places.iter().enumerate() {
            lists[column].push((width + row, Entry::Slope(index)));
            lists[width + row].push((column, Entry::Slope(index)));
        }
        let shape: Vec<Vec<usize>> =
            lists.iter().map(|list| list.iter().map(|(row, _)| *row).collect()).collect();
        let Ok(solver) = solver(Pattern::new(&shape)) else { return Ok(None) };
        Ok(Some(Self {
            columns,
            rows: Tape::new(graph, rows, symbols, parameters, &[]),
            count,
            slopes: Tape::new(graph, &slopes, symbols, parameters, &[]),
            places,
            entries: lists.into_iter().flatten().map(|(_, entry)| entry).collect(),
            solver,
            linear,
        }))
    }

    fn place(
        &self,
        context: &Context,
        values: Vec<f64>,
        factors: &[f64],
        slack: &[f64],
    ) -> Option<Place> {
        let mut errors = context.run(&self.rows, &values);
        errors.iter_mut().zip(factors).for_each(|(error, factor)| *error *= factor);
        let sum: f64 = errors.iter().zip(slack).map(|(error, slack)| error * error / slack).sum();
        sum.is_finite().then_some(Place { values, errors, sum })
    }

    /// The slopes in typical sizes, each times the factor of its row.
    fn slopes(&self, context: &Context, values: &[f64], factors: &[f64]) -> Vec<f64> {
        let raw = context.run(&self.slopes, values).into_iter().zip(&self.places);
        raw.map(|(slope, &(row, column))| slope * self.columns[column].size * factors[row])
            .collect()
    }

    /// Brings the largest slope of each row to one.
    fn factors(&self, context: &Context, values: &[f64]) -> Vec<f64> {
        let mut factors = vec![0.0_f64; self.count];
        let slopes = self.slopes(context, values, &vec![1.0; self.count]);
        for (slope, &(row, _)) in slopes.iter().zip(&self.places) {
            if slope.is_finite() {
                factors[row] = factors[row].max(slope.abs());
            }
        }
        let inverse = |factor: f64| if factor > 1e-100 { factor.recip() } else { 1.0 };
        factors.into_iter().map(inverse).collect()
    }

    /// How the sum of squares grows with each column.
    fn growth(&self, slopes: &[f64], pulls: &[f64]) -> Vec<f64> {
        let mut growth = vec![0.0; self.columns.len()];
        for (slope, &(row, column)) in slopes.iter().zip(&self.places) {
            growth[column] += slope * pulls[row];
        }
        growth
    }

    /// Whether each column is at a bound and pushed against it.
    fn held(&self, values: &[f64], growth: &[f64]) -> Vec<bool> {
        let own = self.columns.iter().zip(growth);
        own.map(|(column, growth)| {
            let (lower, upper) = column.bounds;
            // A step can end just before a bound because of rounding.
            let near = 1e-9 * column.size;
            let value = values[column.symbol];
            value <= lower + near && *growth > 0.0 || value >= upper - near && *growth < 0.0
        })
        .collect()
    }

    /// Steps and pulls, if a step is held back by `damping`.
    fn step(
        &mut self,
        slopes: &[f64],
        place: &Place,
        slack: &[f64],
        held: &[bool],
        damping: f64,
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        let entry = |entry: &Entry| match *entry {
            Entry::Column(column) if held[column] => 1e20,
            Entry::Column(_) => damping,
            Entry::Slope(index) => slopes[index],
            Entry::Row(row) => -slack[row],
        };
        let matrix: Vec<f64> = self.entries.iter().map(entry).collect();
        self.solver.factor(&matrix).ok()?;
        let mut right = vec![0.0; self.columns.len()];
        right.extend(place.errors.iter().map(|error| -error));
        self.solver.solve(&mut right);
        if !right.iter().all(|value| value.is_finite()) {
            return None;
        }
        let pulls = right.split_off(self.columns.len());
        Some((right, pulls))
    }

    /// Finds the closest point from `values` on, again if the slopes turn out
    /// to be so different there that an error only seemed to be small.
    pub fn solve(&mut self, context: &Context, values: Vec<f64>, slack: &[f64]) -> Option<Closest> {
        let mut closest = self.solve_once(context, values, slack)?;
        for _ in 0..5 {
            let seems = closest.errors.iter().all(|error| error.abs() <= EXACT);
            if !seems || closest.holds(self.count) {
                break;
            }
            closest = self.solve_once(context, closest.values, slack)?;
        }
        Some(closest)
    }

    /// Finds the closest point from `values` on. `slack` says how much each
    /// equation may give way in relation to others. Returns `None` if the
    /// equations have no value at the beginning.
    fn solve_once(
        &mut self,
        context: &Context,
        values: Vec<f64>,
        slack: &[f64],
    ) -> Option<Closest> {
        let factors = self.factors(context, &values);
        let mut place = self.place(context, values, &factors, slack)?;
        let mut damping = 1e-2;
        for _ in 0..ITERATIONS {
            let slopes = self.slopes(context, &place.values, &factors);
            if !slopes.iter().all(|slope| slope.is_finite()) {
                break;
            }
            let pulls: Vec<f64> = place.errors.iter().zip(slack).map(|(e, s)| e / s).collect();
            let held = self.held(&place.values, &self.growth(&slopes, &pulls));
            let mut next = None;
            while damping < 1e12 {
                if let Some((step, _)) = self.step(&slopes, &place, slack, &held, damping) {
                    let mut moved = place.values.clone();
                    for (column, step) in self.columns.iter().zip(&step) {
                        let value = moved[column.symbol] + step * column.size;
                        moved[column.symbol] = value.max(column.bounds.0).min(column.bounds.1);
                    }
                    let size = step.iter().fold(0.0_f64, |most, step| most.max(step.abs()));
                    match self.place(context, moved, &factors, slack) {
                        Some(better) if better.sum < place.sum => {
                            next = Some((better, size));
                            break;
                        }
                        // Rounding hides any further progress.
                        _ if size < 1e-13 => break,
                        _ => {}
                    }
                }
                damping *= 8.0;
            }
            let Some((better, size)) = next else { break };
            place = better;
            damping = (damping / 10.0).max(1e-14);
            if place.sum == 0.0 || size < 1e-13 {
                break;
            }
        }
        Some(self.describe(context, place, &factors, slack))
    }

    fn describe(
        &mut self,
        context: &Context,
        place: Place,
        factors: &[f64],
        slack: &[f64],
    ) -> Closest {
        let slopes = self.slopes(context, &place.values, factors);
        let mut pulls: Vec<f64> = place.errors.iter().zip(slack).map(|(e, s)| e / s).collect();
        let held = self.held(&place.values, &self.growth(&slopes, &pulls));
        // Rounding spoils the small errors of equations that hardly give way,
        // but not the solution for their pulls.
        if slack.iter().any(|slack| *slack < 1.0)
            && slopes.iter().all(|slope| slope.is_finite())
            && let Some((step, exact)) = self.step(&slopes, &place, slack, &held, 1e-12)
            && step.iter().all(|step| step.abs() < 1e-3)
        {
            pulls = exact;
        }
        let growth = self.growth(&slopes, &pulls);
        let here = self.factors(context, &place.values);
        let raw = place.errors.iter().zip(factors).map(|(error, factor)| error / factor);
        let distances = raw.zip(here).map(|(error, factor)| error * factor).collect();
        let places = self.places.iter().zip(slopes);
        Closest {
            values: place.values,
            errors: place.errors,
            distances,
            linear: self.linear.clone(),
            pulls,
            slopes: places.map(|(&(row, column), slope)| (row, column, slope)).collect(),
            held: held.iter().zip(growth).map(|(held, pull)| held.then_some(pull)).collect(),
        }
    }
}
