//! Writing code.

use std::collections::{HashMap, VecDeque};

use rustscape_digital::{
    Address, Bits, Engine, Op, Part, Program, Routine, Settings, Unary, Value,
};
use rustscape_ir::Diagnostic;

use super::{Constant, Elaborator, Type};
use crate::report::Outcome;
use crate::syntax::{Node, Place};

/// Steps for one constant expression.
const STEPS: u64 = 5_000_000;

/// The code so far, for a design or for a constant expression.
#[derive(Default)]
pub(super) struct Output {
    pub program: Program,
    constants: HashMap<Bits, u32>,
    aliases: HashMap<Vec<Part>, u32>,
    /// The numbers of routines by their scope, and those that have no code yet.
    pub routines: HashMap<usize, u32>,
    pub waiting: VecDeque<usize>,
    /// The numbers of blocks that can be ended from outside.
    pub blocks: HashMap<usize, u32>,
    /// Only what is constant can be used.
    pub constant: bool,
    /// The signals that were read since this was emptied.
    pub reads: Vec<Part>,
    /// Whether a variable of an activation was read.
    pub reads_local: bool,
    /// The last address to which something jumps.
    barrier: usize,
}

/// A position in one of the lists of a program.
pub(super) fn position(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

impl<'t> Elaborator<'_, 't> {
    /// The next address, to which something can jump.
    pub(super) fn here(&mut self) -> Address {
        self.out.barrier = self.out.program.code.len();
        position(self.out.barrier)
    }

    pub(super) fn op(&mut self, op: Op) {
        let done = match op {
            Op::Binary(own) => self.known(2).map(|values| own.apply(&values[0], &values[1])),
            Op::Unary(own) => self.known(1).map(|values| own.apply(&values[0])),
            Op::Resize { width, signed } => {
                self.known(1).map(|values| values[0].resize(width, signed))
            }
            Op::Truth => self.known(1).map(|values| Unary::True.apply(&values[0])),
            _ => None,
        };
        let Some(value) = done else {
            self.out.program.code.push(op);
            return;
        };
        let operands = if matches!(op, Op::Binary(_)) { 2 } else { 1 };
        let length = self.out.program.code.len();
        self.out.program.code.truncate(length - operands);
        self.push(value);
    }

    /// The last constants on the stack, if nothing jumps between them.
    fn known(&self, count: usize) -> Option<Vec<Bits>> {
        let code = &self.out.program.code;
        let first = code.len().checked_sub(count).filter(|first| *first >= self.out.barrier)?;
        let constant = |op: &Op| match op {
            Op::Constant(own) => Some(self.out.program.constants[*own as usize].clone()),
            _ => None,
        };
        code[first..].iter().map(constant).collect()
    }

    /// Puts a constant on the stack.
    pub(super) fn push(&mut self, value: Bits) {
        let program = &mut self.out.program;
        let new = position(program.constants.len());
        let number = *self.out.constants.entry(value.clone()).or_insert(new);
        if number == new {
            program.constants.push(value);
        }
        program.code.push(Op::Constant(number));
    }

    pub(super) fn push_number(&mut self, value: i64) {
        self.push(Bits::from_i64(64, value));
    }

    pub(super) fn push_value(&mut self, value: &Value) {
        match value {
            Value::Bits(bits) => self.push(bits.clone()),
            Value::Real(value) => self.op(Op::Real(*value)),
        }
    }

    /// Writes an operation whose target is not known yet.
    pub(super) fn jump(&mut self, op: Op) -> usize {
        self.out.program.code.push(op);
        self.out.program.code.len() - 1
    }

    /// Lets a jump end at the next address.
    pub(super) fn land(&mut self, jump: usize) {
        let to = self.here();
        match &mut self.out.program.code[jump] {
            Op::Jump(end)
            | Op::Unless(end)
            | Op::If(end)
            | Op::First(end)
            | Op::Second(end)
            | Op::Again(end)
            | Op::ShortCut { end, .. }
            | Op::Enter { end, .. } => *end = to,
            _ => {}
        }
    }

    /// Notes where the next operations come from.
    pub(super) fn origin(&mut self, place: Place) {
        if self.out.constant {
            return;
        }
        let tree = self.session.tree;
        let origin = tree.sources().origin(tree.span(place));
        let address = position(self.out.program.code.len());
        let origins = &mut self.out.program.origins;
        if origins.last().is_some_and(|(last, _)| *last == address) {
            origins.pop();
        }
        origins.push((address, origin));
    }

    /// The number of an alias.
    pub(super) fn alias(&mut self, parts: Vec<Part>) -> u32 {
        let new = position(self.out.program.aliases.len());
        let number = *self.out.aliases.entry(parts.clone()).or_insert(new);
        if number == new {
            self.out.program.aliases.push(parts);
        }
        number
    }

    /// Runs `inner`, which writes code that is used elsewhere, and returns
    /// where it begins.
    pub(super) fn aside(&mut self, inner: impl FnOnce(&mut Self) -> Outcome) -> Outcome<Address> {
        let after = self.jump(Op::Jump(0));
        let entry = self.here();
        let result = inner(self);
        self.op(Op::End);
        self.land(after);
        result.map(|()| entry)
    }

    /// Runs `inner` and returns what it reads of signals, in rising order.
    /// Those around it do not notice.
    pub(super) fn reads<T>(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Outcome<T>,
    ) -> Outcome<(T, Vec<Part>)> {
        let before = std::mem::take(&mut self.out.reads);
        let result = inner(self);
        let mut reads = std::mem::replace(&mut self.out.reads, before);
        reads.sort_unstable_by_key(|part| (part.signal, part.offset, part.width));
        reads.dedup();
        result.map(|result| (result, reads))
    }

    /// Whether `inner` works without a mistake.
    pub(super) fn quietly<T>(&mut self, inner: impl FnOnce(&mut Self) -> Outcome<T>) -> Option<T> {
        let before = std::mem::replace(&mut self.quiet, true);
        let result = inner(self);
        self.quiet = before;
        result.ok()
    }

    // --- Constant expressions

    /// The value of a constant expression.
    pub(super) fn constant(&mut self, scope: usize, node: Node<'t>) -> Outcome<Constant> {
        let kind = self.kind(scope, node)?;
        self.constant_as(scope, node, kind)
    }

    /// The value of a constant expression with a type that is at least its own.
    pub(super) fn constant_as(
        &mut self,
        scope: usize,
        node: Node<'t>,
        kind: Type,
    ) -> Outcome<Constant> {
        self.session.spend(1, node.place())?;
        let output = Output { constant: true, ..Output::default() };
        let before = std::mem::replace(&mut self.out, output);
        let result = self.expression(scope, node, kind).and_then(|()| {
            self.op(Op::End);
            self.finish_routines()
        });
        let output = std::mem::replace(&mut self.out, before);
        result?;
        let value = match output.program.code[..] {
            [Op::Constant(own), Op::End] => {
                Value::Bits(output.program.constants[own as usize].clone())
            }
            [Op::Real(value), Op::End] => Value::Real(value),
            _ => {
                let settings = Settings { steps: STEPS, ..Settings::default() };
                let run = Engine::new(output.program, settings);
                run.and_then(|mut engine| engine.evaluate(0))
                    .map_err(|error| self.failed(node.place(), &error))?
            }
        };
        Ok(Constant { value, signed: kind.is_signed() })
    }

    fn failed(&self, place: Place, error: &Diagnostic) -> crate::report::Reported {
        match error.code.as_deref() {
            Some("endless-loop") => {
                let message = "the constant expression takes too many steps";
                self.error(place, "endless-loop", message)
            }
            Some("too-deep") => {
                self.error(place, "too-deep", "the constant function calls itself too often")
            }
            _ => {
                let message = format!("the constant expression fails: {}", error.message);
                self.error(place, "not-constant", message)
            }
        }
    }

    /// The value of a constant expression that has to be a whole number.
    pub(super) fn whole(&mut self, scope: usize, node: Node<'t>) -> Outcome<i64> {
        let found = self.constant(scope, node)?;
        let value = match &found.value {
            Value::Bits(bits) if found.signed => bits.to_i64(),
            Value::Bits(bits) => bits.to_u64().and_then(|value| i64::try_from(value).ok()),
            Value::Real(_) => {
                return Err(self.error(node.place(), "type-mismatch", "expected a whole number"));
            }
        };
        value.ok_or_else(|| {
            let message = "the number is unknown or too large";
            self.error(node.place(), "invalid-value", message)
        })
    }

    /// Writes the code of the routines that are called.
    pub(super) fn finish_routines(&mut self) -> Outcome {
        let mut result = Ok(());
        while let Some(scope) = self.out.waiting.pop_front() {
            let written = self.routine_code(scope);
            result = result.and(written);
        }
        result
    }

    /// The number of a routine, whose code is written later.
    pub(super) fn routine_number(&mut self, scope: usize) -> u32 {
        if let Some(number) = self.out.routines.get(&scope) {
            return *number;
        }
        let number = position(self.out.program.routines.len());
        self.out.routines.insert(scope, number);
        self.out.waiting.push_back(scope);
        self.out.program.routines.push(Routine {
            name: self.scopes[scope].name.clone(),
            entry: 0,
            locals: Vec::new(),
            inputs: Vec::new(),
            outputs: Vec::new(),
        });
        number
    }
}
