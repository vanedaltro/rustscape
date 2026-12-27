//! Shares the instructions of a large tape out to several threads.
//!
//! Each part computes some of the results with all that they need. What several
//! of them need is computed several times, so that no thread waits for another.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_compile::native::{Acceleration, Accelerator};

use super::{Inputs, Instruction, Tape, number};
use crate::crew::Crew;

/// The fewest instructions that are worth waking a thread for.
const WORTH: usize = 8_000;

/// Some of the results of a tape. All its inputs are symbols, and only those that
/// it needs, so that a short tape takes no longer in a large model.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Part {
    tape: Tape,
    /// The register of the whole tape for each symbol.
    given: Vec<u32>,
}

/// Room that goes to a thread and back.
#[derive(Debug, Default)]
struct Room {
    given: Vec<f64>,
    work: Vec<f64>,
    results: Vec<f64>,
}

/// The parts of a tape and who computes them.
#[derive(Debug, Clone)]
pub(super) struct Shares {
    crew: Arc<Crew>,
    parts: Vec<Arc<Part>>,
    rooms: Arc<Mutex<Vec<Vec<Room>>>>,
}

/// Does not count when tapes are compared, because it does the same.
#[derive(Debug, Clone, Default)]
pub(super) struct Shared(pub Option<Box<Shares>>);

impl PartialEq for Shared {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Instruction {
    /// The registers that it reads.
    fn reads(&self, tape: &Tape) -> Vec<u32> {
        let axes = |table: u32| tape.tables[table as usize].axes().len();
        match self {
            Self::Unary(_, a) => vec![*a],
            Self::Binary(_, a, b) => vec![*a, *b],
            Self::Select(c, a, b) => vec![*c, *a, *b],
            Self::Lookup(table, _, list) | Self::Inside(table, list) => {
                list[..axes(*table)].to_vec()
            }
            Self::Call(_, list) | Self::CallDifference(_, _, list) | Self::Draw(_, list) => {
                list.to_vec()
            }
        }
    }

    /// The same with other registers and tables.
    fn moved(
        &self,
        tape: &Tape,
        to: impl Fn(u32) -> u32,
        mut table: impl FnMut(u32) -> u32,
    ) -> Self {
        let all = |list: &[u32]| list.iter().map(|register| to(*register)).collect();
        let point = |name: u32, list: &[u32; super::MAX_AXES]| {
            let mut moved = [0; super::MAX_AXES];
            let count = tape.tables[name as usize].axes().len();
            for (moved, register) in moved.iter_mut().zip(&list[..count]) {
                *moved = to(*register);
            }
            moved
        };
        match self {
            Self::Unary(op, a) => Self::Unary(*op, to(*a)),
            Self::Binary(op, a, b) => Self::Binary(*op, to(*a), to(*b)),
            Self::Select(c, a, b) => Self::Select(to(*c), to(*a), to(*b)),
            Self::Lookup(name, partial, list) => {
                Self::Lookup(table(*name), *partial, point(*name, list))
            }
            Self::Inside(name, list) => Self::Inside(table(*name), point(*name, list)),
            Self::Call(host, list) => Self::Call(*host, all(list)),
            Self::CallDifference(host, index, list) => {
                Self::CallDifference(*host, *index, all(list))
            }
            Self::Draw(draw, list) => Self::Draw(*draw, all(list)),
        }
    }
}

impl Tape {
    /// Lets the threads of a crew compute this tape from now on, if it is large
    /// enough. Functions of the host stay on the thread that owns them, and native
    /// code is so quick that sharing it does not pay.
    pub(crate) fn share(&mut self, crew: &Arc<Crew>) {
        self.shared.0 = None;
        let calls =
            |i: &Instruction| matches!(i, Instruction::Call(..) | Instruction::CallDifference(..));
        let count = crew.threads().min(self.instructions.len() / WORTH);
        if count < 2 || self.fast.0.is_some() || self.instructions.iter().any(calls) {
            return;
        }
        let ranges = self.divide(count);
        let parts: Vec<Arc<Part>> =
            ranges.into_iter().map(|range| Arc::new(self.part(range))).collect();
        // Parts that compute the same are no help.
        let longest = parts.iter().map(|part| part.tape.instructions.len()).max();
        if parts.len() < 2 || longest.is_none_or(|most| 4 * most > 3 * self.instructions.len()) {
            return;
        }
        let shares = Shares { crew: Arc::clone(crew), parts, rooms: Arc::default() };
        self.shared.0 = Some(Box::new(shares));
    }

    /// Ranges of results with about the same number of instructions.
    fn divide(&self, count: usize) -> Vec<std::ops::Range<usize>> {
        let first = self.given();
        // The range that has needed an instruction last.
        let mut user = vec![usize::MAX; self.instructions.len()];
        let most = self.instructions.len().div_ceil(count);
        let (mut ranges, mut start, mut own) = (Vec::new(), 0, 0);
        for (position, output) in self.outputs.iter().enumerate() {
            let mut pending = vec![*output];
            while let Some(register) = pending.pop() {
                let Some(k) = (register as usize).checked_sub(first) else { continue };
                if std::mem::replace(&mut user[k], ranges.len()) != ranges.len() {
                    own += 1;
                    pending.extend(self.instructions[k].reads(self));
                }
            }
            if own >= most && ranges.len() + 1 < count {
                ranges.push(start..position + 1);
                (start, own) = (position + 1, 0);
            }
        }
        if start < self.outputs.len() {
            ranges.push(start..self.outputs.len());
        }
        ranges
    }

    /// All results of a tape that reads only a few of its inputs.
    pub(crate) fn narrow(&self) -> Part {
        self.part(0..self.outputs.len())
    }

    fn part(&self, range: std::ops::Range<usize>) -> Part {
        let first = self.given();
        let constants = first - self.constants.len();
        let outputs = &self.outputs[range];
        let mut needed = vec![false; self.registers()];
        let mut pending = outputs.to_vec();
        while let Some(register) = pending.pop() {
            let k = register as usize;
            if !std::mem::replace(&mut needed[k], true) && k >= first {
                pending.extend(self.instructions[k - first].reads(self));
            }
        }
        let list = |range: std::ops::Range<usize>| -> Vec<usize> {
            range.filter(|k| needed[*k]).collect()
        };
        let (given, fixed, steps) =
            (list(0..constants), list(constants..first), list(first..self.registers()));
        // The time has a register in every tape.
        let own = given.iter().chain(&fixed).chain(&steps);
        let places: HashMap<u32, u32> =
            own.enumerate().map(|(place, k)| (number(*k), number(place + 1))).collect();
        let to = |register: u32| places[&register];
        let (mut tables, mut known) = (Vec::new(), HashMap::new());
        let mut table = |name: u32| {
            *known.entry(name).or_insert_with(|| {
                tables.push(self.tables[name as usize].clone());
                number(tables.len() - 1)
            })
        };
        let instructions = steps
            .iter()
            .map(|k| self.instructions[k - first].moved(self, to, &mut table))
            .collect();
        let tape = Self {
            symbols: given.len(),
            parameters: 0,
            fixed: 0,
            constants: fixed.iter().map(|k| self.constants[k - constants]).collect(),
            instructions,
            outputs: outputs.iter().map(|register| to(*register)).collect(),
            tables,
            fast: super::Fast::default(),
            shared: Shared::default(),
        };
        Part { tape, given: given.into_iter().map(number).collect() }
    }
}

impl Shares {
    /// Computes all results.
    pub fn run(&self, inputs: &Inputs, results: &mut Vec<f64>) {
        let known = self.rooms.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let mut rooms = known.unwrap_or_default();
        rooms.resize_with(self.parts.len(), Room::default);
        let mut own = rooms.pop().unwrap_or_default();
        let (last, others) = self.parts.split_last().expect("there are parts");
        let gather = |part: &Part, room: &mut Room| {
            room.given.clear();
            room.given.extend(part.given.iter().map(|register| given(inputs, *register)));
        };
        let jobs = others.iter().zip(rooms).map(|(part, mut room)| {
            gather(part, &mut room);
            let part = Arc::clone(part);
            move || {
                part.run(&mut room);
                room
            }
        });
        let ((), mut rooms) = self.crew.share(jobs, || {
            gather(last, &mut own);
            last.run(&mut own);
        });
        rooms.push(own);
        results.clear();
        for room in &rooms {
            results.extend_from_slice(&room.results);
        }
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner).push(rooms);
    }
}

/// The input that a register of a whole tape holds.
fn given(inputs: &Inputs, register: u32) -> f64 {
    let symbols = 1 + inputs.symbols.len();
    let parameters = symbols + inputs.parameters.len();
    match register as usize {
        0 => inputs.time,
        k if k < symbols => inputs.symbols[k - 1],
        k if k < parameters => inputs.parameters[k - symbols],
        k => inputs.fixed[k - parameters],
    }
}

impl Part {
    /// Whether a symbol of the whole tape is needed.
    pub fn reads(&self, symbol: usize) -> bool {
        self.given.binary_search(&number(1 + symbol)).is_ok()
    }

    pub fn accelerate(&mut self, accelerator: &dyn Accelerator, account: &mut Acceleration) {
        self.tape.accelerate(accelerator, account);
    }

    /// Computes the results from the inputs of the whole tape.
    pub fn run_alone(&self, inputs: &Inputs, work: &mut Vec<f64>, results: &mut Vec<f64>) {
        let own: Vec<f64> = self.given.iter().map(|k| given(inputs, *k)).collect();
        let inputs = Inputs { time: 0.0, symbols: &own, parameters: &[], fixed: &[], ..*inputs };
        self.tape.run(&inputs, work, results);
    }

    fn run(&self, room: &mut Room) {
        let inputs =
            Inputs { time: 0.0, symbols: &room.given, parameters: &[], fixed: &[], host: None };
        self.tape.run(&inputs, &mut room.work, &mut room.results);
    }
}

#[cfg(test)]
mod tests {
    use rustscape_ir::{BinaryOp, ExprId, Graph, ParameterId, Shape, UnaryOp, VariableId};

    use super::*;

    /// Results that all need one common part, the time and a parameter.
    fn network(graph: &mut Graph, size: usize) -> Vec<ExprId> {
        let symbols: Vec<ExprId> = (0..size)
            .map(|k| graph.variable(VariableId::from_index(number(k)), Shape::SCALAR))
            .collect();
        let gain = graph.parameter(ParameterId::from_index(0));
        let time = graph.time();
        let common = graph.binary(BinaryOp::Multiply, gain, time);
        let mut roots = Vec::new();
        for k in 0..size {
            let next = symbols[(k + 1) % size];
            let wave = graph.unary(UnaryOp::Sin, symbols[k]);
            let product = graph.binary(BinaryOp::Multiply, wave, next);
            let own = graph.constant(1.0 / (f64::from(number(k)) + 3.0));
            let scaled = graph.binary(BinaryOp::Multiply, product, own);
            roots.push(graph.binary(BinaryOp::Add, scaled, common));
        }
        roots
    }

    #[test]
    fn every_number_of_threads_gives_the_same_bits() {
        let size = 20_000;
        let mut graph = Graph::default();
        let roots = network(&mut graph, size);
        let mut tape = Tape::new(&graph, &roots, size, 1, &[]);
        let symbols: Vec<f64> =
            (0..size).map(|k| (f64::from(number(k)) * 0.37).cos() / 3.0).collect();
        let inputs = Inputs {
            time: 0.1,
            symbols: &symbols,
            parameters: &[1.0 / 7.0],
            fixed: &[],
            host: None,
        };
        let run = |tape: &Tape| {
            let mut results = Vec::new();
            tape.run(&inputs, &mut Vec::new(), &mut results);
            results.into_iter().map(f64::to_bits).collect::<Vec<u64>>()
        };
        let alone = run(&tape);
        for threads in [2, 4, 8, 16] {
            tape.share(&Arc::new(Crew::new(threads)));
            let shares = tape.shared.0.as_ref().expect("a large tape is shared");
            assert!(shares.parts.len() > 1);
            assert_eq!(run(&tape), alone);
            assert_eq!(run(&tape), alone, "with rooms that are used again");
        }
        tape.share(&Arc::new(Crew::new(1)));
        assert!(tape.shared.0.is_none());
    }

    #[test]
    fn small_lists_stay_on_one_thread() {
        let mut graph = Graph::default();
        let roots = network(&mut graph, 200);
        let mut tape = Tape::new(&graph, &roots, 200, 1, &[]);
        tape.share(&Arc::new(Crew::new(4)));
        assert!(tape.shared.0.is_none());
    }
}
