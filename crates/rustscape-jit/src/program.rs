//! A translated listing: native functions, and tables and host functions
//! between them.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rustscape_compile::Host;
use rustscape_compile::native::{Cost, Listing, Native, Operand, Step};
use rustscape_ir::{HostId, MAX_AXES};

use crate::memory::Code;
use crate::schedule::Rooms;

/// One thing to do.
#[derive(Debug)]
pub(crate) enum Task {
    /// Runs the native function with this number.
    Native(usize),
    /// Computes a step and stores it at a place.
    Step(Step, u32),
    /// Copies a number of the memory from one place to another.
    Copy(u32, u32),
}

/// A share of the memory that may be used. Giving it up returns it.
#[derive(Debug)]
pub(crate) struct Share {
    pub used: Arc<AtomicUsize>,
    pub bytes: usize,
}

impl Drop for Share {
    fn drop(&mut self) {
        self.used.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

#[derive(Debug)]
pub(crate) struct Program {
    pub code: Option<Code>,
    pub tasks: Vec<Task>,
    /// The tables; the steps are in `tasks`.
    pub listing: Listing,
    pub rooms: Rooms,
    /// Without the memory, which `share` knows.
    pub cost: Cost,
    pub share: Share,
}

impl Native for Program {
    fn room(&self) -> usize {
        self.rooms.memory
    }

    fn run(&self, given: &[&[f64]], memory: &mut [f64], host: Option<Host>) {
        // Most programs are one function, and some take only a few nanoseconds.
        if let ([Task::Native(function)], Some(code)) = (&self.tasks[..], &self.code) {
            code.run(*function, given, memory);
        } else {
            self.run_tasks(given, memory, host);
        }
    }

    fn cost(&self) -> Cost {
        Cost { bytes: self.share.bytes, ..self.cost }
    }
}

impl Program {
    #[inline(never)]
    fn run_tasks(&self, given: &[&[f64]], memory: &mut [f64], host: Option<Host>) {
        for task in &self.tasks {
            match task {
                Task::Native(function) => {
                    if let Some(code) = &self.code {
                        code.run(*function, given, memory);
                    }
                }
                Task::Copy(from, to) => memory[*to as usize] = memory[*from as usize],
                Task::Step(step, place) => {
                    memory[*place as usize] = self.compute(step, given, memory, host);
                }
            }
        }
    }

    fn compute(&self, step: &Step, given: &[&[f64]], memory: &[f64], host: Option<Host>) -> f64 {
        let get = |operand: &Operand| match operand {
            Operand::Given(list, k) => given[*list as usize][*k as usize],
            Operand::Place(place) => memory[*place as usize],
            Operand::Constant(value) => *value,
            // `Jit::compile` replaced these by places.
            Operand::Step(_) => f64::NAN,
        };
        let gather = |list: &[Operand]| {
            let mut point = [0.0; MAX_AXES];
            point.iter_mut().zip(list).for_each(|(x, operand)| *x = get(operand));
            point
        };
        match step {
            Step::Lookup(table, partial, list) => {
                self.listing.tables[*table as usize].evaluate(*partial, &gather(list)[..list.len()])
            }
            Step::Inside(table, list) => {
                let point = gather(list);
                f64::from(self.listing.tables[*table as usize].contains(&point[..list.len()]))
            }
            Step::Call(function, list) => {
                call(host, *function, &list.iter().map(get).collect::<Vec<_>>())
            }
            Step::CallDifference(function, position, list) => {
                let mut arguments: Vec<f64> = list.iter().map(get).collect();
                let center = arguments[*position];
                let step = f64::EPSILON.cbrt() * center.abs().max(1.0);
                let (above, below) = (center + step, center - step);
                arguments[*position] = above;
                let high = call(host, *function, &arguments);
                arguments[*position] = below;
                (high - call(host, *function, &arguments)) / (above - below)
            }
            Step::Draw(draw, list) => draw.evaluate(&list.iter().map(get).collect::<Vec<_>>()),
            Step::Unary(..) | Step::Binary(..) | Step::Select(..) => f64::NAN,
        }
    }
}

fn call(host: Option<Host>, function: HostId, arguments: &[f64]) -> f64 {
    host.map_or(f64::NAN, |host| host(function, arguments))
}
