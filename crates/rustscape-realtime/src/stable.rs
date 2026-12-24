//! Whether steps in parts stay as stable as those without a split.
//!
//! The error that comes back to a continued value can be small and the run still
//! be unstable: a variable that is much faster than a step would, on a straight
//! line, go far beyond its goal. And an oscillation without damping gains a little
//! energy in each step, which nobody notices before many thousands of them. So the
//! linear equations of each situation are stepped with and without the split, and
//! the growth in the long run is compared.
//!
//! A step multiplies the state by a matrix. Squaring this again and again gives
//! millions of steps, and the norm of any power bounds the growth.

use std::collections::BTreeSet;

use rustscape_compile::structure::{Incidence, Matching};
use rustscape_solve::linear::{LinearSolver, Pattern, solver};

use crate::cut::{Group, places};
use crate::plan::StepPlan;
use crate::sample::{Dice, Matrix, View};
use crate::settings::Method;

/// The matrix of a step is squared this often, which gives 17 million steps.
const SQUARINGS: i32 = 24;

/// Growth in a step that does not count: a factor of three in four million steps.
const SLACK: f64 = 2.5e-7;

/// Where a run grows without a split too, the split may add this share of it.
const SHARE: f64 = 0.01;

/// Matrices for more values than this are not squared, which would take too long.
/// Then a number of steps is made, with less accuracy.
const LARGE: usize = 128;

/// Steps of such a comparison.
const STEPS: usize = 2000;

/// The growth in a step that it can tell from none.
const ROUGH: f64 = 2e-5;

/// How many situations are compared.
const MOST: usize = 60;

/// The equations of one situation and one length.
///
/// All integrals are measured in units of the unknown times the length, once for
/// each integration. In these, a new integral is the old one plus the integral
/// before it, for the trapezoidal rule the old and the new one of it.
struct Linear<'a> {
    view: &'a View,
    solver: Box<dyn LinearSolver>,
    /// Whether an equation uses the continued value of an unknown.
    continues: &'a dyn Fn(usize, usize) -> bool,
    /// How much the old rate counts.
    old: f64,
}

/// Unknowns, and for each of them the integrals that equations use.
#[derive(Clone)]
struct State {
    unknowns: Vec<f64>,
    integrals: Vec<Vec<f64>>,
}

impl State {
    /// The place of each unknown and of each integral in one list, as its column
    /// and the number of integrations.
    fn places(&self) -> Vec<(usize, usize)> {
        let of = |(column, list): (usize, &Vec<f64>)| (0..=list.len()).map(move |k| (column, k));
        self.integrals.iter().enumerate().flat_map(of).collect()
    }

    fn at(&mut self, (column, integrations): (usize, usize)) -> &mut f64 {
        match integrations.checked_sub(1) {
            Some(k) => &mut self.integrals[column][k],
            None => &mut self.unknowns[column],
        }
    }

    fn size(&self) -> f64 {
        let all = self.integrals.iter().flatten().chain(&self.unknowns);
        all.fold(0.0, |largest: f64, value| largest.max(value.abs()))
    }

    fn scale(&mut self, factor: f64) {
        let all = self.integrals.iter_mut().flatten().chain(&mut self.unknowns);
        all.for_each(|value| *value *= factor);
    }
}

impl<'a> Linear<'a> {
    fn new(
        view: &'a View,
        size: usize,
        continues: &'a dyn Fn(usize, usize) -> bool,
        old: f64,
    ) -> Option<Self> {
        let kept: Matrix = view
            .matrix
            .iter()
            .filter(|((column, row), _)| !continues(*row as usize, *column as usize))
            .map(|(place, value)| (*place, *value))
            .collect();
        let mut pattern = vec![Vec::new(); size];
        for (column, row) in kept.keys() {
            pattern[*column as usize].push(*row as usize);
        }
        let mut solver = solver(Pattern::new(&pattern)).ok()?;
        solver.factor(&kept.values().copied().collect::<Vec<_>>()).ok()?;
        Some(Self { view, solver, continues, old })
    }

    fn step(&mut self, state: &mut State) {
        let before = state.unknowns.clone();
        // Each integral without the part that the new unknown adds.
        for (integrals, unknown) in state.integrals.iter_mut().zip(&before) {
            let (mut rate, mut known) = (*unknown, 0.0);
            for value in integrals {
                let old = *value;
                known += old + self.old * rate;
                (*value, rate) = (known, old);
            }
        }
        let mut right = vec![0.0; before.len()];
        for term in &self.view.terms {
            let known = match (term.integrations as usize).checked_sub(1) {
                Some(k) => state.integrals[term.column][k],
                None => 0.0,
            };
            let continues = (self.continues)(term.row, term.column);
            let assumed = if continues { before[term.column] } else { 0.0 };
            right[term.row] -= term.value * (known + assumed);
        }
        self.solver.solve(&mut right);
        for (integrals, unknown) in state.integrals.iter_mut().zip(&right) {
            for value in integrals {
                *value += unknown;
            }
        }
        state.unknowns = right;
    }

    /// The logarithm of the factor by which a state grows in a step in the end, and
    /// the state then.
    fn growth(&mut self, mut state: State) -> (f64, State) {
        let mut size = 0.0;
        let mut parts = [f64::NEG_INFINITY; 4];
        for k in 0..STEPS {
            self.step(&mut state);
            let now = state.size();
            if now == 0.0 {
                return (f64::NEG_INFINITY, state);
            }
            if !now.is_finite() {
                return (f64::INFINITY, state);
            }
            size += now.ln();
            state.scale(now.recip());
            // The largest of many, because it can go up and down.
            let part = &mut parts[4 * k / STEPS];
            *part = part.max(size);
        }
        #[allow(clippy::cast_precision_loss)]
        let steps = (STEPS / 2) as f64;
        ((parts[3] - parts[1]) / steps, state)
    }

    /// The matrix by which a step multiplies a state, by row.
    fn matrix(&mut self, empty: &State) -> Vec<Vec<f64>> {
        let places = empty.places();
        let mut matrix = vec![vec![0.0; places.len()]; places.len()];
        for (column, place) in places.iter().enumerate() {
            let mut state = empty.clone();
            *state.at(*place) = 1.0;
            self.step(&mut state);
            for (row, place) in matrix.iter_mut().zip(&places) {
                row[column] = *state.at(*place);
            }
        }
        matrix
    }
}

/// The sets of values in a state that depend on each other in a circle. Only
/// within these can anything grow without end.
fn circles(matrix: &[Vec<f64>]) -> Vec<Vec<usize>> {
    let size = matrix.len();
    let used = |(row, values): (usize, &Vec<f64>)| {
        (0..size).filter(|column| *column == row || values[*column] != 0.0).collect()
    };
    let rows = matrix.iter().enumerate().map(used).collect();
    let own: Vec<Option<usize>> = (0..size).map(Some).collect();
    Incidence { rows, columns: size }.blocks(&Matching { rows: own.clone(), columns: own })
}

/// A bound for the logarithm of the growth in a step, for some of the values. It is
/// narrow if they grow, and otherwise only negative.
fn bound(matrix: &[Vec<f64>], values: &[usize]) -> f64 {
    let pick = |row: &usize| values.iter().map(|column| matrix[*row][*column]).collect();
    let mut power: Vec<Vec<f64>> = values.iter().map(pick).collect();
    // The logarithm of the factor that was taken out of the power.
    let mut taken = 0.0;
    let mut count = 0;
    loop {
        let sum = |row: &Vec<f64>| row.iter().map(|value| value.abs()).sum::<f64>();
        let norm = power.iter().map(sum).fold(0.0, f64::max);
        if norm == 0.0 {
            return f64::NEG_INFINITY;
        }
        if !norm.is_finite() || power.iter().any(|row| sum(row).is_nan()) {
            return f64::INFINITY;
        }
        taken += norm.ln();
        if taken < 0.0 || count == SQUARINGS {
            return taken / 2.0_f64.powi(count);
        }
        power.iter_mut().flatten().for_each(|value| *value /= norm);
        power = square(&power);
        taken *= 2.0;
        count += 1;
    }
}

fn square(matrix: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let product = |row: &Vec<f64>| {
        let mut sum = vec![0.0; row.len()];
        for (factor, other) in row.iter().zip(matrix).filter(|(factor, _)| **factor != 0.0) {
            sum.iter_mut().zip(other).for_each(|(sum, value)| *sum += factor * value);
        }
        sum
    };
    matrix.iter().map(product).collect()
}

/// Whether steps in parts grow in the long run although the others do not.
fn grows(whole: &mut Linear, parts: &mut Linear, delayed: &[usize], start: &State) -> bool {
    let worse = |parts: f64, whole: f64, slack: f64| parts > (1.0 + SHARE) * whole.max(0.0) + slack;
    let mut empty = start.clone();
    empty.scale(0.0);
    let places = empty.places();
    if places.len() <= 8 * LARGE {
        let matrix = parts.matrix(&empty);
        // Where nothing is continued, both are the same.
        let continued = |circle: &Vec<usize>| {
            circle.iter().any(|k| places[*k].1 == 0 && delayed.contains(&places[*k].0))
        };
        let own: Vec<Vec<usize>> = circles(&matrix).into_iter().filter(continued).collect();
        if own.iter().all(|circle| circle.len() <= LARGE) {
            let suspects: Vec<(f64, Vec<usize>)> =
                own.into_iter().map(|circle| (bound(&matrix, &circle), circle)).collect();
            if suspects.iter().all(|(growth, _)| *growth <= SLACK) {
                return false;
            }
            let matrix = whole.matrix(&empty);
            let others = circles(&matrix);
            return suspects.iter().filter(|(growth, _)| *growth > SLACK).any(
                |(growth, circle)| {
                    let circle: BTreeSet<&usize> = circle.iter().collect();
                    let same =
                        others.iter().filter(|other| other.iter().any(|k| circle.contains(k)));
                    let without = same.map(|other| bound(&matrix, other));
                    worse(*growth, without.fold(f64::NEG_INFINITY, f64::max), SLACK)
                },
            );
        }
    }
    worse(parts.growth(start.clone()).0, whole.growth(start.clone()).0, ROUGH)
}

/// The continued unknown that makes a run with these parts unstable, if it is.
pub(crate) fn unstable(
    plan: &StepPlan,
    views: &[View],
    groups: &[Group],
    delayed: &[usize],
) -> Option<usize> {
    if delayed.is_empty() {
        return None;
    }
    let size = plan.unknowns.len();
    let (rows, columns) = places(groups, size);
    let continues = |row: usize, column: usize| columns[column] > rows[row];
    // The rule that a run uses nearly always. The others follow events.
    let trapezoidal = plan.settings.method == Method::Trapezoidal;
    let (length, old) = if trapezoidal { (1, 1.0) } else { (0, 0.0) };
    let mut dice = Dice(1_009);
    let mut roll = || dice.roll() - 0.5;
    let mut counts = vec![0; size];
    for entry in &plan.entries {
        let count = &mut counts[entry.column as usize];
        *count = entry.integrations.max(*count);
    }
    let start = State {
        unknowns: vec![0.0; size],
        integrals: counts.iter().map(|count| (0..*count).map(|_| roll()).collect()).collect(),
    };
    let usual = views.iter().filter(|view| !view.extreme && view.length == length);
    for view in usual.take(MOST) {
        let whole = Linear::new(view, size, &|_, _| false, old);
        let parts = Linear::new(view, size, &continues, old);
        let (Some(mut whole), Some(mut parts)) = (whole, parts) else { continue };
        if grows(&mut whole, &mut parts, delayed, &start) {
            let (_, state) = parts.growth(start);
            let share = |column: &usize| {
                let own = view.terms.iter().filter(|t| t.column == *column);
                let sum: f64 =
                    own.filter(|t| continues(t.row, t.column)).map(|t| t.value.abs()).sum();
                sum * state.unknowns[*column].abs()
            };
            return delayed.iter().copied().max_by(|a, b| share(a).total_cmp(&share(b)));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{SLACK, bound, circles};

    /// A rotation that grows by a factor in each step.
    fn turn(factor: f64) -> Vec<Vec<f64>> {
        let (sin, cos) = 0.1_f64.sin_cos();
        vec![vec![factor * cos, -factor * sin], vec![factor * sin, factor * cos]]
    }

    #[test]
    fn slow_growth_is_found() {
        for growth in [1e-6_f64, 1e-3, 2.0] {
            let found = bound(&turn(growth.exp()), &[0, 1]);
            assert!((found - growth).abs() < SLACK, "{found} instead of {growth}");
        }
        assert!(bound(&turn(1.0), &[0, 1]) < SLACK);
        assert!(bound(&turn(1.0 - 1e-6), &[0, 1]) < 0.0);
        // A position with a constant speed moves on, but not faster and faster.
        assert!(bound(&[vec![1.0, 1.0], vec![0.0, 1.0]], &[0, 1]) < 2e-6);
    }

    #[test]
    fn a_chain_is_no_circle() {
        let matrix = [vec![0.5, 0.0, 0.0], vec![1.0, 0.5, 2.0], vec![0.0, 1.0, 0.5]];
        let mut found = circles(&matrix);
        for circle in &mut found {
            circle.sort_unstable();
        }
        assert_eq!(found, [vec![0], vec![1, 2]]);
    }
}
