//! Looks at the matrix of a plan in many situations and completes the plan with
//! scales and an order of elimination.

use std::collections::BTreeMap;

use rustscape_compile::CompiledModel;
use rustscape_ir::{BinaryOp, Diagnostic, UnaryOp};
use rustscape_solve::linear::{Pattern, solver};

use crate::machine::{Codes, Machine};
use crate::order::{Samples, choose};
use crate::plan::{JUMP, Role, StepPlan};
use crate::prepare::Outcome;
use crate::program::{Operand, Operation};
use crate::settings::Method;

/// How many conditions, and how many parameters, are examined one by one.
const SINGLE: usize = 64;

/// How many situations have random values and conditions.
const RANDOM: u32 = 24;

/// A solution this large, with all entries of the matrix and the right side near
/// one, means that the matrix is singular.
const HUGE: f64 = 1e15;

/// Everything that the matrix depends on.
#[derive(Clone)]
struct Situation {
    time: f64,
    symbols: Vec<f64>,
    parameters: Vec<f64>,
    held: Vec<f64>,
}

impl Situation {
    fn load(&self, machine: &mut Machine) {
        machine.set_time(self.time);
        machine.symbols_mut().copy_from_slice(&self.symbols);
        machine.parameters_mut().copy_from_slice(&self.parameters);
    }
}

/// Numbers from zero to one that are always the same.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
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

/// The start and situations that differ from it.
fn situations(
    plan: &StepPlan,
    model: &CompiledModel,
    known: &[Vec<f64>],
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
    for symbols in known {
        list.push(natural(Situation {
            time: plan.start,
            symbols: symbols.clone(),
            parameters: parameters.clone(),
            held: plan.held.clone(),
        }));
    }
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
        list.push(natural(situation));
    }
    let mut dice = Dice(20_817);
    for k in 0..RANDOM as usize {
        let mut situation = list[k % known.len()].clone();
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
type Matrix = BTreeMap<(u32, u32), f64>;

/// The matrix for a length of the step.
fn matrix(
    plan: &StepPlan,
    situation: &Situation,
    length: f64,
    (machine, codes): (&mut Machine, &Codes),
) -> Matrix {
    situation.load(machine);
    machine.held_mut().copy_from_slice(&situation.held);
    machine.run(&codes.linearised);
    let mut matrix = Matrix::new();
    for entry in &plan.entries {
        let slope = machine.result(&codes.linearised, plan.equations.len() + entry.slope as usize);
        let length = length.powi(entry.integrations.cast_signed());
        *matrix.entry((entry.column, entry.row)).or_insert(0.0) += slope * entry.factor * length;
    }
    matrix
}

/// The unknown that a matrix does not determine, if there is one.
fn undetermined(size: usize, matrix: &Matrix) -> Option<usize> {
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
    let situations = situations(plan, model, known, (&mut machine, &codes));
    let start = matrix(plan, &situations[0], step, (&mut machine, &codes));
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

    let mut lengths = vec![step];
    if plan.settings.method == Method::Trapezoidal {
        lengths.push(0.5 * step);
    }
    if plan.events.is_some() {
        lengths.push(JUMP * step);
    }
    let size = plan.unknowns.len();
    let mut samples = Samples::new();
    for (k, situation) in situations.iter().enumerate() {
        for length in &lengths {
            let matrix = matrix(plan, situation, *length, (&mut machine, &codes));
            // Slopes can be infinite at the start and fine soon after it.
            let finite = matrix.values().all(|value| value.is_finite());
            let open = if finite { undetermined(size, &matrix) } else { None };
            if k == 0
                && let Some(column) = open
            {
                return Err(vec![singular(plan, column)]);
            }
            if open.is_none() && (finite || k == 0) {
                for ((column, row), value) in matrix {
                    samples.entry((row as usize, column as usize)).or_default().push(value);
                }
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
