//! Nonlinear equations with wishes: values that satisfy equations exactly and
//! come as close as possible to wanted ones.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use rustscape_compile::native::{Acceleration, Accelerator};
use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, HostFunction, Op, Shape, VariableId,
};

use crate::crew::Crew;
use crate::diagnose::largest;
use crate::limit::{LIMITED, Limits};
use crate::linear::{LinearSolver, Pattern, solver};
use crate::plan::Context;
use crate::tape::Tape;

/// Weight of the multipliers that keeps repeated equations solvable. Its
/// influence disappears as the iteration converges.
const SLACK: f64 = 1e-10;

/// A solution is accepted once steps and errors are this small relative to
/// typical sizes.
const TOLERANCE: f64 = 1e-9;

const ITERATIONS: usize = 60;

/// How much a typical change of a rate must at least matter to one of its
/// equations where these are stiff. Otherwise the slack hides it, and it moves
/// only little by little.
const NOTICED: f64 = 1e-1;

/// A wish for one unknown.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Goal {
    pub value: f64,
    /// How much it matters. Zero for none.
    pub weight: f64,
}

/// Where an entry of the matrix comes from.
#[derive(Debug, Clone, Copy)]
enum Entry {
    Weight(usize),
    Slope(usize),
    Slack,
}

/// The iteration did not converge. Holds the positions of the equations with
/// the largest errors.
#[derive(Debug, Clone)]
pub(crate) struct Stuck(pub Vec<usize>);

/// Equations in some symbols, all others being given.
pub(crate) struct Constrained {
    /// The symbols to solve for.
    columns: Vec<usize>,
    /// Typical size of each.
    sizes: Vec<f64>,
    residual: Tape,
    slopes: Tape,
    /// Row and column of each slope.
    places: Vec<(usize, usize)>,
    entries: Vec<Entry>,
    solver: Option<Box<dyn LinearSolver>>,
    rows: usize,
    /// How far a step may go, if the model has a say in it.
    pub limits: Option<Limits>,
    /// Columns whose typical size is only a guess, because they are rates of
    /// change. In a stiff model they can be larger by many orders of magnitude.
    pub rates: Vec<usize>,
    /// The same with second derivatives, whose typical size follows from the
    /// slopes, while [`Constrained::stiffen`] is on.
    pub all_rates: Vec<usize>,
    /// Whether the closest solution may lie at a kink, as in a start. The states
    /// within a run are close to theirs, and there steps that jump to and fro say
    /// that the constraints are about to depend on each other.
    pub kinks: bool,
    stiff: bool,
    /// Weight of the multipliers in Newton steps.
    slack: f64,
    /// Whether the equations surely do not repeat each other.
    sharp: bool,
}

/// How to weigh a step.
enum Pace<'a> {
    /// Newton steps towards the solution closest to the goals.
    Newton(&'a [Goal]),
    /// Short steps that follow the slope of the error, for a pseudo time step.
    Flow(f64),
}

/// Shortens steps that jump to and fro over a kink. Where the equations hold
/// already, a step only comes closer to the goals. If the closest solution lies
/// where a device changes from one line to another, the steps from both sides
/// lead across it, and only shorter ones reach it.
struct Calm {
    part: f64,
    last: Vec<f64>,
}

impl Default for Calm {
    fn default() -> Self {
        Self { part: 1.0, last: Vec::new() }
    }
}

impl Calm {
    /// How much of a step to take.
    fn part(&mut self, step: &[f64], hold: bool) -> f64 {
        if !hold {
            *self = Self::default();
            return 1.0;
        }
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        // Steps that get shorter by themselves are left alone.
        let back = dot(step, &self.last) < 0.0;
        if back && dot(step, step) > dot(&self.last, &self.last) / 16.0 {
            self.part /= 2.0;
        }
        self.last = step.to_vec();
        self.part
    }
}

impl Constrained {
    /// `symbols` and `parameters` are the numbers of values that expressions
    /// may refer to.
    pub fn new(
        graph: &mut Graph,
        residuals: &[ExprId],
        unknowns: Vec<(usize, f64)>,
        hosts: &[HostFunction],
        (symbols, parameters): (usize, usize),
        fixed: &[ExprId],
    ) -> Result<Self, Diagnostic> {
        let (columns, sizes): (Vec<usize>, Vec<f64>) = unknowns.into_iter().unzip();
        let mut position = vec![usize::MAX; symbols];
        for (column, symbol) in columns.iter().enumerate() {
            position[*symbol] = column;
        }
        let mut wanted = Vec::new();
        for (row, &residual) in residuals.iter().enumerate() {
            let terms = terms_with_symbols(graph, residual).into_iter();
            wanted.extend(terms.map(|(symbol, term)| (row, position[symbol], symbol, term)));
        }
        wanted.retain(|(_, column, ..)| *column != usize::MAX);
        // Residuals can share large parts, whose derivatives by one variable are the
        // same for all of them.
        let mut found: Vec<Option<ExprId>> = vec![None; wanted.len()];
        let mut order: Vec<usize> = (0..wanted.len()).collect();
        order.sort_by_key(|k| wanted[*k].1);
        let mut known = HashMap::new();
        for (n, &k) in order.iter().enumerate() {
            let (_, column, symbol, term) = wanted[k];
            if n > 0 && wanted[order[n - 1]].1 != column {
                known.clear();
            }
            let atom = variable(graph, symbol);
            let slope =
                graph.differentiate_again(term, atom, hosts, DEFAULT_SIZE_LIMIT, &mut known)?;
            found[k] = slope.expression;
        }
        let given = wanted.iter().zip(&found);
        let given =
            given.filter_map(|((row, column, ..), slope)| Some(((*row, *column), (*slope)?)));
        let (places, slopes): (Vec<(usize, usize)>, Vec<ExprId>) = given.unzip();
        // The matrix is [W, J'; J, -slack].
        let (count, rows) = (columns.len(), residuals.len());
        let mut lists: Vec<Vec<(usize, Entry)>> = Vec::new();
        lists.extend((0..count).map(|k| vec![(k, Entry::Weight(k))]));
        lists.extend((0..rows).map(|k| vec![(count + k, Entry::Slack)]));
        for (index, &(row, column)) in places.iter().enumerate() {
            lists[column].push((count + row, Entry::Slope(index)));
            lists[count + row].push((column, Entry::Slope(index)));
        }
        let shape: Vec<Vec<usize>> =
            lists.iter().map(|list| list.iter().map(|(row, _)| *row).collect()).collect();
        Ok(Self {
            columns,
            sizes,
            residual: Tape::new(graph, residuals, symbols, parameters, fixed),
            slopes: Tape::new(graph, &slopes, symbols, parameters, fixed),
            places,
            entries: lists.into_iter().flatten().map(|(_, entry)| entry).collect(),
            // The diagonal is always present, so the pattern is regular.
            solver: solver(Pattern::new(&shape)).ok(),
            rows,
            limits: None,
            rates: Vec::new(),
            all_rates: Vec::new(),
            kinks: false,
            stiff: false,
            slack: SLACK,
            sharp: false,
        })
    }

    /// Sets how much Newton steps may miss an equation to stay possible where
    /// equations repeat each other. Equations that surely do not can have much
    /// less, and then unknowns count that hardly matter to them. So may the
    /// errors of others grow for a while, if that brings the unknowns closer.
    pub fn sharpen(&mut self, sharp: bool) {
        self.slack = if sharp { 1e-4 * SLACK } else { SLACK };
        self.sharp = sharp;
    }

    /// Sets whether rates matter that typical slopes would hide, such as the
    /// accelerations of light masses between stiff springs. This is sharp too,
    /// with hardly any slack: a heavy load on a thin wire would still hide them.
    pub fn stiffen(&mut self, stiff: bool) {
        self.stiff = stiff;
        self.sharpen(stiff);
        if stiff {
            self.slack = 1e-8 * SLACK;
        }
        std::mem::swap(&mut self.rates, &mut self.all_rates);
    }

    /// The number of equations.
    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Whether second derivatives are among the unknowns, as in mechanisms.
    pub fn is_mechanical(&self) -> bool {
        self.all_rates.len() > self.rates.len()
    }

    /// Whether a part of a step led to a place from where much less is left to go.
    /// That does not depend on how equations are weighed against each other: a
    /// voltage that only a tiny current determines can also control a large one,
    /// whose curvature would otherwise allow nothing but tiny parts.
    fn is_closer(&mut self, factors: &[f64], step: &[f64], part: f64, after: &[f64]) -> bool {
        let most = |step: &[f64]| step.iter().fold(0.0_f64, |most, own| most.max(own.abs()));
        let left = if self.sharp { self.step_for(factors, after) } else { None };
        left.is_some_and(|left| most(&left) <= (1.0 - part / 2.0) * most(step))
    }

    /// Runs equations and slopes as native code where possible.
    pub fn accelerate(&mut self, accelerator: &dyn Accelerator, account: &mut Acceleration) {
        self.residual.accelerate(accelerator, account);
        self.slopes.accelerate(accelerator, account);
    }

    /// Lets a crew compute equations and slopes.
    pub fn share(&mut self, crew: &Arc<Crew>) {
        self.residual.share(crew);
        self.slopes.share(crew);
    }

    fn errors(&self, context: &Context, values: &[f64], shift: &[f64]) -> Option<Vec<f64>> {
        let mut errors = context.run(&self.residual, values);
        errors.iter_mut().zip(shift).for_each(|(error, shift)| *error -= shift);
        errors.iter().all(|error| error.is_finite()).then_some(errors)
    }

    /// One iteration: computes steps for all unknowns in typical sizes, and
    /// the factor for each equation. Returns `None` if that is impossible.
    fn direction(
        &mut self,
        context: &Context,
        values: &[f64],
        errors: &[f64],
        multipliers: &mut Vec<f64>,
        pace: &Pace,
    ) -> Option<(Vec<f64>, Vec<f64>)> {
        let mut slopes = context.run(&self.slopes, values);
        let mut factors = vec![0.0_f64; self.rows];
        for (slope, &(row, column)) in slopes.iter_mut().zip(&self.places) {
            *slope *= self.sizes[column];
            factors[row] = factors[row].max(slope.abs());
        }
        for factor in &mut factors {
            *factor = if *factor > 0.0 { factor.recip() } else { 1.0 };
        }
        if self.stiff {
            self.notice_rates(&mut slopes, &factors);
        }
        let slack = if let Pace::Flow(slack) = pace { *slack } else { self.slack };
        let matrix: Vec<f64> = self
            .entries
            .iter()
            .map(|entry| match *entry {
                Entry::Weight(column) => match pace {
                    Pace::Newton(goals) => goals[column].weight,
                    Pace::Flow(_) => 1.0,
                },
                Entry::Slope(index) => slopes[index] * factors[self.places[index].0],
                Entry::Slack => -slack,
            })
            .collect();
        let mut right: Vec<f64> = match pace {
            Pace::Newton(goals) => goals
                .iter()
                .zip(self.columns.iter().zip(&self.sizes))
                .map(|(goal, (symbol, size))| goal.weight * (goal.value - values[*symbol]) / size)
                .collect(),
            Pace::Flow(_) => vec![0.0; self.columns.len()],
        };
        let old = if let Pace::Flow(_) = pace { None } else { Some(&*multipliers) };
        right
            .extend((0..self.rows).map(|row| {
                -errors[row] * factors[row] - old.map_or(0.0, |list| list[row] * slack)
            }));
        let solver = self.solver.as_mut()?;
        solver.factor(&matrix).ok()?;
        solver.solve(&mut right);
        if !right.iter().all(|value| value.is_finite()) {
            return None;
        }
        *multipliers = right.split_off(self.columns.len());
        Some((right, factors))
    }

    /// Makes the typical size of a rate larger where one of that size matters to
    /// none of its equations.
    fn notice_rates(&mut self, slopes: &mut [f64], factors: &[f64]) {
        let mut most = vec![0.0_f64; self.columns.len()];
        for (slope, &(row, column)) in slopes.iter().zip(&self.places) {
            most[column] = most[column].max((slope * factors[row]).abs());
        }
        let mut growth = vec![1.0; self.columns.len()];
        for &column in self.rates.iter().filter(|column| most[**column] > 0.0) {
            let needed = NOTICED / most[column];
            if needed > 1.0 && needed.is_finite() {
                growth[column] = needed;
                self.sizes[column] *= needed;
            }
        }
        for (slope, (_, column)) in slopes.iter_mut().zip(&self.places) {
            *slope *= growth[*column];
        }
    }

    fn moved(&self, values: &[f64], step: &[f64], part: f64, bounds: &[(f64, f64)]) -> Vec<f64> {
        let mut moved = values.to_vec();
        for (index, symbol) in self.columns.iter().enumerate() {
            let value = values[*symbol] + part * step[index] * self.sizes[index];
            let (lower, upper) = bounds[index];
            moved[*symbol] = value.max(lower).min(upper);
        }
        moved
    }

    /// Largest value in typical sizes, at least one.
    fn extent(&self, values: &[f64]) -> f64 {
        let sizes = self.columns.iter().zip(&self.sizes);
        sizes.fold(1.0, |most, (symbol, size)| most.max((values[*symbol] / size).abs()))
    }

    /// Improves `values` until the equations hold. `shift` is subtracted from
    /// the residuals. Rates of change are measured by their own size, or a fast
    /// one would excuse errors everywhere else.
    pub fn solve(
        &mut self,
        context: &Context,
        values: &mut Vec<f64>,
        goals: &[Goal],
        bounds: &[(f64, f64)],
        shift: &[f64],
    ) -> Result<(), Stuck> {
        let sizes = self.sizes.clone();
        let result = self.iterate(&sizes, context, values, goals, bounds, shift);
        self.sizes = sizes;
        result
    }

    fn iterate(
        &mut self,
        typical: &[f64],
        context: &Context,
        values: &mut Vec<f64>,
        goals: &[Goal],
        bounds: &[(f64, f64)],
        shift: &[f64],
    ) -> Result<(), Stuck> {
        if self.columns.is_empty() && self.rows == 0 {
            return Ok(());
        }
        let mut multipliers = vec![0.0; self.rows];
        let mut errors = self.errors(context, values, shift).ok_or(Stuck(Vec::new()))?;
        let (mut iterations, mut limited) = (0, 0);
        let mut calm = Calm::default();
        let mut weighed = goals.to_vec();
        while iterations < ITERATIONS && limited < LIMITED {
            for &column in &self.rates {
                let size = typical[column].max(values[self.columns[column]].abs());
                self.sizes[column] = size;
                // A miss counts by the size of the goal too. A rate from before an
                // event that is now zero would otherwise pull harder than wishes that
                // matter more, and less again as soon as it has moved the rate.
                let part = size / size.max(goals[column].value.abs());
                weighed[column].weight = goals[column].weight * part * part;
            }
            let pace = Pace::Newton(&weighed);
            let Some((step, factors)) =
                self.direction(context, values, &errors, &mut multipliers, &pace)
            else {
                return Err(Stuck(largest(errors.iter().copied())));
            };
            let size = |errors: &[f64]| {
                let squares = errors.iter().zip(&factors).map(|(e, f)| (e * f).powi(2));
                squares.sum::<f64>().sqrt()
            };
            let limit = TOLERANCE * self.extent(values);
            let before = size(&errors);
            let mut part = self.limits.as_ref().map_or(1.0, |limits| {
                limits.part(context, values, &self.moved(values, &step, 1.0, bounds))
            });
            part = part.min(calm.part(&step, self.kinks && before <= limit));
            // Shortened iterations are counted apart.
            if part < 1.0 {
                limited += 1;
            } else {
                iterations += 1;
            }
            let (moved, after) = loop {
                let moved = self.moved(values, &step, part, bounds);
                if let Some(after) = self.errors(context, &moved, shift)
                    && (size(&after) <= (1.0 - 1e-4 * part) * before
                        || size(&after) <= limit
                        || self.is_closer(&factors, &step, part, &after))
                {
                    break (moved, after);
                }
                part /= 2.0;
                if part < 1e-6 {
                    let scaled = errors.iter().zip(&factors).map(|(e, f)| e * f);
                    return Err(Stuck(largest(scaled)));
                }
            };
            // At a kink the steps stay long, but the moves vanish.
            let share = if part == 1.0 || part == calm.part { part } else { f64::INFINITY };
            let done = size(&after) <= limit
                && step.iter().all(|step| (share * step).abs() <= limit.max(TOLERANCE));
            *values = moved;
            errors = after;
            if done {
                return Ok(());
            }
        }
        Err(Stuck(largest(errors)))
    }

    /// Factors the matrix with a tiny pull towards the current values, which
    /// keeps it regular where the equations alone do not determine a step.
    /// Returns the factor of each equation.
    fn factor_slopes(&mut self, context: &Context, values: &[f64]) -> Option<Vec<f64>> {
        let mut slopes = context.run(&self.slopes, values);
        let mut factors = vec![0.0_f64; self.rows];
        for (slope, &(row, column)) in slopes.iter_mut().zip(&self.places) {
            *slope *= self.sizes[column];
            factors[row] = factors[row].max(slope.abs());
        }
        for factor in &mut factors {
            *factor = if *factor > 0.0 { factor.recip() } else { 1.0 };
        }
        let entry = |entry: &Entry| match *entry {
            Entry::Weight(_) => 1e-9,
            Entry::Slope(index) => slopes[index] * factors[self.places[index].0],
            Entry::Slack => -SLACK,
        };
        let matrix: Vec<f64> = self.entries.iter().map(entry).collect();
        self.solver.as_mut()?.factor(&matrix).ok()?;
        Some(factors)
    }

    /// The step in typical sizes that changes the residuals by `change`.
    fn step_for(&mut self, factors: &[f64], change: &[f64]) -> Option<Vec<f64>> {
        let mut right = vec![0.0; self.columns.len()];
        right.extend(change.iter().zip(factors).map(|(change, factor)| change * factor));
        self.solver.as_mut()?.solve(&mut right);
        right.truncate(self.columns.len());
        right.iter().all(|value| value.is_finite()).then_some(right)
    }

    /// Follows the path of solutions while the equations change gradually from
    /// ones that `values` satisfies into the real ones. The path may turn back
    /// on the way, as it does for circuits with several stable states.
    pub fn follow(
        &mut self,
        context: &Context,
        values: &mut Vec<f64>,
        goals: &[Goal],
        bounds: &[(f64, f64)],
    ) -> Result<(), Stuck> {
        let none = vec![0.0; self.rows];
        // Along the path the residuals are the first ones times `1 - part`.
        let first = self.errors(context, values, &none).ok_or(Stuck(Vec::new()))?;
        let failed = || Stuck(largest(first.iter().copied()));
        let whole = vec![(f64::NEG_INFINITY, f64::INFINITY); self.columns.len()];
        let away: Vec<f64> = first.iter().map(|error| -error).collect();
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
        let (mut place, mut part) = (values.clone(), 0.0_f64);
        // Direction of the path: unknowns, then the part.
        let mut heading: (Vec<f64>, f64) = (vec![0.0; self.columns.len()], 1.0);
        let mut length = 0.1;
        for _ in 0..2000 {
            let factors = self.factor_slopes(context, &place).ok_or_else(failed)?;
            let slope = self.step_for(&factors, &away).ok_or_else(failed)?;
            let norm = (dot(&slope, &slope) + 1.0).sqrt();
            let along = dot(&slope, &heading.0) + heading.1;
            let scale = if along < 0.0 { -norm.recip() } else { norm.recip() };
            heading = (slope.iter().map(|s| s * scale).collect(), scale);

            // Go ahead, then return to the path at a right angle.
            let mut trial = self.moved(&place, &heading.0, length, &whole);
            let mut trial_part = part + length * heading.1;
            let mut close = false;
            for _ in 0..8 {
                let shift: Vec<f64> = first.iter().map(|e| e * (1.0 - trial_part)).collect();
                let Some(errors) = self.errors(context, &trial, &shift) else { break };
                let Some(factors) = self.factor_slopes(context, &trial) else { break };
                let back: Vec<f64> = errors.iter().map(|error| -error).collect();
                let Some(a) = self.step_for(&factors, &back) else { break };
                let Some(b) = self.step_for(&factors, &away) else { break };
                let change = -dot(&heading.0, &a) / (heading.1 + dot(&heading.0, &b));
                let step: Vec<f64> = a.iter().zip(&b).map(|(a, b)| a + b * change).collect();
                if !change.is_finite() {
                    break;
                }
                trial = self.moved(&trial, &step, 1.0, &whole);
                trial_part += change;
                let size = dot(&step, &step).sqrt().max(change.abs());
                if size <= 1e-6 * self.extent(&trial) {
                    close = true;
                    break;
                }
            }
            let far = {
                let moves = self.columns.iter().zip(&self.sizes);
                let sum: f64 = moves.map(|(s, z)| ((trial[*s] - place[*s]) / z).powi(2)).sum();
                sum.sqrt() > 2.0 * length
            };
            if !close || far {
                length /= 4.0;
                if length < 1e-9 {
                    return Err(failed());
                }
                continue;
            }
            if trial_part >= 1.0 {
                let mut end = trial;
                if self.solve(context, &mut end, goals, bounds, &none).is_ok() {
                    *values = end;
                    return Ok(());
                }
                length /= 4.0;
                if length < 1e-9 {
                    return Err(failed());
                }
                continue;
            }
            (place, part) = (trial, trial_part);
            length *= 2.0;
        }
        Err(failed())
    }

    /// Lets the values flow downhill along the slope of the error in pseudo
    /// time, with ever longer steps, and finishes with Newton steps.
    pub fn flow(
        &mut self,
        context: &Context,
        values: &mut Vec<f64>,
        goals: &[Goal],
        bounds: &[(f64, f64)],
    ) -> Result<(), Stuck> {
        let shift = vec![0.0; self.rows];
        let mut errors = self.errors(context, values, &shift).ok_or(Stuck(Vec::new()))?;
        let mut slack = 1.0;
        for _ in 0..400 {
            let mut multipliers = Vec::new();
            let pace = Pace::Flow(slack);
            let Some((step, factors)) =
                self.direction(context, values, &errors, &mut multipliers, &pace)
            else {
                break;
            };
            let size = |errors: &[f64]| {
                errors.iter().zip(&factors).map(|(e, f)| (e * f).powi(2)).sum::<f64>()
            };
            let moved = self.moved(values, &step, 1.0, bounds);
            match self.errors(context, &moved, &shift) {
                Some(after) if size(&after) < size(&errors) => {
                    let little = size(&after) < 1e-12 * self.extent(&moved).powi(2);
                    *values = moved;
                    errors = after;
                    slack = (slack / 3.0).max(1e-12);
                    if little {
                        break;
                    }
                }
                _ => slack *= 4.0,
            }
            if slack > 1e12 {
                break;
            }
        }
        self.solve(context, values, goals, bounds, &shift)
    }
}

pub(crate) fn variable(graph: &mut Graph, symbol: usize) -> ExprId {
    let id = u32::try_from(symbol).expect("fewer than 2^32 symbols");
    graph.variable(VariableId::from_index(id), Shape::SCALAR)
}

/// The symbols in an expression, sorted.
pub(crate) fn symbols_in(graph: &Graph, root: ExprId) -> Vec<usize> {
    let mut found: Vec<usize> = graph
        .reachable(&[root])
        .into_iter()
        .filter_map(|id| match graph.op(id) {
            Op::Variable(id) => Some(id.index()),
            _ => None,
        })
        .collect();
    found.sort_unstable();
    found
}

/// Sums of fewer symbols than this are differentiated as a whole.
const LONG_SUM: usize = 16;

/// The symbols in an expression, sorted, each with the part of the expression
/// that has the same slope by it.
///
/// Where many parts of a network meet, one equation is a sum of as many flows. To
/// go through all of it for each symbol would take a time that grows with the
/// square of the network, although most symbols are in only one of its terms.
pub(crate) fn terms_with_symbols(graph: &Graph, root: ExprId) -> Vec<(usize, ExprId)> {
    let symbols = symbols_in(graph, root);
    if symbols.len() < LONG_SUM {
        return symbols.into_iter().map(|symbol| (symbol, root)).collect();
    }
    let mut owner: BTreeMap<usize, ExprId> = BTreeMap::new();
    let mut pending = vec![root];
    let mut seen = HashSet::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            // Several sums share this one. To follow it each time could take for ever.
            owner.extend(symbols_in(graph, id).into_iter().map(|symbol| (symbol, root)));
            continue;
        }
        if let Op::Binary(BinaryOp::Add, a, b) = graph.op(id) {
            pending.extend([*a, *b]);
            continue;
        }
        for symbol in symbols_in(graph, id) {
            // Symbols of several terms need the whole.
            owner.entry(symbol).and_modify(|own| *own = root).or_insert(id);
        }
    }
    owner.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use rustscape_ir::UnaryOp;

    use super::*;

    const CONTEXT: Context = Context { time: 0.0, parameters: &[], fixed: &[], host: None };

    fn build(graph: &mut Graph, rows: &[ExprId], count: usize) -> Constrained {
        let columns = (0..count).map(|k| (k, 1.0)).collect();
        Constrained::new(graph, rows, columns, &[], (count, 0), &[]).unwrap()
    }

    /// Undamped Newton steps for one unknown.
    fn plain(f: impl Fn(f64) -> (f64, f64), mut x: f64) -> bool {
        for _ in 0..200 {
            let (value, slope) = f(x);
            x -= value / slope;
        }
        f(x).0.abs() < 1e-9
    }

    #[test]
    fn a_folded_path_is_followed() {
        // x^3 - 2x + 2 has its only root at -1.7693 behind a minimum of its size.
        let mut graph = Graph::default();
        let x = variable(&mut graph, 0);
        let (two, three) = (graph.constant(2.0), graph.constant(3.0));
        let cube = graph.binary(BinaryOp::Power, x, three);
        let line = graph.binary(BinaryOp::Multiply, two, x);
        let sum = graph.binary(BinaryOp::Subtract, cube, line);
        let row = graph.binary(BinaryOp::Add, sum, two);
        let mut equations = build(&mut graph, &[row], 1);
        let (goals, bounds) = ([Goal { value: 1.0, weight: 1e-9 }], [(-1e9, 1e9)]);
        assert!(!plain(|x| (x.powi(3) - 2.0 * x + 2.0, 3.0 * x * x - 2.0), 1.0));
        assert!(equations.solve(&CONTEXT, &mut vec![1.0], &goals, &bounds, &[0.0]).is_err());
        let mut values = vec![1.0];
        equations.follow(&CONTEXT, &mut values, &goals, &bounds).unwrap();
        assert!((values[0] + 1.769_292_354_238_631).abs() < 1e-9, "{values:?}");
    }

    #[test]
    fn sums_that_share_sums_are_followed_once() {
        // Each sum adds the two before it, so that there are more ways through them
        // than anybody could follow.
        let mut graph = Graph::default();
        let symbols: Vec<ExprId> = (0..30).map(|k| variable(&mut graph, k)).collect();
        let sum = |graph: &mut Graph, list: &[ExprId]| {
            list.iter().copied().reduce(|a, b| graph.binary(BinaryOp::Add, a, b)).unwrap()
        };
        let (mut before, mut last) = (sum(&mut graph, &symbols[..18]), symbols[18]);
        for _ in 0..90 {
            let next = graph.binary(BinaryOp::Add, before, last);
            (before, last) = (last, next);
        }
        let square = graph.binary(BinaryOp::Multiply, symbols[20], symbols[20]);
        let root = graph.binary(BinaryOp::Add, last, square);
        let found = terms_with_symbols(&graph, root);
        let whole = |k: &usize| *k <= 18;
        let expected: Vec<_> = (0..19).chain([20]).map(|k| (k, whole(&k))).collect();
        let found: Vec<_> = found.iter().map(|(k, term)| (*k, *term == root)).collect();
        assert_eq!(found, expected);
    }

    #[test]
    fn pseudo_time_reaches_a_saturated_solution() {
        // 10 atan(x - 8) = 0: the step at the start is far too long.
        let mut graph = Graph::default();
        let x = variable(&mut graph, 0);
        let (ten, eight) = (graph.constant(10.0), graph.constant(8.0));
        let inner = graph.binary(BinaryOp::Subtract, x, eight);
        let bent = graph.unary(UnaryOp::Atan, inner);
        let row = graph.binary(BinaryOp::Multiply, ten, bent);
        let mut equations = build(&mut graph, &[row], 1);
        let slope = |x: f64| (10.0 * (x - 8.0).atan(), 10.0 / (1.0 + (x - 8.0).powi(2)));
        assert!(!plain(slope, 0.0));
        let mut values = vec![0.0];
        let (goals, bounds) = ([Goal { value: 0.0, weight: 1e-9 }], [(-1e9, 1e9)]);
        equations.flow(&CONTEXT, &mut values, &goals, &bounds).unwrap();
        assert!((values[0] - 8.0).abs() < 1e-9, "{values:?}");
    }
}
