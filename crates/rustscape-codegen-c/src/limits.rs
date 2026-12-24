//! What must hold for numbers of the chosen type.

use std::collections::BTreeSet;

use rustscape_ir::{BinaryOp, Diagnostic, Origin};
use rustscape_realtime::{JUMP, Operand, Operation, Program, SINGULAR, Settings, StepPlan};

use crate::code::inputs;
use crate::options::Number;
use crate::programs::Context;
use crate::tables::Grid;

/// Limits that depend on how exact numbers are.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// When a solution counts as converged.
    pub tolerance: f64,
    /// When a column of the kernel counts as zero.
    pub singular: f64,
    /// How far outside a table still counts as inside.
    pub slack: f64,
}

/// With numbers this inexact, a solution cannot be told from a better one if
/// they differ by less. The size of the terms of an equation can be a hundred
/// times that of their sum.
const SINGLE_TOLERANCE: f64 = 1e-4;

impl Limits {
    pub fn new(number: Number, settings: &Settings) -> Self {
        match number {
            Number::Double => Self {
                tolerance: settings.tolerance,
                singular: SINGULAR,
                slack: rustscape_ir::RANGE_SLACK,
            },
            Number::Single => Self {
                tolerance: settings.tolerance.max(SINGLE_TOLERANCE),
                // The same number of units in the last place.
                singular: SINGULAR * f64::from(f32::EPSILON) / f64::EPSILON,
                slack: 4.0 * f64::from(f32::EPSILON),
            },
        }
    }
}

/// Collects numbers that the chosen type cannot hold.
struct Finder<'a> {
    context: &'a Context<'a>,
    errors: Vec<Diagnostic>,
    seen: BTreeSet<(u64, String)>,
}

impl Finder<'_> {
    fn check(&mut self, value: f64, place: &str, origin: Option<&Origin>) {
        if self.context.number.loses(value) && self.seen.insert((value.to_bits(), place.to_owned()))
        {
            let text = format!("{place} needs the number {value:e}, which a `float` cannot hold");
            self.add(text, origin);
        }
    }

    /// The constants that a result of a program depends on.
    fn program(&mut self, program: &Program, result: usize, place: &str, origin: Option<&Origin>) {
        let mut seen = BTreeSet::new();
        let mut pending = vec![program.results[result]];
        while let Some(operand) = pending.pop() {
            match operand {
                Operand::Constant(value) => self.check(value, place, origin),
                Operand::Work(k) if seen.insert(k) => {
                    let operation = &program.operations[k as usize];
                    self.whole(operation, place, origin);
                    pending.extend(inputs(operation));
                }
                _ => {}
            }
        }
    }

    /// Random numbers and counters use the remainder of large whole numbers. If
    /// these are rounded, nothing remains of the sequence.
    fn whole(&mut self, operation: &Operation, place: &str, origin: Option<&Origin>) {
        let &Operation::Binary(BinaryOp::Modulo, _, Operand::Constant(divisor)) = operation else {
            return;
        };
        // The next whole number is certain to be exact up to here.
        let largest = 2.0 / self.context.number.epsilon();
        if divisor.abs() > largest && self.seen.insert((divisor.to_bits(), place.to_owned())) {
            let text = format!(
                "{place} calculates with whole numbers up to {divisor}, but only those up to \
                 {largest} are exact as a `float`"
            );
            self.add(text, origin);
        }
    }

    fn add(&mut self, text: String, origin: Option<&Origin>) {
        let error = Diagnostic::error("not-representable", text);
        let error = match origin {
            Some(origin) => error.at(origin, "needed here"),
            None => error,
        };
        self.errors.push(error.help("generate the code with double precision"));
    }

    fn target(&mut self, program: &Program, result: usize, target: Operand) {
        let symbol = match target {
            Operand::Symbol(k) => self.context.plan.symbols.get(k as usize),
            _ => None,
        };
        let place = symbol
            .map_or_else(|| "an event".to_owned(), |symbol| format!("what sets `{}`", symbol.name));
        self.program(program, result, &place, symbol.map(|symbol| &symbol.origin));
    }
}

/// Lists the parts of a plan with numbers that become infinite or zero in the
/// chosen type.
pub(crate) fn unfit(context: &Context, grids: &[Grid]) -> Vec<Diagnostic> {
    let plan = context.plan;
    let mut finder = Finder { context, errors: Vec::new(), seen: BTreeSet::new() };
    let rows = plan.equations.len();
    let mut slopes: Vec<(usize, usize)> = (0..rows).map(|row| (row, row)).collect();
    slopes.extend(plan.entries.iter().map(|e| (rows + e.slope as usize, e.row as usize)));
    for (result, row) in slopes {
        let place = format!("an equation of `{}`", context.owner(row));
        let origin = plan.equations[row].origin.as_ref();
        finder.program(&plan.linearised, result, &place, origin);
        finder.check(plan.equations[row].scale, &place, origin);
    }
    for entry in &plan.entries {
        let row = entry.row as usize;
        let place = format!("an equation of `{}`", context.owner(row));
        finder.check(entry.factor, &place, plan.equations[row].origin.as_ref());
    }
    for held in 0..plan.held.len() {
        finder.program(&plan.conditions, held, "a condition of an equation", None);
    }
    for (k, symbol) in plan.defined.iter().enumerate() {
        finder.target(&plan.definitions, k, Operand::Symbol(*symbol));
    }
    for (k, check) in plan.checks.iter().enumerate().take(plan.watch.results.len()) {
        finder.program(&plan.watch, k, "an assertion", Some(&check.origin));
    }
    events(&mut finder);
    values(&mut finder, plan);
    if finder.errors.is_empty() {
        finder.errors.extend(
            grids.iter().enumerate().filter(|(_, grid)| !grid.fits(context.number)).map(
                |(k, _)| {
                    let owner = user(context, k);
                    let text = format!(
                        "the numbers of a table in `{owner}` are too close, too large or too small \
                         for a `float`"
                    );
                    let help = "generate the code with double precision";
                    Diagnostic::error("not-representable", text).help(help)
                },
            ),
        );
    }
    finder.errors
}

fn events(finder: &mut Finder) {
    let Some(events) = &finder.context.plan.events else { return };
    finder.program(&events.react, 0, "an event", None);
    for (k, target) in events.targets.iter().enumerate() {
        finder.target(&events.react, k + 1, *target);
    }
    for (k, check) in events.violations.iter().enumerate() {
        let origin = &finder.context.plan.checks[*check as usize].origin;
        let result = 1 + events.targets.len() + k;
        finder.program(&events.react, result, "an assertion", Some(origin));
    }
    let Some(overload) = &events.overload else { return };
    for program in [&overload.during, &overload.decide] {
        for k in 0..program.results.len() {
            finder.program(program, k, "a transition of a chart", None);
        }
    }
    for (k, target) in overload.targets.iter().enumerate() {
        finder.target(&overload.follow, k, *target);
    }
}

/// Values at the start, scales and the length of a step.
fn values(finder: &mut Finder, plan: &StepPlan) {
    for symbol in &plan.symbols {
        // Tiny remains of a solution may become zero.
        let tiny = symbol.first.abs() < f64::from(f32::EPSILON) * symbol.nominal;
        let first = if tiny { 0.0 } else { symbol.first };
        let place = format!("`{}`", symbol.name);
        finder.check(first, &place, Some(&symbol.origin));
        finder.check(symbol.nominal, &place, Some(&symbol.origin));
    }
    for unknown in &plan.unknowns {
        let symbol = &plan.symbols[unknown.symbol as usize];
        finder.check(unknown.scale, &format!("`{}`", symbol.name), Some(&symbol.origin));
    }
    for (name, value) in &plan.parameters {
        finder.check(*value, &format!("the parameter `{name}`"), None);
    }
    for value in plan.held.iter().chain(&plan.latches) {
        finder.check(*value, "a condition at the start", None);
    }
    let most = plan.entries.iter().map(|entry| entry.integrations).max().unwrap_or(0);
    let short = plan.settings.step * JUMP;
    finder.check(plan.start, "the start", None);
    finder.check(plan.settings.step, "the length of a step", None);
    for power in 1..=most.max(1) {
        let power = short.powi(i32::try_from(power).unwrap_or(1));
        finder.check(power, "the length of a step", None);
    }
}

/// The component that uses a table.
fn user<'a>(context: &'a Context, table: usize) -> &'a str {
    use rustscape_realtime::Operation::{Inside, Lookup};
    let program = &context.plan.residuals;
    let uses = |k: u32| {
        matches!(&program.operations[k as usize], Lookup { table: own, .. } | Inside { table: own, .. }
            if *own as usize == table)
    };
    let row = (0..program.results.len()).find(|row| {
        let mut seen = BTreeSet::new();
        let mut pending = vec![program.results[*row]];
        while let Some(operand) = pending.pop() {
            let Operand::Work(k) = operand else { continue };
            if uses(k) {
                return true;
            }
            if seen.insert(k) {
                pending.extend(inputs(&program.operations[k as usize]));
            }
        }
        false
    });
    row.map_or(&context.plan.model, |row| context.owner(row))
}
