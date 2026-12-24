//! Whether steps in parts stay as stable as those without a split.
//!
//! The error that comes back to a continued value can be small and the run still
//! be unstable: a variable that is much faster than a step would, on a straight
//! line, go far beyond its goal. So the linear equations of each situation are
//! stepped with and without the split, and the growth is compared.

use rustscape_solve::linear::{LinearSolver, Pattern, solver};

use crate::cut::{Group, places};
use crate::plan::StepPlan;
use crate::sample::{Dice, Matrix, View};
use crate::settings::Method;

/// Steps of a comparison.
const STEPS: usize = 200;

/// Growth in a step that is within the accuracy of the comparison.
const SLACK: f64 = 1e-3;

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

    /// By how much a state grows in a step in the end, and the state then.
    fn growth(&mut self, mut state: State) -> (f64, State) {
        let mut size = 0.0;
        let mut parts = [f64::NEG_INFINITY; 4];
        for k in 0..STEPS {
            self.step(&mut state);
            let now = state.size();
            if now == 0.0 {
                return (0.0, state);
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
        (((parts[3] - parts[1]) / steps).exp(), state)
    }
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
        let whole =
            Linear::new(view, size, &|_, _| false, old).map(|mut l| l.growth(start.clone()));
        let parts = Linear::new(view, size, &continues, old).map(|mut l| l.growth(start.clone()));
        let (Some((whole, _)), Some((parts, state))) = (whole, parts) else { continue };
        if parts > whole.max(1.0) + SLACK {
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
