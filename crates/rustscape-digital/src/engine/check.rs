//! Makes sure that a program refers only to what it has.

use rustscape_ir::Diagnostic;

use super::Outcome;
use crate::bits::MAX_WIDTH;
use crate::program::{Argument, Op, Part, Program, SignalKind, Source, Variable, Watched};

/// Elements that all signals of a program can have together.
const MOST_ELEMENTS: u64 = 1 << 24;

fn broken(what: &str) -> Diagnostic {
    Diagnostic::error("internal", format!("the digital program has a wrong {what}"))
}

struct Check<'p> {
    program: &'p Program,
}

/// Checks all numbers in a program.
pub(super) fn check(program: &Program) -> Outcome {
    let check = Check { program };
    if !(-18..=2).contains(&program.tick) {
        return Err(broken("unit of time"));
    }
    check.signals()?;
    for alias in &program.aliases {
        check.parts(alias)?;
    }
    check.drivers()?;
    for (index, scope) in program.scopes.iter().enumerate() {
        check.that(scope.parent.is_none_or(|parent| (parent as usize) < index), "scope")?;
    }
    for item in &program.items {
        check.number(item.scope, program.scopes.len(), "scope")?;
        check.that(!item.parts.is_empty(), "item")?;
        for part in &item.parts {
            check.number(part.signal, program.signals.len(), "item")?;
        }
    }
    for term in program.watches.iter().flatten() {
        check.inputs(&term.inputs)?;
        check.that(term.inputs.len() == 1 || matches!(term.watched, Watched::Code(_)), "event")?;
    }
    for binding in &program.bindings {
        check.inputs(&binding.inputs)?;
        check.targets(&binding.targets)?;
    }
    for routine in &program.routines {
        for variable in routine.inputs.iter().chain(&routine.outputs) {
            check.variable(*variable)?;
        }
    }
    for argument in program.shows.iter().flat_map(|show| &show.arguments) {
        if let Argument::Value { net: Some((signal, _)), .. } = argument {
            check.number(*signal, program.signals.len(), "argument")?;
        }
    }
    for memory in &program.memories {
        check.number(memory.signal, program.signals.len(), "memory")?;
        let SignalKind::Array { length, .. } = program.signals[memory.signal as usize].kind else {
            return Err(broken("memory"));
        };
        let count = memory.range.0.abs_diff(memory.range.1);
        check.that(count.checked_add(1) == Some(u64::from(length)), "memory")?;
    }
    program.code.iter().try_for_each(|op| check.op(*op))
}

impl Check<'_> {
    #[expect(clippy::unused_self, reason = "it reads like the others")]
    fn that(&self, holds: bool, what: &str) -> Outcome {
        if holds { Ok(()) } else { Err(broken(what)) }
    }

    fn number(&self, number: u32, count: usize, what: &str) -> Outcome {
        self.that((number as usize) < count, what)
    }

    fn inputs(&self, inputs: &[u32]) -> Outcome {
        let count = self.program.signals.len();
        inputs.iter().try_for_each(|input| self.number(*input, count, "input"))
    }

    fn signals(&self) -> Outcome {
        let mut elements = 0_u64;
        for signal in &self.program.signals {
            let (width, length) = match &signal.kind {
                SignalKind::Net { width, kinds, .. } => {
                    let mut next = 0;
                    for (first, count, _) in kinds {
                        self.that(*first == next && *count <= MAX_WIDTH, "net")?;
                        next += count;
                    }
                    self.that(next == *width, "net")?;
                    (*width, 1)
                }
                SignalKind::Bits(width) => (*width, 1),
                SignalKind::Array { width, length } => (*width, *length),
                SignalKind::RealArray(length) => (1, *length),
                SignalKind::RealNet { .. } | SignalKind::Real | SignalKind::Event => (1, 1),
            };
            self.that((1..=MAX_WIDTH).contains(&width) && length > 0, "size")?;
            elements += u64::from(length) * u64::from(width.div_ceil(64));
            if elements > MOST_ELEMENTS {
                let message = format!(
                    "the nets and variables have more than {MOST_ELEMENTS} words of 64 bits"
                );
                return Err(Diagnostic::error("too-large", message));
            }
        }
        Ok(())
    }

    fn parts(&self, parts: &[Part]) -> Outcome {
        let mut sum = 0_u32;
        for part in parts {
            self.number(part.signal, self.program.signals.len(), "part")?;
            sum = sum.saturating_add(part.width);
        }
        self.that((1..=MAX_WIDTH).contains(&sum), "part")
    }

    /// Parts that get a value must lie within their signals.
    fn targets(&self, parts: &[Part]) -> Outcome {
        self.parts(parts)?;
        for part in parts {
            let width = match &self.program.signals[part.signal as usize].kind {
                SignalKind::Net { width, .. } | SignalKind::Bits(width) => *width,
                // A driver of a net gives all bits of the number.
                SignalKind::RealNet { .. } => 64,
                SignalKind::Real => 1,
                _ => 0,
            };
            let end = part.offset.checked_add(part.width);
            self.that(end.is_some_and(|end| end <= width), "target")?;
        }
        Ok(())
    }

    fn drivers(&self) -> Outcome {
        for driver in &self.program.drivers {
            let count = self.program.signals.len();
            driver.inputs.iter().try_for_each(|part| self.number(part.signal, count, "input"))?;
            self.targets(&driver.targets)?;
            if let Source::Table { table, .. } = driver.source {
                self.number(table, self.program.tables.len(), "table")?;
            }
        }
        for table in &self.program.tables {
            self.that((1..=MAX_WIDTH).contains(&table.inputs), "table")?;
            let fits = |row: &crate::table::Row| row.inputs.len() == table.inputs as usize;
            self.that(table.rows.iter().all(fits), "table")?;
        }
        Ok(())
    }

    fn variable(&self, variable: Variable) -> Outcome {
        match variable {
            Variable::Signal(signal) => self.number(signal, self.program.signals.len(), "variable"),
            // Those of the activation are looked up with care.
            Variable::Local(_) => Ok(()),
        }
    }

    fn op(&self, op: Op) -> Outcome {
        let program = self.program;
        let width = |width: u32| self.that((1..=MAX_WIDTH).contains(&width), "width");
        let (number, count) = match op {
            Op::Constant(number) => (number, program.constants.len()),
            Op::LoadAlias(number) | Op::Release { alias: number, .. } => {
                (number, program.aliases.len())
            }
            Op::LoadAliasElement { first, count } => {
                self.that(count > 0, "alias")?;
                (first.saturating_add(count - 1), program.aliases.len())
            }
            Op::Load(variable) | Op::LoadElement(variable) | Op::Store { variable, .. } => {
                return self.variable(variable);
            }
            Op::Schedule { signal, .. } | Op::Trigger(signal) => (signal, program.signals.len()),
            Op::WaitEvent(number) => (number, program.watches.len()),
            Op::Call(number) => (number, program.routines.len()),
            Op::Fork(number) => (number, program.forks.len()),
            Op::Bind(number) => (number, program.bindings.len()),
            Op::Show(number) | Op::Compose(number) => (number, program.shows.len()),
            Op::ReadMemory(number) => (number, program.memories.len()),
            Op::DumpVariables(number) => (number, program.selections.len()),
            Op::Resize { width: own, .. }
            | Op::FromReal(own)
            | Op::Extract(own)
            | Op::Slice { width: own, .. } => return width(own),
            Op::Replicate(count) | Op::Concat(count) => return width(count),
            _ => return Ok(()),
        };
        self.number(number, count, "number")
    }
}
