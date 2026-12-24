//! Looks at the matrix of a plan in many situations and completes the plan with
//! scales and an order of elimination.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::{BinaryOp, Diagnostic, UnaryOp};
use rustscape_solve::linear::{Pattern, solver};

use crate::machine::{Codes, Machine};
use crate::order::{Samples, choose};
use crate::plan::{JUMP, MatrixEntry, Role, StepPlan};
use crate::prepare::Outcome;
use crate::program::{Operand, Operation, index};
use crate::settings::Method;
use crate::stepper::Stepper;

/// How many conditions, and how many parameters, are examined one by one.
const SINGLE: usize = 64;

/// How many situations have random values and conditions.
const RANDOM: u32 = 24;

/// After how many steps the state of a run is examined as well.
const VISITED: [u64; 7] = [1, 3, 10, 30, 100, 300, 1000];

/// Such a run ends early after this number of operations.
const EFFORT: u64 = 200_000_000;

/// A solution this large, with all entries of the matrix and the right side near
/// one, means that the matrix is singular.
pub(crate) const HUGE: f64 = 1e15;

/// Everything that the matrix depends on.
#[derive(Clone)]
struct Situation {
    time: f64,
    symbols: Vec<f64>,
    parameters: Vec<f64>,
    held: Vec<f64>,
    /// A parameter is zero or one instead of its value.
    extreme: bool,
}

impl Situation {
    fn load(&self, machine: &mut Machine) {
        machine.set_time(self.time);
        machine.symbols_mut().copy_from_slice(&self.symbols);
        machine.parameters_mut().copy_from_slice(&self.parameters);
    }
}

/// Numbers from zero to one that are always the same.
pub(crate) struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self) -> f64 {
        // The generator of Lehmer with the constants of Park and Miller.
        self.0 = self.0 * 48_271 % 0x7fff_ffff;
        f64::from(u32::try_from(self.0).unwrap_or(0)) / f64::from(0x7fff_ffff_u32)
    }
}

/// Another value that something held can have, or `None` if it asks for the mode
/// of a chart. Those exclude each other.
fn other(plan: &StepPlan, model: &CompiledModel, position: usize, value: f64) -> Option<f64> {
    let operation = match plan.conditions.results[position] {
        Operand::Work(k) => plan.conditions.operations.get(k as usize),
        _ => None,
    };
    match operation {
        Some(Operation::Unary(UnaryOp::Sign, _)) => Some(if value > 0.0 { -1.0 } else { 1.0 }),
        Some(Operation::Unary(UnaryOp::Floor | UnaryOp::Ceil, _)) => Some(value + 1.0),
        Some(Operation::Binary(BinaryOp::Equal, Operand::Symbol(k), Operand::Constant(_)))
            if model.runtime().charts.iter().any(|c| c.active.index() == *k as usize) =>
        {
            None
        }
        _ => Some(f64::from(u8::from(value == 0.0))),
    }
}

/// Times and values of all symbols on the way of a run. Products of variables that
/// are zero at the start only show their effect there.
pub(crate) fn visit(plan: &Arc<StepPlan>) -> Vec<(f64, Vec<f64>)> {
    let mut run = Stepper::new(Arc::clone(plan));
    let mut list = Vec::new();
    for step in 1..=VISITED[VISITED.len() - 1] {
        run.step();
        if VISITED.contains(&step) && run.values().iter().all(|value| value.is_finite()) {
            list.push((run.time(), run.values().to_vec()));
        }
        if run.work().operations > EFFORT {
            break;
        }
    }
    list
}

/// The start and situations that differ from it. `visited` are states of a run.
fn situations(
    plan: &StepPlan,
    model: &CompiledModel,
    known: &[Vec<f64>],
    visited: &[(f64, Vec<f64>)],
    (machine, codes): (&mut Machine, &Codes),
) -> Vec<Situation> {
    // Conditions as they follow from the values.
    let mut natural = |mut situation: Situation| {
        situation.load(machine);
        machine.refresh(&codes.conditions, true);
        situation.held.copy_from_slice(machine.held());
        situation
    };
    let parameters: Vec<f64> = plan.parameters.iter().map(|(_, value)| *value).collect();
    let mut list: Vec<Situation> = Vec::new();
    let known = known.iter().map(|symbols| (plan.start, symbols));
    for (time, symbols) in known.chain(visited.iter().map(|(time, symbols)| (*time, symbols))) {
        list.push(natural(Situation {
            time,
            symbols: symbols.clone(),
            parameters: parameters.clone(),
            held: plan.held.clone(),
            extreme: false,
        }));
    }
    let bases = list.len();
    for position in 0..plan.held.len().min(SINGLE) {
        let Some(value) = other(plan, model, position, list[0].held[position]) else { continue };
        let mut situation = list[0].clone();
        situation.held[position] = value;
        list.push(situation);
    }
    // A parameter can be a switch between two forms of an equation, or a
    // resistance that somebody sets to zero.
    for position in 0..parameters.len().min(SINGLE) {
        let mut situation = list[0].clone();
        let value = &mut situation.parameters[position];
        *value = if *value == 0.0 { 1.0 } else { 0.0 };
        situation.extreme = true;
        list.push(natural(situation));
    }
    let mut dice = Dice(20_817);
    for k in 0..RANDOM as usize {
        let mut situation = list[k % bases].clone();
        shake(plan, model, &mut situation, &mut dice);
        let mut situation = natural(situation);
        for (position, value) in situation.held.iter_mut().enumerate() {
            let turn = dice.roll() < 0.5;
            *value = other(plan, model, position, *value).filter(|_| turn).unwrap_or(*value);
        }
        list.push(situation);
    }
    list
}

/// Changes all values that can change in a run.
fn shake(plan: &StepPlan, model: &CompiledModel, situation: &mut Situation, dice: &mut Dice) {
    // From a step to a thousand steps later.
    situation.time += plan.settings.step * 1000.0_f64.powf(dice.roll());
    for parameter in &mut situation.parameters {
        *parameter *= 0.5 + dice.roll();
    }
    let is_chart = |k: usize| model.runtime().charts.iter().any(|c| c.active.index() == k);
    for (k, (value, symbol)) in situation.symbols.iter_mut().zip(&plan.symbols).enumerate() {
        match symbol.role {
            // Events often switch between nothing and something.
            Role::Discrete if !is_chart(k) && dice.roll() < 0.5 => {
                *value = if *value == 0.0 { symbol.nominal } else { 0.0 };
            }
            Role::Discrete | Role::Defined | Role::Unused => {}
            Role::Algebraic | Role::Integrated | Role::Rate | Role::Input => {
                *value += (value.abs() + 0.1 * symbol.nominal) * (dice.roll() - 0.5);
            }
        }
    }
}

/// Entries by unknown and equation.
pub(crate) type Matrix = BTreeMap<(u32, u32), f64>;

/// A contribution to a matrix.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Term {
    pub row: usize,
    pub column: usize,
    /// How many integrations lead from the unknown to what the equation uses.
    pub integrations: u32,
    pub value: f64,
}

/// The matrix for a length of the step, as terms.
fn terms(
    plan: &StepPlan,
    situation: &Situation,
    length: f64,
    (machine, codes): (&mut Machine, &Codes),
) -> Vec<Term> {
    situation.load(machine);
    machine.held_mut().copy_from_slice(&situation.held);
    machine.run(&codes.linearised);
    let term = |entry: &MatrixEntry| {
        let slope = machine.result(&codes.linearised, plan.equations.len() + entry.slope as usize);
        let length = length.powi(entry.integrations.cast_signed());
        Term {
            row: entry.row as usize,
            column: entry.column as usize,
            integrations: entry.integrations,
            value: slope * entry.factor * length,
        }
    };
    plan.entries.iter().map(term).collect()
}

/// Adds the terms of each entry.
fn matrix(terms: &[Term]) -> Matrix {
    let mut matrix = Matrix::new();
    for term in terms {
        *matrix.entry((index(term.column), index(term.row))).or_insert(0.0) += term.value;
    }
    matrix
}

/// The unknown that a matrix does not determine, if there is one.
pub(crate) fn undetermined(size: usize, matrix: &Matrix) -> Option<usize> {
    let mut columns = vec![Vec::new(); size];
    for (column, row) in matrix.keys() {
        columns[*column as usize].push(*row as usize);
    }
    let mut solver = match solver(Pattern::new(&columns)) {
        Ok(solver) => solver,
        Err(singular) => return Some(singular.column),
    };
    let values: Vec<f64> = matrix.values().copied().collect();
    if let Err(singular) = solver.factor(&values) {
        return Some(singular.column);
    }
    let mut dice = Dice(4_711);
    let mut solution: Vec<f64> = (0..size).map(|_| 0.5 + dice.roll()).collect();
    solver.solve(&mut solution);
    let largest = (0..size).max_by(|a, b| solution[*a].abs().total_cmp(&solution[*b].abs()))?;
    let fine = solution[largest].is_finite() && solution[largest].abs() < HUGE;
    (!fine).then_some(largest)
}

/// The lengths that multiply new rates in the formulas of a plan: that of a step
/// first, and that of a jump last if there are events.
pub(crate) fn lengths(plan: &StepPlan) -> Vec<f64> {
    let step = plan.settings.step;
    let mut lengths = vec![step];
    if plan.settings.method == Method::Trapezoidal {
        lengths.push(0.5 * step);
    }
    if plan.events.is_some() {
        lengths.push(JUMP * step);
    }
    lengths
}

/// The matrix in one situation for one length.
pub(crate) struct View {
    pub matrix: Matrix,
    pub terms: Vec<Term>,
    /// The position among [`lengths`].
    pub length: usize,
    /// How many lengths there are.
    pub lengths: usize,
    /// Whether a parameter is zero or one instead of its value.
    pub extreme: bool,
}

/// The matrix in all situations, those of the start first. Each is made when it
/// is asked for, because all of them together can need a lot of memory.
fn views<'a>(
    plan: &'a StepPlan,
    situations: &'a [Situation],
    (machine, codes): (&'a mut Machine, &'a Codes),
) -> impl Iterator<Item = View> + 'a {
    let lengths = lengths(plan);
    (0..situations.len() * lengths.len()).map(move |k| {
        let (situation, length) = (&situations[k / lengths.len()], k % lengths.len());
        let terms = terms(plan, situation, lengths[length], (&mut *machine, codes));
        View {
            matrix: matrix(&terms),
            terms,
            length,
            lengths: lengths.len(),
            extreme: situation.extreme,
        }
    })
}

/// The matrix of a finished plan in all situations in which it determines the
/// unknowns, also in those that a run visited.
pub(crate) fn survey(
    plan: &StepPlan,
    model: &CompiledModel,
    known: &[Vec<f64>],
    visited: &[(f64, Vec<f64>)],
) -> Vec<View> {
    let (mut machine, codes) = Machine::new(plan);
    let situations = situations(plan, model, known, visited, (&mut machine, &codes));
    let size = plan.unknowns.len();
    let views = views(plan, &situations, (&mut machine, &codes));
    let fine = |view: &View| {
        view.matrix.values().all(|value| value.is_finite())
            && undetermined(size, &view.matrix).is_none()
    };
    views.filter(fine).collect()
}

/// Fills in the scales, the cells of the matrix and the order of elimination.
/// `known` has values of all symbols in different modes, those of the start
/// first.
pub(crate) fn arrange(
    plan: &mut StepPlan,
    model: &CompiledModel,
    known: &[Vec<f64>],
) -> Outcome<()> {
    let step = plan.settings.step;
    for unknown in &mut plan.unknowns {
        let size = plan.symbols[unknown.symbol as usize].nominal;
        unknown.scale = if unknown.integrated.is_some() { size / step } else { size };
    }
    for entry in &mut plan.entries {
        entry.factor = plan.unknowns[entry.column as usize].scale;
    }
    let (mut machine, codes) = Machine::new(plan);
    let situations = situations(plan, model, known, &[], (&mut machine, &codes));
    let start = matrix(&terms(plan, &situations[0], step, (&mut machine, &codes)));
    let mut largest = vec![0.0_f64; plan.equations.len()];
    for ((_, row), value) in start.iter().filter(|(_, value)| value.is_finite()) {
        largest[*row as usize] = largest[*row as usize].max(value.abs());
    }
    for (equation, largest) in plan.equations.iter_mut().zip(largest) {
        equation.scale = if largest > 0.0 { largest.recip() } else { 1.0 };
    }
    for entry in &mut plan.entries {
        entry.factor *= plan.equations[entry.row as usize].scale;
    }

    let size = plan.unknowns.len();
    let mut samples = Samples::new();
    for (k, view) in views(plan, &situations, (&mut machine, &codes)).enumerate() {
        // Slopes can be infinite at the start and fine soon after it.
        let finite = view.matrix.values().all(|value| value.is_finite());
        let open = if finite { undetermined(size, &view.matrix) } else { None };
        let first = k < lengths(plan).len();
        if first && let Some(column) = open {
            return Err(vec![singular(plan, column)]);
        }
        if open.is_none() && (finite || first) {
            for ((column, row), value) in view.matrix {
                samples.entry((row as usize, column as usize)).or_default().push(value);
            }
        }
    }
    let chosen = choose(size, &samples);
    for entry in &mut plan.entries {
        entry.cell = chosen.cells[&(entry.row as usize, entry.column as usize)];
    }
    plan.elimination = chosen.elimination;
    Ok(())
}

fn singular(plan: &StepPlan, column: usize) -> Diagnostic {
    let unknown = &plan.unknowns[column];
    let symbol = &plan.symbols[unknown.integrated.unwrap_or(unknown.symbol) as usize];
    let text = format!(
        "the equations together do not determine `{}` in the mode at the start",
        symbol.name
    );
    Diagnostic::error("not-determined", text)
        .at(&symbol.origin, "declared here")
        .help("add resistance or friction to one of several ideal paths that are parallel")
}
