//! Runs the programs of a plan.
//!
//! All numbers live in one list, and every operand becomes a position in it. So
//! an operation is a few memory accesses, and nothing is copied or allocated.

mod native;

use std::collections::HashMap;

use rustscape_compile::native::Fast;
use rustscape_ir::{BinaryOp, MAX_AXES, Number, Partial, Table, UnaryOp};

use crate::plan::StepPlan;
use crate::program::{Operand, Operation, Program, index};

/// Up to as many coordinates as a table can have.
type Point = ([u32; MAX_AXES], usize);

/// An [`Operation`] with positions in the memory.
#[derive(Debug, Clone, Copy)]
enum Step {
    Unary(UnaryOp, u32),
    Binary(BinaryOp, u32, u32),
    Select(u32, u32, u32),
    Lookup(u32, Partial, Point),
    Inside(u32, Point),
}

/// A program with positions in the memory.
#[derive(Debug, Clone, Default)]
pub(crate) struct Code {
    steps: Vec<Step>,
    results: Vec<u32>,
    /// Used instead of the steps.
    fast: Fast,
}

impl Code {
    /// Number of results.
    pub fn len(&self) -> usize {
        self.results.len()
    }
}

/// Where each kind of number begins in the memory.
#[derive(Debug, Clone, Copy)]
struct Layout {
    symbols: usize,
    latches: usize,
    parameters: usize,
    held: usize,
    work: usize,
    constants: usize,
}

/// Places constants while programs are translated.
struct Linker {
    layout: Layout,
    constants: Vec<f64>,
    known: HashMap<u64, u32>,
}

impl Linker {
    fn place(&mut self, operand: Operand) -> u32 {
        let layout = self.layout;
        match operand {
            Operand::Time => 0,
            Operand::Symbol(k) => index(layout.symbols) + k,
            Operand::Latch(k) => index(layout.latches) + k,
            Operand::Parameter(k) => index(layout.parameters) + k,
            Operand::Held(k) => index(layout.held) + k,
            Operand::Work(k) => index(layout.work) + k,
            Operand::Constant(value) => {
                let next = layout.constants + self.constants.len();
                *self.known.entry(value.to_bits()).or_insert_with(|| {
                    self.constants.push(value);
                    index(next)
                })
            }
        }
    }

    fn point(&mut self, point: &[Operand]) -> Point {
        let mut places = [0; MAX_AXES];
        for (place, operand) in places.iter_mut().zip(point) {
            *place = self.place(*operand);
        }
        (places, point.len().min(MAX_AXES))
    }

    fn link(&mut self, program: &Program) -> Code {
        let steps = program.operations.iter().map(|operation| match operation {
            Operation::Unary(op, a) => Step::Unary(*op, self.place(*a)),
            Operation::Binary(op, a, b) => Step::Binary(*op, self.place(*a), self.place(*b)),
            Operation::Select(c, a, b) => {
                Step::Select(self.place(*c), self.place(*a), self.place(*b))
            }
            Operation::Lookup { table, partial, point } => {
                Step::Lookup(*table, *partial, self.point(point))
            }
            Operation::Inside { table, point } => Step::Inside(*table, self.point(point)),
        });
        let steps = steps.collect();
        let results = program.results.iter().map(|result| self.place(*result)).collect();
        Code { steps, results, fast: Fast::default() }
    }
}

/// The programs of a plan, ready to run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Codes {
    pub conditions: Code,
    pub residuals: Code,
    pub linearised: Code,
    pub definitions: Code,
    pub watch: Code,
    pub react: Code,
    pub during: Code,
    pub decide: Code,
    pub follow: Code,
}

/// The numbers of a run.
#[derive(Debug, Clone)]
pub(crate) struct Machine {
    memory: Vec<f64>,
    layout: Layout,
    tables: Vec<Table>,
    /// Holds results until all of them are known.
    buffer: Vec<f64>,
    /// Number of operations so far.
    pub operations: u64,
}

impl Machine {
    /// Prepares the programs and the memory with the values at the start.
    pub fn new(plan: &StepPlan) -> (Self, Codes) {
        let programs = plan.programs();
        let work = programs.iter().map(|program| program.operations.len()).max().unwrap_or(0);
        let most = programs.iter().map(|program| program.results.len()).max().unwrap_or(0);
        let symbols = 1;
        let latches = symbols + plan.symbols.len();
        let parameters = latches + plan.latches.len();
        let held = parameters + plan.parameters.len();
        let layout = Layout {
            symbols,
            latches,
            parameters,
            held,
            work: held + plan.held.len(),
            constants: held + plan.held.len() + work,
        };
        let mut linker = Linker { layout, constants: Vec::new(), known: HashMap::new() };
        let mut codes = Codes {
            conditions: linker.link(&plan.conditions),
            residuals: linker.link(&plan.residuals),
            linearised: linker.link(&plan.linearised),
            definitions: linker.link(&plan.definitions),
            watch: linker.link(&plan.watch),
            ..Codes::default()
        };
        if let Some(events) = &plan.events {
            codes.react = linker.link(&events.react);
            if let Some(overload) = &events.overload {
                codes.during = linker.link(&overload.during);
                codes.decide = linker.link(&overload.decide);
                codes.follow = linker.link(&overload.follow);
            }
        }
        let mut memory = vec![plan.start];
        memory.extend(plan.symbols.iter().map(|symbol| symbol.first));
        memory.extend(&plan.latches);
        memory.extend(plan.parameters.iter().map(|(_, value)| *value));
        memory.extend(&plan.held);
        memory.resize(layout.constants, 0.0);
        memory.extend(linker.constants);
        let (tables, buffer) = (plan.tables.clone(), vec![0.0; most]);
        (Self { memory, layout, tables, buffer, operations: 0 }, codes)
    }

    /// Prepares a program that is a part of one of those of the plan.
    pub fn link(&mut self, program: &Program) -> Code {
        let constants = self.memory.split_off(self.layout.constants);
        let known = constants.iter().zip(index(self.layout.constants)..);
        let known = known.map(|(value, place)| (value.to_bits(), place)).collect();
        let mut linker = Linker { layout: self.layout, constants, known };
        let code = linker.link(program);
        self.memory.extend(linker.constants);
        code
    }

    pub fn time(&self) -> f64 {
        self.memory[0]
    }

    pub fn set_time(&mut self, time: f64) {
        self.memory[0] = time;
    }

    pub fn symbols(&self) -> &[f64] {
        &self.memory[self.layout.symbols..self.layout.latches]
    }

    pub fn symbols_mut(&mut self) -> &mut [f64] {
        &mut self.memory[self.layout.symbols..self.layout.latches]
    }

    pub fn latches_mut(&mut self) -> &mut [f64] {
        &mut self.memory[self.layout.latches..self.layout.parameters]
    }

    pub fn parameters(&self) -> &[f64] {
        &self.memory[self.layout.parameters..self.layout.held]
    }

    pub fn parameters_mut(&mut self) -> &mut [f64] {
        &mut self.memory[self.layout.parameters..self.layout.held]
    }

    pub fn held(&self) -> &[f64] {
        &self.memory[self.layout.held..self.layout.work]
    }

    pub fn held_mut(&mut self) -> &mut [f64] {
        &mut self.memory[self.layout.held..self.layout.work]
    }

    /// Computes the results of a program.
    pub fn run(&mut self, code: &Code) {
        if let Some(native) = &code.fast.0 {
            native.run(&[], &mut self.memory, None);
            self.operations += code.steps.len() as u64;
            return;
        }
        let memory = &mut self.memory;
        let tables = &self.tables;
        for (target, step) in (self.layout.work..).zip(&code.steps) {
            let get = |place: u32| memory[place as usize];
            let value = match *step {
                Step::Unary(op, a) => get(a).unary(op),
                Step::Binary(op, a, b) => get(a).binary(op, get(b)),
                Step::Select(c, a, b) => {
                    let (a, b) = (get(a), get(b));
                    if get(c) == 0.0 { b } else { a }
                }
                Step::Lookup(table, partial, (places, count)) => {
                    let point = places.map(get);
                    tables[table as usize].evaluate(partial, &point[..count])
                }
                Step::Inside(table, (places, count)) => {
                    let point = places.map(get);
                    f64::from(u8::from(tables[table as usize].contains(&point[..count])))
                }
            };
            memory[target] = value;
            self.operations += 1;
        }
    }

    /// One result of the program that ran last.
    pub fn result(&self, code: &Code, position: usize) -> f64 {
        self.memory[code.results[position] as usize]
    }

    /// Keeps the results of the program that ran last, from position `first` on.
    /// They can be the very values that are about to change.
    fn keep(&mut self, code: &Code, first: usize) {
        for (value, place) in self.buffer.iter_mut().zip(&code.results[first..]) {
            *value = self.memory[*place as usize];
        }
    }

    /// Runs a program and gives its results to symbols.
    pub fn define(&mut self, code: &Code, symbols: &[u32]) {
        self.run(code);
        self.keep(code, 0);
        for (symbol, value) in symbols.iter().zip(&self.buffer) {
            self.memory[self.layout.symbols + *symbol as usize] = *value;
        }
        self.operations += symbols.len() as u64;
    }

    /// Gives results from position `first` on to symbols and latches.
    pub fn assign(&mut self, code: &Code, first: usize, targets: &[Operand]) {
        self.keep(code, first);
        for (target, value) in targets.iter().zip(&self.buffer) {
            let place = match target {
                Operand::Symbol(k) => self.layout.symbols + *k as usize,
                Operand::Latch(k) => self.layout.latches + *k as usize,
                // Plans have no other targets.
                _ => continue,
            };
            self.memory[place] = *value;
        }
        self.operations += targets.len() as u64;
    }

    /// Computes some of the conditions and holds them. Returns whether any of them
    /// changed.
    pub fn hold(&mut self, code: &Code, places: &[u32]) -> bool {
        self.run(code);
        self.keep(code, 0);
        let mut changed = false;
        for (place, new) in places.iter().zip(&self.buffer) {
            let old = &mut self.memory[self.layout.held + *place as usize];
            changed |= !(*old == *new || (old.is_nan() && new.is_nan()));
            *old = *new;
        }
        self.operations += places.len() as u64;
        changed
    }

    /// Computes the conditions again. Returns whether any of them changed. They
    /// are kept only if `store` is set.
    pub fn refresh(&mut self, code: &Code, store: bool) -> bool {
        self.run(code);
        self.keep(code, 0);
        let mut changed = false;
        let own = &mut self.memory[self.layout.held..self.layout.work];
        for (old, new) in own.iter_mut().zip(&self.buffer) {
            // What is not a number stays so.
            let same = *old == *new || (old.is_nan() && new.is_nan());
            changed |= !same;
            *old = if store { *new } else { *old };
        }
        self.operations += code.len() as u64;
        changed
    }
}
