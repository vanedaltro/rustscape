//! The machine that does the operations.

use rustscape_ir::{Diagnostic, Law};

use super::threads::{Block, Thread};
use super::{Element, Event, Outcome, Run, Status, Update};
use crate::arithmetic::{clog2, from_real, known, merge, to_real};
use crate::bits::Bits;
use crate::program::{Address, Clock, Op, RealFunction, RealOperator, Routine};
use crate::show::Value;

/// A value on the stack.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Slot {
    Bits(Bits),
    Real(f64),
    /// An index, a count or a time; nothing if it is not known.
    Index(Option<i64>),
    /// The first choice is done, and the second has to be merged with it.
    Both,
    /// Only one of two choices is done.
    Only,
}

impl Slot {
    /// Words that it needs besides its own place.
    pub fn words(&self) -> usize {
        match self {
            Self::Bits(bits) if bits.width() > 64 => bits.words().len(),
            _ => 0,
        }
    }
}

/// The longest delay. Longer ones are errors.
const LONGEST: i64 = i64::MAX - 1;

/// How a process goes on after an operation.
enum Flow {
    Next,
    Suspend,
    End,
}

/// Takes a vector. Code of a front end always has one here.
fn bits(stack: &mut Vec<Slot>) -> Bits {
    match stack.pop() {
        Some(Slot::Bits(bits)) => bits,
        Some(Slot::Real(value)) => from_real(value, 64),
        _ => Bits::unknown(1),
    }
}

fn real(stack: &mut Vec<Slot>) -> f64 {
    match stack.pop() {
        Some(Slot::Real(value)) => value,
        Some(Slot::Bits(bits)) => to_real(&bits, false),
        _ => 0.0,
    }
}

fn index(stack: &mut Vec<Slot>) -> Option<i64> {
    match stack.pop() {
        Some(Slot::Index(index)) => index,
        _ => None,
    }
}

fn truth(slot: Option<Slot>) -> Option<bool> {
    match slot {
        Some(Slot::Bits(bits)) => bits.is_true(),
        Some(Slot::Real(value)) => Some(value != 0.0),
        _ => None,
    }
}

fn single(value: Option<bool>) -> Slot {
    Slot::Bits(value.map_or_else(|| Bits::unknown(1), Bits::truth))
}

fn function(function: RealFunction, x: f64) -> f64 {
    match function {
        RealFunction::Ln => x.ln(),
        RealFunction::Log10 => x.log10(),
        RealFunction::Exp => x.exp(),
        RealFunction::Sqrt => x.sqrt(),
        RealFunction::Floor => x.floor(),
        RealFunction::Ceil => x.ceil(),
        RealFunction::Sin => x.sin(),
        RealFunction::Cos => x.cos(),
        RealFunction::Tan => x.tan(),
        RealFunction::Asin => x.asin(),
        RealFunction::Acos => x.acos(),
        RealFunction::Atan => x.atan(),
        RealFunction::Sinh => x.sinh(),
        RealFunction::Cosh => x.cosh(),
        RealFunction::Tanh => x.tanh(),
        RealFunction::Asinh => x.asinh(),
        RealFunction::Acosh => x.acosh(),
        RealFunction::Atanh => x.atanh(),
        RealFunction::Negate => -x,
    }
}

fn operator(operator: RealOperator, a: f64, b: f64) -> Slot {
    Slot::Real(match operator {
        RealOperator::Add => a + b,
        RealOperator::Subtract => a - b,
        RealOperator::Multiply => a * b,
        RealOperator::Divide => a / b,
        RealOperator::Power => a.powf(b),
        RealOperator::Hypotenuse => a.hypot(b),
        RealOperator::Atan2 => a.atan2(b),
        RealOperator::Equal => return single(Some(a == b)),
        RealOperator::Unequal => return single(Some(a != b)),
        RealOperator::Less => return single(Some(a < b)),
        RealOperator::LessOrEqual => return single(Some(a <= b)),
        RealOperator::Greater => return single(Some(a > b)),
        RealOperator::GreaterOrEqual => return single(Some(a >= b)),
    })
}

/// A delay in ticks, or more than [`LONGEST`] for one that is too long. An
/// unknown one is zero, a negative one has no sign.
fn delay(value: Option<Slot>, unit: u64, precision: u64) -> i64 {
    let ticks = match value {
        Some(Slot::Bits(bits)) if bits.is_known() => {
            bits.to_u64().map_or(u64::MAX, |count| count.saturating_mul(unit))
        }
        Some(Slot::Real(value)) if value > 0.0 => {
            #[expect(clippy::cast_precision_loss, reason = "a unit is a power of ten")]
            let steps = value * (unit / precision.max(1)) as f64;
            from_real(steps, 128).to_u64().map_or(u64::MAX, |count| count.saturating_mul(precision))
        }
        _ => 0,
    };
    i64::try_from(ticks).unwrap_or(i64::MAX)
}

fn to_index(value: &Bits, signed: bool, scale: i8, add: i64, count: Option<u32>) -> Option<i64> {
    let number = if signed { value.to_i64() } else { value.to_u64()?.try_into().ok() };
    let index = number?.checked_mul(i64::from(scale))?.checked_add(add)?;
    let inside = count.is_none_or(|count| (0..i64::from(count)).contains(&index));
    inside.then_some(index)
}

/// Does an operation that needs nothing but the stack. Returns whether it was
/// one.
fn calculate(stack: &mut Vec<Slot>, op: Op) -> bool {
    let result = match op {
        Op::Real(value) => Slot::Real(value),
        Op::Resize { width, signed } => Slot::Bits(bits(stack).resize(width, signed)),
        Op::ToReal { signed } => Slot::Real(to_real(&bits(stack), signed)),
        Op::FromReal(width) => Slot::Bits(from_real(real(stack), width)),
        Op::Truncate => Slot::Bits(from_real(real(stack).trunc(), 32)),
        Op::RealBits => Slot::Bits(Bits::from_u64(64, real(stack).to_bits())),
        Op::BitsReal => {
            let value = known(&bits(stack).resize(64, false));
            Slot::Real(f64::from_bits(value.to_u64().unwrap_or(0)))
        }
        Op::Unary(operator) => Slot::Bits(operator.apply(&bits(stack))),
        Op::Binary(operator) => {
            let b = bits(stack);
            Slot::Bits(operator.apply(&bits(stack), &b))
        }
        Op::RealFunction(own) => Slot::Real(function(own, real(stack))),
        Op::RealBinary(own) => {
            let b = real(stack);
            operator(own, real(stack), b)
        }
        Op::Truth => single(truth(stack.pop())),
        Op::Replicate(count) => {
            let own = bits(stack);
            Slot::Bits(Bits::concat(&vec![own; count as usize]))
        }
        Op::Concat(count) => {
            let first = stack.len().saturating_sub(count as usize);
            let mut parts = stack.split_off(first);
            let mut list: Vec<Bits> = Vec::with_capacity(parts.len());
            while !parts.is_empty() {
                list.push(bits(&mut parts));
            }
            list.reverse();
            Slot::Bits(Bits::concat(&list))
        }
        Op::Slice { offset, width } => match stack.last() {
            Some(Slot::Bits(own)) => Slot::Bits(own.slice(i64::from(offset), width)),
            _ => Slot::Bits(Bits::unknown(width)),
        },
        Op::Extract(width) => {
            let offset = index(stack);
            let own = bits(stack);
            Slot::Bits(offset.map_or_else(|| Bits::unknown(width), |at| own.slice(at, width)))
        }
        Op::Index { signed, scale, add, count } => {
            Slot::Index(to_index(&bits(stack), signed, scale, add, count))
        }
        Op::Dimension(size) => {
            let (inner, outer) = (index(stack), index(stack));
            let sum = outer
                .zip(inner)
                .and_then(|(outer, inner)| outer.checked_mul(i64::from(size))?.checked_add(inner));
            Slot::Index(sum)
        }
        Op::Copy => stack.last().cloned().unwrap_or(Slot::Index(None)),
        Op::Drop(count) => {
            stack.truncate(stack.len().saturating_sub(count as usize));
            return true;
        }
        Op::Count(signed) => {
            let count = bits(stack);
            let number = if signed {
                count.to_i64()
            } else {
                count.to_u64().map(|count| i64::try_from(count).unwrap_or(i64::MAX))
            };
            Slot::Index(Some(number.unwrap_or(0)))
        }
        Op::Delay { unit, precision } => Slot::Index(Some(delay(stack.pop(), unit, precision))),
        Op::CountBits => Slot::Bits(clog2(&bits(stack))),
        _ => return false,
    };
    stack.push(result);
    true
}

/// Does an operation that decides where to go on. Returns whether it was one.
fn choose(stack: &mut Vec<Slot>, pc: &mut Address, op: Op) -> bool {
    match op {
        Op::Jump(to) => *pc = to,
        Op::Unless(to) => {
            if truth(stack.pop()) != Some(true) {
                *pc = to;
            }
        }
        Op::If(to) => {
            if truth(stack.pop()) == Some(true) {
                *pc = to;
            }
        }
        Op::ShortCut { value, end } => {
            if let Some(Slot::Bits(own)) = stack.last()
                && own.is_true() == Some(value)
            {
                *pc = end;
            }
        }
        Op::First(second) => match truth(stack.pop()) {
            Some(true) => stack.push(Slot::Only),
            Some(false) => {
                stack.push(Slot::Only);
                *pc = second;
            }
            None => stack.push(Slot::Both),
        },
        Op::Second(end) => {
            let first = stack.pop();
            if stack.last() == Some(&Slot::Only) {
                stack.pop();
                *pc = end;
            }
            stack.extend(first);
        }
        Op::Merge => {
            let second = stack.pop();
            let first = stack.pop();
            let result = match (first, second) {
                (Some(Slot::Bits(a)), Some(Slot::Bits(b))) => {
                    stack.pop();
                    Some(Slot::Bits(merge(&a, &b)))
                }
                // Real numbers have no unknown value; the standard names zero.
                (Some(Slot::Real(a)), Some(Slot::Real(b))) => {
                    stack.pop();
                    Some(Slot::Real(if a.to_bits() == b.to_bits() { a } else { 0.0 }))
                }
                (_, second) => second,
            };
            stack.extend(result);
        }
        Op::Again(end) => match stack.pop() {
            Some(Slot::Index(Some(count))) if count > 0 => {
                stack.push(Slot::Index(Some(count - 1)));
            }
            _ => *pc = end,
        },
        _ => return false,
    }
    true
}

impl Run<'_> {
    /// Runs code and returns the value that it leaves.
    pub fn evaluate(&mut self, entry: Address, frame: Option<u32>) -> Outcome<Value> {
        match self.evaluate_all(entry, frame)?.pop() {
            Some(Slot::Bits(bits)) => Ok(Value::Bits(bits)),
            Some(Slot::Real(value)) => Ok(Value::Real(value)),
            _ => Err(self.failure("internal", "code without a value")),
        }
    }

    pub fn evaluate_nothing(&mut self, entry: Address) -> Outcome {
        self.evaluate_all(entry, None).map(|_| ())
    }

    /// Runs code and returns all values that it leaves.
    pub fn evaluate_all(&mut self, entry: Address, frame: Option<u32>) -> Outcome<Vec<Slot>> {
        // Most code loads something and is over.
        let mut thread = Thread { pc: entry, frame, ..Thread::default() };
        if self.execute(&mut thread, None)? {
            return Err(self.failure("internal", "code for a value waits"));
        }
        Ok(thread.stack)
    }

    /// Runs a process until it waits or ends. Returns whether it waits. Code
    /// that gives a value has no number, and must not wait.
    pub fn execute(&mut self, thread: &mut Thread, number: Option<u32>) -> Outcome<bool> {
        let program = self.program;
        loop {
            let at = thread.pc;
            let op = program.program.code.get(at as usize).copied().unwrap_or(Op::End);
            thread.pc = at + 1;
            let effort = match (op, &thread.stack[..]) {
                (Op::Binary(own), [.., Slot::Bits(a), Slot::Bits(b)]) => own.effort(a, b),
                (Op::Replicate(count), _) => u64::from(count) / 16,
                _ => 0,
            };
            let done = self.spend(1 + effort).and_then(|()| {
                if calculate(&mut thread.stack, op) || choose(&mut thread.stack, &mut thread.pc, op)
                {
                    return Ok(Flow::Next);
                }
                self.act(thread, number, op)
            });
            match done.map_err(|error| self.placed(error, at))? {
                Flow::Next => {}
                Flow::Suspend => return Ok(true),
                Flow::End => return Ok(false),
            }
            if self.state.ended.is_some() && number.is_some() {
                // `$stop` goes on here later.
                self.pause(thread, number);
                return Ok(true);
            }
        }
    }

    fn placed(&self, error: Diagnostic, at: Address) -> Diagnostic {
        if error.labels.is_empty() { self.program.at(error, at) } else { error }
    }

    fn pause(&mut self, thread: &mut Thread, number: Option<u32>) {
        if let Some(number) = number {
            self.state.active.push_front(Event::Resume(number, thread.generation));
            self.state.events += 1;
        }
    }

    /// Does an operation with signals, time or other processes.
    fn act(&mut self, thread: &mut Thread, number: Option<u32>, op: Op) -> Outcome<Flow> {
        let program = &self.program.program;
        match op {
            Op::Constant(own) => {
                thread.stack.push(Slot::Bits(program.constants[own as usize].clone()));
            }
            Op::Load(variable) => {
                thread.stack.push(self.load(thread.frame, variable, None));
            }
            Op::LoadElement(variable) => {
                let element = thread.stack.pop();
                thread.stack.push(self.load(thread.frame, variable, element.as_ref()));
            }
            Op::LoadAlias(alias) => {
                let value = self.state.parts(&program.aliases[alias as usize]);
                thread.stack.push(Slot::Bits(value));
            }
            Op::LoadAliasElement { first, count } => {
                let element = index(&mut thread.stack).and_then(|own| u32::try_from(own).ok());
                let parts = |own: u32| &program.aliases[(first + own) as usize];
                let value = match element.filter(|own| *own < count) {
                    Some(own) => self.state.parts(parts(own)),
                    None => Bits::unknown(parts(0).iter().map(|part| part.width).sum()),
                };
                thread.stack.push(Slot::Bits(value));
            }
            Op::Store { variable, element, part } => {
                let part = part.map(|width| (index(&mut thread.stack), width));
                let element = element.then(|| Element(index(&mut thread.stack)));
                let value = thread.stack.pop().unwrap_or(Slot::Index(None));
                self.store(thread.frame, variable, element, part, value)?;
            }
            Op::Schedule { signal, element, part, delayed } => {
                let part = part.map(|width| (index(&mut thread.stack), width));
                let element = element.then(|| Element(index(&mut thread.stack)));
                let value = thread.stack.pop().unwrap_or(Slot::Index(None));
                let delay = if delayed { thread.delay } else { 0 };
                self.schedule(Update { signal, element, part, value }, delay)?;
            }
            Op::Later => {
                let delay = self.pause_length(&mut thread.stack)?;
                thread.delay = u64::try_from(delay).unwrap_or(0);
            }
            Op::Call(routine) => self.enter(thread, routine)?,
            Op::Return => self.give_back(thread),
            Op::End => return Ok(Flow::End),
            Op::Enter { block, end } => thread.blocks.push(Block {
                number: block,
                end,
                stack: thread.stack.len(),
                calls: thread.calls.len(),
            }),
            Op::Leave => {
                thread.blocks.pop();
            }
            Op::Trigger(signal) => self.changed(signal, None)?,
            Op::Bind(binding) => self.begin(binding)?,
            Op::Release { alias, force } => self.release(alias, force)?,
            Op::Finish => self.state.ended = Some(Status::Finished),
            Op::Stop => self.state.ended = Some(Status::Stopped),
            Op::Now { clock, unit } => {
                let now = self.now(clock, unit);
                thread.stack.push(now);
            }
            Op::Random { seed } => {
                let from = if seed { real_seed(&mut thread.stack) } else { self.state.seed };
                self.draw(&mut thread.stack, Law::Integer, from, &[], seed);
            }
            Op::Distribution(law) => {
                let mut arguments: Vec<f64> =
                    (0..law.arguments()).map(|_| to_real(&bits(&mut thread.stack), true)).collect();
                arguments.reverse();
                let from = real_seed(&mut thread.stack);
                self.draw(&mut thread.stack, law, from, &arguments, true);
            }
            _ => return self.wait_or_write(thread, number, op),
        }
        Ok(Flow::Next)
    }

    /// Does an operation after which a process may have to wait, or one that
    /// writes something.
    fn wait_or_write(&mut self, thread: &mut Thread, number: Option<u32>, op: Op) -> Outcome<Flow> {
        let program = &self.program.program;
        match (op, number) {
            (Op::Wait, Some(number)) => {
                let delay = self.pause_length(&mut thread.stack)?;
                let event = Event::Resume(number, thread.generation);
                match u64::try_from(delay) {
                    Ok(0) | Err(_) => self.defer(event)?,
                    Ok(delay) => self.later(delay, event)?,
                }
                return Ok(Flow::Suspend);
            }
            (Op::WaitEvent(watch), Some(number)) => {
                self.wait_for(watch, number, thread)?;
                return Ok(Flow::Suspend);
            }
            (Op::Fork(fork), Some(number)) => {
                let branches = &program.forks[fork as usize];
                if branches.is_empty() {
                    return Ok(Flow::Next);
                }
                thread.children = u32::try_from(branches.len()).unwrap_or(u32::MAX);
                for entry in branches {
                    self.spawn(Thread {
                        pc: *entry,
                        frame: thread.frame,
                        parent: Some(number),
                        ..Thread::default()
                    })?;
                }
                return Ok(Flow::Suspend);
            }
            (Op::Wait | Op::WaitEvent(_) | Op::Fork(_), None) => {
                return Err(self.failure("internal", "code for a value waits"));
            }
            (Op::Disable(block), _) => {
                if self.disable(block, thread, number)? {
                    return Ok(Flow::End);
                }
            }
            (Op::Detach { entry, values }, _) => {
                let first = thread.stack.len().saturating_sub(values as usize);
                let stack = thread.stack.split_off(first);
                self.spawn(Thread { pc: entry, stack, ..Thread::default() })?;
            }
            _ => self.task(thread, op)?,
        }
        Ok(Flow::Next)
    }

    /// Takes a delay from the stack.
    fn pause_length(&self, stack: &mut Vec<Slot>) -> Outcome<i64> {
        let ticks = index(stack).unwrap_or(0);
        if ticks > LONGEST {
            let message = "a delay has more ticks than the time can count";
            let help = "a coarser precision in `timescale makes ticks longer";
            return Err(self.failure("too-large", message).help(help));
        }
        Ok(ticks)
    }

    /// Ends a routine and leaves its results on the stack.
    fn give_back(&mut self, thread: &mut Thread) {
        let Some(call) = thread.calls.last() else { return };
        let own: &Routine = &self.program.program.routines[call.routine as usize];
        for output in &own.outputs {
            let value = self.load(thread.frame, *output, None);
            thread.stack.push(value);
        }
        self.leave(thread);
    }

    /// The present time in the unit of a module.
    fn now(&self, clock: Clock, unit: u64) -> Slot {
        let (time, unit) = (self.state.time, unit.max(1));
        let whole = time / unit + u64::from(time % unit >= unit.div_ceil(2) && unit > 1);
        match clock {
            Clock::Time => Slot::Bits(Bits::from_u64(64, whole)),
            Clock::Short => Slot::Bits(Bits::from_u64(32, whole)),
            #[expect(clippy::cast_precision_loss, reason = "the nearest number is wanted")]
            Clock::Real => Slot::Real(time as f64 / unit as f64),
        }
    }

    /// Puts a number on the stack and then, if the program has a variable for
    /// it, the next seed.
    fn draw(&mut self, stack: &mut Vec<Slot>, law: Law, seed: f64, rest: &[f64], own: bool) {
        let (value, next) = match (law, rest) {
            // Both limits belong to the range.
            (Law::Uniform, [first, last]) if first < last => {
                let (value, next) = law.draw(seed, &[*first, last + 1.0]);
                (value.floor().min(*last), next)
            }
            (Law::Uniform, [first, ..]) => (*first, seed),
            _ => law.draw(seed, rest),
        };
        stack.push(Slot::Bits(from_real(value, 32)));
        if own {
            stack.push(Slot::Bits(from_real(next, 32)));
        } else {
            self.state.seed = next;
        }
    }
}

fn real_seed(stack: &mut Vec<Slot>) -> f64 {
    to_real(&bits(stack).resize(32, false), true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arithmetic::Unary;
    use crate::bits::Bit;

    #[test]
    fn delays_round_to_the_precision() {
        // The unit is 1000 ticks, the precision 10.
        let real = |value| delay(Some(Slot::Real(value)), 1000, 10);
        assert_eq!([real(1.0), real(0.014), real(0.015), real(-3.0)], [1000, 10, 20, 0]);
        let whole = |value| delay(Some(Slot::Bits(value)), 1000, 10);
        assert_eq!(whole(Bits::from_u64(8, 7)), 7000);
        assert_eq!(whole(Bits::unknown(8)), 0);
        assert_eq!(whole(Bits::from_i64(64, -1)), i64::MAX);
        assert_eq!(real(f64::INFINITY), i64::MAX);
    }

    #[test]
    fn indices_outside_are_unknown() {
        let own = |number| Bits::from_i64(8, number);
        assert_eq!(to_index(&own(3), true, 1, -1, Some(4)), Some(2));
        assert_eq!(to_index(&own(3), true, -1, 2, Some(4)), None);
        assert_eq!(to_index(&own(-1), false, 1, 0, None), Some(255));
        assert_eq!(to_index(&Bits::unknown(3), false, 1, 0, None), None);
    }

    #[test]
    fn merges_choices_only_if_the_condition_is_unknown() {
        for (condition, expected) in [(Bit::One, "01"), (Bit::Zero, "11"), (Bit::X, "x1")] {
            let mut stack = vec![Slot::Bits(Bits::single(condition))];
            let first = Slot::Bits(Bits::from_u64(2, 1));
            let second = Slot::Bits(Bits::from_u64(2, 3));
            let mut pc = 0;
            choose(&mut stack, &mut pc, Op::First(5));
            if pc != 5 {
                stack.push(first);
                choose(&mut stack, &mut pc, Op::Second(9));
            }
            if pc != 9 {
                stack.push(second);
                choose(&mut stack, &mut pc, Op::Merge);
            }
            let [Slot::Bits(result)] = &stack[..] else { panic!("{stack:?}") };
            assert_eq!(result.to_letters(), expected);
        }
    }

    #[test]
    fn unary_keeps_the_width() {
        let mut stack = vec![Slot::Bits(Bits::from_u64(3, 1))];
        assert!(calculate(&mut stack, Op::Unary(Unary::Not)));
        assert_eq!(stack, [Slot::Bits(Bits::from_u64(3, 6))]);
    }
}
