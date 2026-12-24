//! Runs a tape as native code.

use rustscape_compile::native::{Acceleration, Accelerator, Listing, Native, Operand, Step};
use rustscape_ir::MAX_AXES;

use super::{Inputs, Instruction, Tape, number};

impl Tape {
    /// Runs this tape as native code from now on, if the accelerator can
    /// translate it. The account says whether it could.
    pub fn accelerate(&mut self, accelerator: &dyn Accelerator, account: &mut Acceleration) {
        // First give back the memory of older native code, which counts for limits.
        self.fast.0 = None;
        self.fast.0 = account.translate(accelerator, &self.listing());
    }

    /// The same program for an accelerator. The given lists are the time, symbols,
    /// parameters and fixed values. The memory begins with the results.
    fn listing(&self) -> Listing {
        let ends = [1, self.symbols, self.parameters, self.fixed].map({
            let mut end = 0;
            move |length| {
                end += length;
                end
            }
        });
        let first = ends[3] + self.constants.len();
        let operand = |register: &u32| {
            let k = *register as usize;
            if k >= first {
                return Operand::Step(number(k - first));
            }
            match ends.iter().position(|end| k < *end) {
                Some(0) => Operand::Given(0, 0),
                Some(list) => Operand::Given(number(list), number(k - ends[list - 1])),
                None => Operand::Constant(self.constants[k - ends[3]]),
            }
        };
        let all = |list: &[u32]| list.iter().map(operand).collect();
        let point = |table: u32, list: &[u32; MAX_AXES]| {
            all(&list[..self.tables[table as usize].axes().len()])
        };
        let step = |instruction: &Instruction| match instruction {
            Instruction::Unary(op, a) => Step::Unary(*op, operand(a)),
            Instruction::Binary(op, a, b) => Step::Binary(*op, operand(a), operand(b)),
            Instruction::Select(c, a, b) => Step::Select(operand(c), operand(a), operand(b)),
            Instruction::Call(host, list) => Step::Call(*host, all(list)),
            Instruction::CallDifference(host, index, list) => {
                Step::CallDifference(*host, *index, all(list))
            }
            Instruction::Lookup(table, partial, list) => {
                Step::Lookup(*table, *partial, point(*table, list))
            }
            Instruction::Inside(table, list) => Step::Inside(*table, point(*table, list)),
            Instruction::Draw(draw, list) => Step::Draw(*draw, all(list)),
        };
        Listing {
            tables: self.tables.clone(),
            steps: self.instructions.iter().map(step).collect(),
            results: self.outputs.iter().map(operand).zip(0..).collect(),
            scratch: number(self.outputs.len()),
        }
    }

    pub(super) fn run_native(&self, native: &dyn Native, inputs: &Inputs, results: &mut Vec<f64>) {
        let count = self.outputs.len();
        // What is left over from another use does not matter.
        results.resize(native.room().max(count), 0.0);
        let given = [&[inputs.time], inputs.symbols, inputs.parameters, inputs.fixed];
        native.run(&given, results, inputs.host);
        results.truncate(count);
    }
}
