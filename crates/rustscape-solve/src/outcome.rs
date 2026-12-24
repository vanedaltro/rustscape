//! Variables that a start needs only at its end.
//!
//! A model can have many variables that are calculated from others and that
//! nothing depends on, such as the gain of a transistor. As unknowns of the
//! start they would do harm: one that jumps with a condition, or one that grows
//! without bounds near rest, makes the search refuse good steps. Taking them
//! out leaves smaller equations with the same solutions.

use std::collections::HashMap;

use rustscape_ir::{DEFAULT_SIZE_LIMIT, ExprId, HostFunction, Op, Priority};

use crate::constrained::{symbols_in, variable};
use crate::plan::Context;
use crate::start::Problem;
use crate::tape::Tape;

/// Something calculated from the solution.
struct Outcome {
    symbol: usize,
    row: ExprId,
    /// The slope of the row, which is constant.
    slope: f64,
}

/// Variables that were taken out, those that depend on others first.
pub(crate) struct Outcomes(Vec<Vec<Outcome>>);

impl Outcomes {
    /// Takes variables out of a problem that occur in one equation only, and
    /// there with a constant slope. `own` is the number of symbols of the model;
    /// unknowns beyond those carry wishes and bounds, and stay.
    pub fn take(problem: &mut Problem, hosts: &[HostFunction], own: usize) -> Self {
        let symbols: Vec<Vec<usize>> =
            problem.rows.iter().map(|row| symbols_in(&problem.graph, *row)).collect();
        // The rows that use a symbol. What decides about steps counts as well.
        let mut uses: HashMap<usize, Vec<usize>> = HashMap::new();
        for root in problem.conditions.iter().chain(&problem.limits) {
            for symbol in symbols_in(&problem.graph, *root) {
                uses.entry(symbol).or_default().push(usize::MAX);
            }
        }
        for (row, list) in symbols.iter().enumerate() {
            for symbol in list {
                uses.entry(*symbol).or_default().push(row);
            }
        }
        let resting: Vec<usize> = problem.trimmed.resting.iter().map(|(row, _)| *row).collect();
        let mut free: Vec<usize> = Vec::new();
        for (index, &(symbol, _)) in problem.columns.iter().enumerate() {
            let wished = matches!(problem.wishes[index], Some((_, Priority::High | Priority::Low)));
            if symbol < own && !wished && problem.bounds[index] == whole() {
                free.push(symbol);
            }
        }
        let mut taken = vec![false; problem.rows.len()];
        let mut levels: Vec<Vec<Outcome>> = Vec::new();
        loop {
            let mut level = Vec::new();
            free.retain(|symbol| {
                let Some([row]) = uses.get(symbol).map(Vec::as_slice) else { return true };
                if *row == usize::MAX || taken[*row] || resting.contains(row) {
                    return true;
                }
                let atom = variable(&mut problem.graph, *symbol);
                let slope = problem.graph.differentiate(
                    problem.rows[*row],
                    atom,
                    hosts,
                    DEFAULT_SIZE_LIMIT,
                );
                let Some(slope) = slope.ok().and_then(|slope| slope.expression) else {
                    return true;
                };
                let Op::Constant(slope) = *problem.graph.op(slope) else { return true };
                let slope = f64::from_bits(slope);
                if slope == 0.0 || !slope.is_finite() {
                    return true;
                }
                taken[*row] = true;
                level.push((*row, Outcome { symbol: *symbol, row: problem.rows[*row], slope }));
                false
            });
            if level.is_empty() {
                break;
            }
            for (row, _) in &level {
                for symbol in &symbols[*row] {
                    uses.entry(*symbol).or_default().retain(|user| user != row);
                }
            }
            levels.push(level.into_iter().map(|(_, outcome)| outcome).collect());
        }
        remove(problem, &taken, &levels);
        Self(levels)
    }

    /// Calculates the variables from a solution of the remaining equations. A
    /// value that is no number is left as it was.
    pub fn calculate(&self, problem: &Problem, context: &Context, values: &mut [f64]) {
        for level in self.0.iter().rev() {
            let rows: Vec<ExprId> = level.iter().map(|outcome| outcome.row).collect();
            let counts = (values.len(), context.parameters.len());
            let tape = Tape::new(&problem.graph, &rows, counts.0, counts.1, &problem.conditions);
            for (outcome, error) in level.iter().zip(context.run(&tape, values)) {
                let value = values[outcome.symbol] - error / outcome.slope;
                if value.is_finite() {
                    values[outcome.symbol] = value;
                }
            }
        }
    }
}

fn whole() -> (f64, f64) {
    (f64::NEG_INFINITY, f64::INFINITY)
}

/// Removes rows and the columns of the variables they determine.
fn remove(problem: &mut Problem, taken: &[bool], levels: &[Vec<Outcome>]) {
    let gone: Vec<usize> = levels.iter().flatten().map(|outcome| outcome.symbol).collect();
    let stay: Vec<bool> =
        problem.columns.iter().map(|(symbol, _)| !gone.contains(symbol)).collect();
    let rows: Vec<bool> = taken.iter().map(|taken| !taken).collect();
    keep(&mut problem.columns, &stay);
    keep(&mut problem.bounds, &stay);
    keep(&mut problem.wishes, &stay);
    keep(&mut problem.sources, &stay);
    keep(&mut problem.rows, &rows);
    keep(&mut problem.labels, &rows);
    for (row, _) in &mut problem.trimmed.resting {
        *row -= taken[..*row].iter().filter(|taken| **taken).count();
    }
}

fn keep<T>(list: &mut Vec<T>, which: &[bool]) {
    let mut which = which.iter();
    list.retain(|_| which.next().is_none_or(|stays| *stays));
}
