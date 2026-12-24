//! Solves the parts of a split plan one after the other.

use std::sync::Arc;

use rustscape_compile::native::{Acceleration, Accelerator};

use super::{Aim, Attempt, Errors, Formula, Stepper};
use crate::cache::{Cache, Place};
use crate::machine::{Code, Machine};
use crate::plan::{MOST_INTEGRATIONS, StepPlan};
use crate::program::Operand;
use crate::solver::Solver;
use crate::split::{Part, SplitPlan};

/// What a part needs to run.
#[derive(Debug, Clone)]
struct Own {
    conditions: Code,
    residuals: Code,
    linearised: Code,
    solver: Solver,
    cache: Option<Cache>,
    /// Where the factors of the last matrix are, if not in the solver.
    slot: Option<usize>,
    singular: bool,
}

/// All parts of a plan.
#[derive(Debug, Clone)]
pub(super) struct Parts {
    pub split: Arc<SplitPlan>,
    own: Vec<Own>,
    conditions: Code,
    /// The continued values.
    assumed: Vec<f64>,
    pub found: u64,
    pub computed: u64,
}

impl Parts {
    pub fn new(split: Arc<SplitPlan>, machine: &mut Machine) -> Self {
        let own = split.parts.iter().map(|part| {
            let lengths = split.lengths.len();
            let complete = part.is_complete(lengths).then_some(lengths);
            let slots = part.slots as usize;
            Own {
                conditions: machine.link(&part.conditions),
                residuals: machine.link(&part.residuals),
                linearised: machine.link(&part.linearised),
                solver: Solver::new(&part.elimination),
                cache: (slots > 0)
                    .then(|| Cache::new(&part.elimination, part.keys.len(), slots, complete)),
                slot: None,
                singular: false,
            }
        });
        let own = own.collect();
        let conditions = machine.link(&split.conditions);
        let assumed = vec![0.0; split.continued.len()];
        let mut parts = Self { split, own, conditions, assumed, found: 0, computed: 0 };
        parts.fill(machine);
        parts
    }

    /// Runs all programs as native code where possible.
    pub fn accelerate(
        &mut self,
        machine: &Machine,
        accelerator: &dyn Accelerator,
        account: &mut Acceleration,
    ) {
        machine.accelerate(&mut self.conditions, accelerator, account);
        for own in &mut self.own {
            for code in [&mut own.conditions, &mut own.residuals, &mut own.linearised] {
                machine.accelerate(code, accelerator, account);
            }
        }
    }

    /// The memory for factors in bytes.
    pub fn bytes(&self) -> usize {
        self.own.iter().filter_map(|own| own.cache.as_ref()).map(Cache::bytes).sum()
    }

    pub fn operations(&self) -> u64 {
        self.own.iter().map(|own| own.solver.operations).sum()
    }

    /// Forgets all factors, because a parameter changed.
    pub fn clear(&mut self) {
        self.own.iter_mut().filter_map(|own| own.cache.as_mut()).for_each(Cache::clear);
    }

    /// Computes the factors of all modes where there is room for all of them.
    fn fill(&mut self, machine: &mut Machine) {
        let split = Arc::clone(&self.split);
        for (part, own) in split.parts.iter().zip(&mut self.own) {
            if !part.is_complete(split.lengths.len()) {
                continue;
            }
            let held = machine.held().to_vec();
            for mode in 0..part.modes.unwrap_or(0) {
                for (bit, key) in part.keys.iter().enumerate() {
                    if let Operand::Held(k) = key {
                        machine.held_mut()[*k as usize] = f64::from((mode >> bit) & 1);
                    }
                }
                for (which, length) in split.lengths.iter().enumerate() {
                    own.linearise(part, machine, (which, *length));
                }
            }
            machine.held_mut().copy_from_slice(&held);
            own.solver.operations = 0;
        }
        machine.operations = 0;
    }

    /// Solves all parts in order. Where one needs an integrated variable that a
    /// later one determines, the variable is continued with its rate.
    pub fn attempt(&mut self, run: &mut Stepper, aim: Aim) -> Attempt {
        let split = Arc::clone(&self.split);
        let plan = &*split.plan;
        if !split.continued.is_empty() {
            run.offset(plan, aim.formula(aim.smooth));
            run.follow(plan, aim.formula(aim.smooth).length);
            for (assumed, symbol) in self.assumed.iter_mut().zip(&split.continued) {
                *assumed = run.machine.symbols()[*symbol as usize];
            }
        }
        let mut all = Attempt {
            errors: Errors::NONE,
            singular: false,
            open: false,
            deviation: 0.0,
            iterations: 0,
        };
        // A change of a condition moves the parts after it too, and the trapezoidal
        // rule would make fast ones of them oscillate.
        let mut smooth = aim.smooth;
        for (part, own) in split.parts.iter().zip(&mut self.own) {
            // Its own search starts from the old values, as without a split.
            let symbols = run.machine.symbols_mut();
            for k in &part.integrals {
                symbols[plan.integrals[*k as usize].value as usize] = run.values[*k as usize];
            }
            let (modes, iterations) = part.solutions(&plan.settings, aim.iterations);
            let mut formula = aim.formula(smooth);
            for _ in 0..modes {
                smooth &= !run.machine.hold(&own.conditions, &part.held);
                formula = aim.formula(smooth);
                Own::offset(plan, part, run, formula);
                for _ in 0..iterations {
                    let found = own.improve(&split, part, run, formula);
                    self.found += u64::from(found);
                    self.computed += u64::from(!found);
                }
            }
            all.iterations += u64::from(modes) * u64::from(iterations);
            all.singular |= own.singular;
            all.errors.add(own.errors(plan, part, run, formula));
        }
        // Before the last look at all conditions, those that no part needs.
        run.machine.hold(&self.conditions, &split.held);
        all.open = run.machine.refresh(&run.codes.conditions, false);
        for (assumed, symbol) in self.assumed.iter().zip(&split.continued) {
            let value = run.machine.symbols()[*symbol as usize];
            let size = value.abs() + plan.symbols[*symbol as usize].nominal;
            let off = (value - assumed).abs() / size;
            all.deviation = if off > all.deviation || off.is_nan() { off } else { all.deviation };
        }
        run.work.operations += self.assumed.len() as u64;
        all
    }
}

impl Own {
    /// Prepares the formula for the integrals of a part.
    fn offset(plan: &StepPlan, part: &Part, run: &mut Stepper, formula: Formula) {
        for k in part.integrals.iter().map(|k| *k as usize) {
            run.offsets[k] = run.values[k] + formula.length * formula.old * run.rates[k];
        }
        run.work.operations += part.integrals.len() as u64;
        Self::follow(plan, part, run, formula.length);
    }

    /// Computes the integrated variables of a part from their rates.
    fn follow(plan: &StepPlan, part: &Part, run: &mut Stepper, length: f64) {
        let symbols = run.machine.symbols_mut();
        for k in part.integrals.iter().map(|k| *k as usize) {
            let integral = plan.integrals[k];
            symbols[integral.value as usize] =
                run.offsets[k] + length * symbols[integral.rate as usize];
        }
        run.work.operations += part.integrals.len() as u64;
    }

    /// One iteration of Newton's method. Returns whether the factors were found in
    /// memory.
    fn improve(
        &mut self,
        split: &SplitPlan,
        part: &Part,
        run: &mut Stepper,
        formula: Formula,
    ) -> bool {
        let plan = &*split.plan;
        let machine = &mut run.machine;
        let which = split.lengths.iter().position(|length| *length == formula.length).unwrap_or(0);
        self.slot = None;
        if let Some(cache) = &mut self.cache
            && let Place::Found(slot) = cache.find(&key(part, which, machine))
        {
            self.slot = Some(slot);
        }
        let found = self.slot.is_some();
        let code = if found {
            machine.run(&self.residuals);
            &self.residuals
        } else {
            self.linearise(part, machine, (which, formula.length));
            &self.linearised
        };
        for (k, row) in part.equations.iter().enumerate() {
            self.solver.right[k] = machine.result(code, k) * plan.equations[*row as usize].scale;
        }
        self.solve(part);
        let solution = &self.solver.solution;
        let finite = solution.iter().fold(true, |all, x| all & x.is_finite());
        let symbols = machine.symbols_mut();
        for (column, change) in part.unknowns.iter().zip(solution) {
            let unknown = &plan.unknowns[*column as usize];
            let change = if finite { change * unknown.scale } else { 0.0 };
            symbols[unknown.symbol as usize] -= change;
        }
        run.work.operations += (part.equations.len() + part.unknowns.len()) as u64;
        Self::follow(plan, part, run, formula.length);
        found
    }

    /// Fills and factors the matrix, and keeps the factors if there is room.
    fn linearise(&mut self, part: &Part, machine: &mut Machine, (which, length): (usize, f64)) {
        machine.run(&self.linearised);
        self.solver.cells.fill(0.0);
        for entry in &part.entries {
            let slope =
                machine.result(&self.linearised, part.equations.len() + entry.slope as usize);
            let length = length.powi(entry.integrations.min(MOST_INTEGRATIONS).cast_signed());
            self.solver.cells[entry.cell as usize] += slope * entry.factor * length;
        }
        machine.operations += 2 * part.entries.len() as u64;
        self.solver.factor(&part.elimination);
        self.singular = self.solver.singular;
        if let Some(cache) = &mut self.cache {
            let key = key(part, which, machine);
            if let Place::Free(slot) = cache.find(&key) {
                let factors = (&*self.solver.cells, &*self.solver.reflections);
                cache.store(slot, key, factors, self.singular);
            }
        }
    }

    /// Solves for the right side with the factors of the last matrix.
    fn solve(&mut self, part: &Part) {
        if let (Some(cache), Some(slot)) = (&self.cache, self.slot) {
            let (cells, reflections, singular) = cache.factors(slot);
            self.solver.solve_with(&part.elimination, cells, reflections);
            self.singular = singular;
        } else {
            self.solver.solve(&part.elimination);
        }
    }

    /// What remains of the errors of a part.
    fn errors(
        &mut self,
        plan: &StepPlan,
        part: &Part,
        run: &mut Stepper,
        formula: Formula,
    ) -> Errors {
        run.machine.run(&self.residuals);
        let mut errors = Errors::NONE;
        for (k, row) in part.equations.iter().map(|row| *row as usize).enumerate() {
            let error = run.machine.result(&self.residuals, k) * plan.equations[row].scale;
            self.solver.right[k] = error;
            errors.see(error, row);
        }
        self.solve(part);
        let symbols = run.machine.symbols();
        for (column, change) in part.unknowns.iter().zip(&self.solver.solution) {
            errors.correct(plan, *column as usize, *change, symbols, formula.length);
        }
        run.work.operations += (part.equations.len() + 3 * part.unknowns.len()) as u64;
        errors.finish()
    }
}

/// What decides which matrix a part has.
fn key<'a>(
    part: &'a Part,
    which: usize,
    machine: &'a Machine,
) -> impl Iterator<Item = u64> + Clone + 'a {
    let value = |key: &Operand| match key {
        Operand::Held(k) => machine.held()[*k as usize].to_bits(),
        Operand::Symbol(k) => machine.symbols()[*k as usize].to_bits(),
        _ => 0,
    };
    std::iter::once(which as u64).chain(part.keys.iter().map(value))
}
