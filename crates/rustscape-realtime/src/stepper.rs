//! Steps with a fixed cost.

use std::sync::Arc;

use rustscape_ir::Diagnostic;

use crate::machine::{Codes, Machine};
use crate::plan::{EventPlan, JUMP, MOST_INTEGRATIONS, SPREAD, StepPlan};
use crate::settings::Method;
use crate::solver::Solver;

/// What was wrong in a step. Several flags can be set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Flags(pub u32);

impl Flags {
    /// One more iteration would have changed an unknown by more than the
    /// tolerance.
    pub const NOT_CONVERGED: Self = Self(1);
    /// Conditions of the equations still changed in the last iteration over
    /// them.
    pub const CONDITIONS_OPEN: Self = Self(2);
    /// More events were due than the limit allows. They follow at the end of
    /// the next step.
    pub const EVENTS_OPEN: Self = Self(4);
    /// The values after a jump were not found exactly.
    pub const JUMP_NOT_CONVERGED: Self = Self(8);
    /// The equations do not determine all unknowns at present, or not in the
    /// order of elimination that was prepared, which can happen with parameters
    /// far from those of the start. Unknowns that are open keep their values.
    pub const SINGULAR: Self = Self(16);
    /// A value is infinite or not a number: an equation could not be evaluated,
    /// or a variable that is computed from others or set by an event. Unknowns
    /// of the equations keep their last finite values.
    pub const NOT_FINITE: Self = Self(32);
    /// A condition of the model is violated.
    pub const VIOLATED: Self = Self(64);

    /// Whether nothing was wrong.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether all given flags are set.
    #[must_use]
    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Sets flags if a condition holds.
    fn set(&mut self, other: Self, condition: bool) {
        self.0 |= if condition { other.0 } else { 0 };
    }
}

impl std::ops::BitOr for Flags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

/// How a step ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Status {
    /// What was wrong, if anything.
    pub flags: Flags,
    /// The largest error of an equation relative to the typical size of its
    /// terms. Not finite if an equation could not be evaluated.
    pub residual: f64,
    /// The position of this equation in [`StepPlan::equations`].
    pub worst: usize,
    /// How much one more iteration would change an unknown at most, relative
    /// to its value plus its typical size.
    pub correction: f64,
    /// The position in [`StepPlan::checks`] of the first violated condition.
    pub violated: Option<usize>,
}

impl Status {
    /// Whether nothing was wrong.
    #[must_use]
    pub fn is_good(&self) -> bool {
        self.flags.is_empty()
    }
}

/// How much work was done so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Operations of programs, and multiplications and divisions of the linear
    /// solver.
    pub operations: u64,
    /// Iterations of Newton's method, without those for jumps.
    pub iterations: u64,
    /// Iterations of Newton's method for jumps.
    pub impulse_iterations: u64,
}

/// The formula `value = offset + length * rate`.
#[derive(Debug, Clone, Copy)]
struct Formula {
    length: f64,
    /// How much the old rate counts, relative to the new one.
    old: f64,
}

/// The remaining errors of a solution.
#[derive(Debug, Clone, Copy)]
struct Errors {
    residual: f64,
    worst: usize,
    correction: f64,
    finite: bool,
}

/// Runs a [`StepPlan`].
///
/// Making a step allocates no memory and always takes the same number of
/// operations.
#[derive(Debug, Clone)]
pub struct Stepper {
    plan: Arc<StepPlan>,
    codes: Codes,
    machine: Machine,
    solver: Solver,
    /// Number of steps since the start.
    steps: u64,
    /// Whether the next step must not use rates from before.
    broken: bool,
    /// For each integral, value and rate at the start of a solution, and the
    /// offset of the formula.
    values: Vec<f64>,
    rates: Vec<f64>,
    offsets: Vec<f64>,
    /// Copies of the symbols, followed by the held values.
    before: Vec<f64>,
    after: Vec<f64>,
    work: Work,
}

impl Stepper {
    /// Prepares to run from the start of the plan. This allocates all memory
    /// that the run needs.
    ///
    /// # Panics
    ///
    /// Plans from [`prepare`](crate::prepare()) are consistent. If a plan was
    /// changed so that positions in it lead nowhere, this or a step panics.
    #[must_use]
    pub fn new(plan: Arc<StepPlan>) -> Self {
        let (machine, codes) = Machine::new(&plan);
        let (integrals, copies) = (plan.integrals.len(), plan.symbols.len() + plan.held.len());
        Self {
            codes,
            machine,
            solver: Solver::new(&plan.elimination),
            steps: 0,
            broken: true,
            values: vec![0.0; integrals],
            rates: vec![0.0; integrals],
            offsets: vec![0.0; integrals],
            before: vec![0.0; copies],
            after: vec![0.0; copies],
            work: Work::default(),
            plan,
        }
    }

    /// The description of the steps.
    #[must_use]
    pub fn plan(&self) -> &Arc<StepPlan> {
        &self.plan
    }

    /// Time in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.machine.time()
    }

    /// The present values of all symbols, in the order of
    /// [`StepPlan::symbols`].
    #[must_use]
    pub fn values(&self) -> &[f64] {
        self.machine.symbols()
    }

    /// The present value of a variable or derivative. To read it in every step,
    /// look up its position once with [`StepPlan::symbol`].
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.plan.symbol(name).map(|k| self.values()[k])
    }

    /// The work done so far.
    #[must_use]
    pub fn work(&self) -> Work {
        let operations = self.work.operations + self.machine.operations + self.solver.operations;
        Work { operations, ..self.work }
    }

    /// Changes an adjustable parameter, in SI units, for the steps from now on.
    ///
    /// The start of the run was computed with the old value and stays as it is.
    ///
    /// # Errors
    ///
    /// Fails if the parameter is not adjustable or the value is not finite.
    pub fn set_parameter(&mut self, name: &str, value: f64) -> Result<(), Diagnostic> {
        finite(name, value)?;
        let position = self.plan.parameters.iter().position(|(other, _)| other == name);
        let position = position.ok_or_else(|| {
            Diagnostic::error("not-adjustable", format!("`{name}` is not an adjustable parameter"))
                .help("list it in the compiler options to change it without compiling again")
        })?;
        self.machine.parameters_mut()[position] = value;
        self.broken = true;
        Ok(())
    }

    /// The present values of the adjustable parameters.
    #[must_use]
    pub fn parameters(&self) -> &[f64] {
        self.machine.parameters()
    }

    /// Changes an input, in SI units. The next step ends with this value.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or the value is not finite.
    pub fn set_input(&mut self, name: &str, value: f64) -> Result<(), Diagnostic> {
        self.set_input_with_rate(name, value, 0.0)
    }

    /// Changes an input and its time derivative, both in SI units. The rate
    /// matters only if the model uses the derivative of the input.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or a number is not finite.
    pub fn set_input_with_rate(
        &mut self,
        name: &str,
        value: f64,
        rate: f64,
    ) -> Result<(), Diagnostic> {
        finite(name, value)?;
        finite(name, rate)?;
        let input = self.plan.inputs.iter().find(|input| input.name == name);
        let input = input.ok_or_else(|| {
            Diagnostic::error("unknown-name", format!("there is no input `{name}`"))
        })?;
        let symbols = self.machine.symbols_mut();
        symbols[input.symbol as usize] = value;
        if let Some(symbol) = input.rate {
            symbols[symbol as usize] = rate;
        }
        Ok(())
    }

    /// Makes the next step with backward Euler whatever the method is. This is
    /// useful with the trapezoidal rule after an input jumped.
    pub fn restart(&mut self) {
        self.broken = true;
    }

    /// Makes one step.
    pub fn step(&mut self) -> Status {
        let plan = Arc::clone(&self.plan);
        let settings = &plan.settings;
        let mut flags = Flags::default();
        self.steps += 1;
        #[allow(clippy::cast_precision_loss)]
        self.machine.set_time(plan.start + self.steps as f64 * settings.step);
        let mut smooth = settings.method == Method::Trapezoidal && !self.broken;
        self.broken = false;
        self.begin(&plan);
        let mut formula = Formula { length: settings.step, old: 0.0 };
        let mut singular = false;
        for _ in 0..settings.mode_iterations {
            // The rates from before belong to other conditions.
            smooth &= !self.machine.refresh(&self.codes.conditions, true);
            formula = if smooth {
                Formula { length: 0.5 * settings.step, old: 1.0 }
            } else {
                Formula { length: settings.step, old: 0.0 }
            };
            self.solve(&plan, formula, settings.newton_iterations);
            singular = self.solver.singular;
        }
        self.work.iterations +=
            u64::from(settings.mode_iterations) * u64::from(settings.newton_iterations);
        let open = self.machine.refresh(&self.codes.conditions, false);
        flags.set(Flags::CONDITIONS_OPEN, open);
        flags.set(Flags::SINGULAR, singular);
        let errors = self.errors(&plan, formula);
        // Also true for what is not a number.
        let converged = errors.correction <= settings.tolerance;
        flags.set(Flags::NOT_CONVERGED, !converged);
        flags.set(Flags::NOT_FINITE, !errors.finite);
        self.machine.define(&self.codes.definitions, &plan.defined);

        let mut violated = None;
        if let Some(events) = &plan.events {
            self.events(&plan, events, &mut flags, &mut violated);
        }
        self.machine.run(&self.codes.watch);
        for k in 0..self.codes.watch.len() {
            let holds = self.machine.result(&self.codes.watch, k) != 0.0;
            violated = if holds { violated } else { violated.or(Some(k)) };
        }
        flags.set(Flags::VIOLATED, violated.is_some());
        let symbols = self.machine.symbols();
        let finite = symbols.iter().fold(true, |all, value| all & value.is_finite());
        flags.set(Flags::NOT_FINITE, !finite);
        self.work.operations += symbols.len() as u64;
        let Errors { residual, worst, correction, .. } = errors;
        Status { flags, residual, worst, correction, violated }
    }

    // --- Solving

    /// Remembers values and rates from which a step begins.
    fn begin(&mut self, plan: &StepPlan) {
        let symbols = self.machine.symbols();
        for (k, integral) in plan.integrals.iter().enumerate() {
            self.values[k] = symbols[integral.value as usize];
            self.rates[k] = symbols[integral.rate as usize];
        }
    }

    /// Computes integrated variables from their rates.
    fn follow(&mut self, plan: &StepPlan, length: f64) {
        let symbols = self.machine.symbols_mut();
        for (integral, offset) in plan.integrals.iter().zip(&self.offsets) {
            symbols[integral.value as usize] = offset + length * symbols[integral.rate as usize];
        }
        self.work.operations += plan.integrals.len() as u64;
    }

    /// Iterates with Newton's method a fixed number of times.
    fn solve(&mut self, plan: &StepPlan, formula: Formula, iterations: u32) {
        for ((offset, value), rate) in self.offsets.iter_mut().zip(&self.values).zip(&self.rates) {
            *offset = value + formula.length * formula.old * rate;
        }
        self.work.operations += plan.integrals.len() as u64;
        self.follow(plan, formula.length);
        let rows = plan.equations.len();
        let mut powers = [1.0; MOST_INTEGRATIONS as usize + 1];
        for k in 1..powers.len() {
            powers[k] = powers[k - 1] * formula.length;
        }
        for _ in 0..iterations {
            let code = &self.codes.linearised;
            self.machine.run(code);
            for (k, equation) in plan.equations.iter().enumerate() {
                self.solver.right[k] = self.machine.result(code, k) * equation.scale;
            }
            self.solver.cells.fill(0.0);
            for entry in &plan.entries {
                let slope = self.machine.result(code, rows + entry.slope as usize);
                let length = powers[entry.integrations.min(MOST_INTEGRATIONS) as usize];
                self.solver.cells[entry.cell as usize] += slope * entry.factor * length;
            }
            self.work.operations += (rows + 2 * plan.entries.len()) as u64;
            self.solver.factor(&plan.elimination);
            self.solver.solve(&plan.elimination);
            let finite = self.solver.solution.iter().fold(true, |all, x| all & x.is_finite());
            let symbols = self.machine.symbols_mut();
            for (unknown, change) in plan.unknowns.iter().zip(&self.solver.solution) {
                let change = if finite { change * unknown.scale } else { 0.0 };
                symbols[unknown.symbol as usize] -= change;
            }
            self.work.operations += plan.unknowns.len() as u64;
            self.follow(plan, formula.length);
        }
    }

    /// What remains of the errors after a solution.
    fn errors(&mut self, plan: &StepPlan, formula: Formula) -> Errors {
        let code = &self.codes.residuals;
        self.machine.run(code);
        let (mut residual, mut worst, mut finite) = (0.0_f64, 0, true);
        for (k, equation) in plan.equations.iter().enumerate() {
            let error = self.machine.result(code, k) * equation.scale;
            self.solver.right[k] = error;
            finite &= error.is_finite();
            // An error that is not a number stays the worst.
            let larger = error.abs() > residual || (error.is_nan() && !residual.is_nan());
            (residual, worst) = if larger { (error.abs(), k) } else { (residual, worst) };
        }
        self.solver.solve(&plan.elimination);
        let symbols = self.machine.symbols();
        let mut correction = 0.0_f64;
        for (unknown, change) in plan.unknowns.iter().zip(&self.solver.solution) {
            let place = unknown.integrated.unwrap_or(unknown.symbol) as usize;
            let length = if unknown.integrated.is_some() { formula.length } else { 1.0 };
            let size = symbols[place].abs() + plan.symbols[place].nominal;
            let relative = (change * unknown.scale * length).abs() / size;
            correction =
                if relative > correction || relative.is_nan() { relative } else { correction };
        }
        self.work.operations += (plan.equations.len() + 3 * plan.unknowns.len()) as u64;
        let correction = if finite { correction } else { f64::INFINITY };
        Errors { residual, worst, correction, finite }
    }

    /// Whether the last solution is accurate enough. Not if an error is not a
    /// number.
    fn is_good(&mut self, plan: &StepPlan, formula: Formula) -> bool {
        self.errors(plan, formula).correction <= plan.settings.tolerance
    }

    // --- Events

    /// Handles what is due at the end of a step.
    fn events(
        &mut self,
        plan: &StepPlan,
        events: &EventPlan,
        flags: &mut Flags,
        violated: &mut Option<usize>,
    ) {
        let mut again = false;
        for _ in 0..plan.settings.event_iterations {
            self.machine.run(&self.codes.react);
            let due = self.machine.result(&self.codes.react, 0) != 0.0;
            for (k, check) in events.violations.iter().enumerate() {
                let place = 1 + events.targets.len() + k;
                let wrong = self.machine.result(&self.codes.react, place) != 0.0;
                *violated = if wrong { violated.or(Some(*check as usize)) } else { *violated };
            }
            // Without anything due, these are the old values.
            self.machine.assign(&self.codes.react, 1, &events.targets);
            save(&self.machine, &mut self.before);
            let active = due || again;
            self.broken |= active;
            let (good, open) = self.jump(plan);
            flags.set(Flags::JUMP_NOT_CONVERGED, active && !good);
            let overloaded = self.relieve(events, active);
            if !active {
                load(&mut self.machine, &self.before);
            }
            self.work.operations += self.before.len() as u64;
            again = active && (overloaded || open);
        }
        self.machine.run(&self.codes.react);
        let due = self.machine.result(&self.codes.react, 0) != 0.0;
        flags.set(Flags::EVENTS_OPEN, due || again);
    }

    /// Finds the values just after an event from those before it. Returns
    /// whether the solution is good and whether conditions still changed.
    ///
    /// Two very short steps of backward Euler follow each other. In the first,
    /// finite forces have no effect, and what remains is the balance of
    /// impulses. The second has no jump any more and gives the forces and rates
    /// after it. It also tells how far variables moved in the first by their
    /// ordinary rates, which is taken back.
    fn jump(&mut self, plan: &StepPlan) -> (bool, bool) {
        let settings = &plan.settings;
        let formula = Formula { length: JUMP * settings.step, old: 0.0 };
        self.begin(plan);
        let still = !self.search(plan, formula, settings.impulse_iterations);
        self.work.impulse_iterations +=
            u64::from(settings.mode_iterations) * u64::from(settings.impulse_iterations);
        // The check always runs, so that each step costs the same.
        let accurate = self.is_good(plan, formula);
        let landed = still && !self.solver.singular && accurate;
        self.begin(plan);
        self.spread(plan);
        let (settled, open) = self.settle(plan, formula);
        (landed && settled, open)
    }

    /// Solves repeatedly from the same old values, each time with the conditions
    /// that follow from the solution before. Returns whether they still change.
    ///
    /// Without this, a jump would use conditions from before it: when a switch
    /// opens, the current of a coil would find the diode beside it still
    /// blocking, and be lost.
    fn search(&mut self, plan: &StepPlan, formula: Formula, iterations: u32) -> bool {
        for _ in 0..plan.settings.mode_iterations {
            self.machine.refresh(&self.codes.conditions, true);
            self.solve(plan, formula, iterations);
        }
        self.machine.refresh(&self.codes.conditions, false)
    }

    /// Tells charts how large the forces of a jump are.
    fn spread(&mut self, plan: &StepPlan) {
        // The landed values must survive this.
        let symbols = self.machine.symbols_mut();
        for unknown in &plan.unknowns {
            let place = unknown.symbol as usize;
            let before = self.before[place];
            symbols[place] = before + (symbols[place] - before) * (JUMP / SPREAD);
        }
        self.machine.define(&self.codes.definitions, &plan.defined);
        if let Some(overload) = plan.events.as_ref().and_then(|events| events.overload.as_ref()) {
            self.machine.run(&self.codes.during);
            for (k, latch) in overload.latches.iter().enumerate() {
                let possible = self.machine.result(&self.codes.during, k);
                self.machine.latches_mut()[*latch as usize] = possible;
            }
        }
        self.work.operations += plan.unknowns.len() as u64;
    }

    /// Finds forces and rates after a jump.
    fn settle(&mut self, plan: &StepPlan, formula: Formula) -> (bool, bool) {
        let settings = &plan.settings;
        // Without the huge forces of the jump, whose rounding errors remain.
        let symbols = self.machine.symbols_mut();
        for unknown in &plan.unknowns {
            symbols[unknown.symbol as usize] = self.before[unknown.symbol as usize];
        }
        self.search(plan, formula, settings.newton_iterations);
        let accurate = self.is_good(plan, formula);
        let good = !self.solver.singular && accurate;
        let symbols = self.machine.symbols_mut();
        // From the last to the first, so that all rates are those just found.
        for (integral, value) in plan.integrals.iter().zip(&self.values).rev() {
            let moved = formula.length * symbols[integral.rate as usize];
            symbols[integral.value as usize] = value - moved;
        }
        self.work.operations += (plan.unknowns.len() + plan.integrals.len()) as u64;
        self.work.iterations +=
            u64::from(settings.mode_iterations) * u64::from(settings.newton_iterations);
        self.machine.define(&self.codes.definitions, &plan.defined);
        let open = self.machine.refresh(&self.codes.conditions, false);
        (good, open)
    }

    /// Lets charts leave modes that cannot bear the forces of a jump. The jump
    /// is then taken back, to be computed again in the new mode. Returns whether
    /// this happened, which it cannot if the round does not count.
    fn relieve(&mut self, events: &EventPlan, active: bool) -> bool {
        let Some(overload) = &events.overload else { return false };
        self.machine.run(&self.codes.decide);
        let overloaded = active && self.machine.result(&self.codes.decide, 0) != 0.0;
        for (k, latch) in overload.latches.iter().enumerate() {
            let taken = self.machine.result(&self.codes.decide, k + 1);
            self.machine.latches_mut()[*latch as usize] = if active { taken } else { 0.0 };
        }
        save(&self.machine, &mut self.after);
        load(&mut self.machine, &self.before);
        self.machine.run(&self.codes.follow);
        self.machine.assign(&self.codes.follow, 0, &overload.targets);
        if !overloaded {
            load(&mut self.machine, &self.after);
        }
        overloaded
    }
}

/// Copies symbols and held values.
fn save(machine: &Machine, to: &mut [f64]) {
    let (symbols, held) = to.split_at_mut(machine.symbols().len());
    symbols.copy_from_slice(machine.symbols());
    held.copy_from_slice(machine.held());
}

fn load(machine: &mut Machine, from: &[f64]) {
    let (symbols, held) = from.split_at(machine.symbols().len());
    machine.symbols_mut().copy_from_slice(symbols);
    machine.held_mut().copy_from_slice(held);
}

fn finite(name: &str, value: f64) -> Result<(), Diagnostic> {
    if value.is_finite() {
        return Ok(());
    }
    Err(Diagnostic::error(
        "invalid-value",
        format!("`{name}` must be a finite number, not {value}"),
    ))
}
