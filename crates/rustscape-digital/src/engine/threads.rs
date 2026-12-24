//! Processes and what they wait for.

use super::machine::Slot;
use super::{Event, MOST_CALLS, MOST_LOCALS, MOST_THREADS, Outcome, Run, Stored, Waiter};
use crate::arithmetic::Binary;
use crate::bits::{Bit, Bits, words};
use crate::program::{Address, Edge, SignalId, SignalKind, Term, Watched};
use crate::show::Value;

/// A process, a branch of one, or code that gives a value.
#[derive(Debug, Clone, Default)]
pub(super) struct Thread {
    pub pc: Address,
    pub stack: Vec<Slot>,
    /// The variables of the present activation of an automatic routine.
    pub frame: Option<u32>,
    pub calls: Vec<Call>,
    pub blocks: Vec<Block>,
    /// The process that waits for this one.
    pub parent: Option<u32>,
    /// How many branches it waits for.
    pub children: u32,
    /// Changes whenever it goes on or ends.
    pub generation: u64,
    /// What it waits for, and the last values of expressions.
    pub watch: Option<u32>,
    pub seen: Vec<Option<Value>>,
    /// The delay of the next non-blocking assignments.
    pub delay: u64,
    /// Words of the values that it began with.
    pub held: usize,
    /// It exists.
    pub alive: bool,
}

/// A routine that runs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Call {
    pub routine: u32,
    /// Where to go on after it.
    pub back: Address,
    /// The variables of the caller.
    pub frame: Option<u32>,
}

/// A block that can be ended from outside.
#[derive(Debug, Clone, Copy)]
pub(super) struct Block {
    pub number: u32,
    pub end: Address,
    pub stack: usize,
    pub calls: usize,
}

/// Whether a bit has changed in a certain way.
fn passes(edge: Edge, before: Bit, after: Bit) -> bool {
    before != after
        && match edge {
            Edge::Any => true,
            Edge::Rising => before == Bit::Zero || after == Bit::One && before != Bit::One,
            Edge::Falling => before == Bit::One || after == Bit::Zero && before != Bit::Zero,
        }
}

/// Words that a variable needs.
fn size(kind: &SignalKind) -> usize {
    match kind {
        SignalKind::Net { width, .. } | SignalKind::Bits(width) => words(*width),
        SignalKind::RealNet { .. } | SignalKind::Real | SignalKind::Event => 1,
        SignalKind::Array { width, length } => words(*width) * *length as usize,
        SignalKind::RealArray(length) => *length as usize,
    }
}

impl Run<'_> {
    /// Adds a process, which starts when its turn comes.
    pub fn spawn(&mut self, thread: Thread) -> Outcome {
        let number = if let Some(number) = self.state.free_threads.pop() {
            number
        } else {
            if self.state.threads.len() >= MOST_THREADS {
                let message = format!("more than {MOST_THREADS} processes exist");
                return Err(self.failure("too-large", message));
            }
            self.state.threads.push(Thread::default());
            u32::try_from(self.state.threads.len() - 1).unwrap_or(u32::MAX)
        };
        let held = thread.stack.iter().map(Slot::words).sum();
        self.state.locals += held;
        if self.state.locals > MOST_LOCALS {
            let message = "the values that wait for an event need too much memory";
            return Err(self.failure("too-large", message));
        }
        let place = &mut self.state.threads[number as usize];
        let generation = place.generation + 1;
        *place = Thread { generation, held, alive: true, ..thread };
        self.activate(Event::Resume(number, generation))
    }

    /// Lets a process go on that has waited.
    pub fn wake(&mut self, number: u32) -> Outcome {
        let thread = &mut self.state.threads[number as usize];
        thread.generation += 1;
        thread.watch = None;
        let generation = thread.generation;
        self.activate(Event::Resume(number, generation))
    }

    pub fn resume(&mut self, number: u32, generation: u64) -> Outcome {
        let place = &mut self.state.threads[number as usize];
        if !place.alive || place.generation != generation {
            return Ok(());
        }
        // The place stays taken while the process runs.
        let mut thread = std::mem::take(place);
        place.alive = true;
        place.generation = generation;
        let suspended = self.execute(&mut thread, Some(number))?;
        if suspended {
            self.state.threads[number as usize] = thread;
            return Ok(());
        }
        self.finish(number, thread)
    }

    /// Removes a process, and lets the one go on that has waited for it.
    fn finish(&mut self, number: u32, thread: Thread) -> Outcome {
        let parent = thread.parent;
        self.remove(number, thread);
        let Some(parent) = parent else { return Ok(()) };
        let waiting = &mut self.state.threads[parent as usize];
        waiting.children = waiting.children.saturating_sub(1);
        if waiting.children == 0 { self.wake(parent) } else { Ok(()) }
    }

    /// Frees all that a process has.
    fn remove(&mut self, number: u32, mut thread: Thread) {
        self.unwind(&mut thread, 0);
        self.state.locals -= thread.held;
        let place = &mut self.state.threads[number as usize];
        let generation = place.generation.max(thread.generation) + 1;
        *place = Thread { generation, ..Thread::default() };
        self.state.free_threads.push(number);
    }

    /// Ends routines until only some are left.
    fn unwind(&mut self, thread: &mut Thread, calls: usize) {
        while thread.calls.len() > calls {
            self.leave(thread);
        }
    }

    /// Begins an activation of a routine.
    pub fn enter(&mut self, thread: &mut Thread, routine: u32) -> Outcome {
        let program = &self.program.program;
        let own = &program.routines[routine as usize];
        if thread.calls.len() >= MOST_CALLS {
            let message = format!("`{}` calls itself more than {MOST_CALLS} times", own.name);
            return Err(self.failure("too-deep", message));
        }
        thread.calls.push(Call { routine, back: thread.pc, frame: thread.frame });
        thread.pc = own.entry;
        // A static routine has none, but must not see those of its caller.
        thread.frame = None;
        if !own.locals.is_empty() {
            self.state.locals += own.locals.iter().map(size).sum::<usize>();
            if self.state.locals > MOST_LOCALS {
                let message = format!("the variables of `{}` need too much memory", own.name);
                return Err(self.failure("too-large", message));
            }
            let frame = own.locals.iter().map(Stored::new).collect();
            thread.frame = Some(if let Some(number) = self.state.free_frames.pop() {
                self.state.frames[number as usize] = frame;
                number
            } else {
                self.state.frames.push(frame);
                u32::try_from(self.state.frames.len() - 1).unwrap_or(u32::MAX)
            });
        }
        for input in own.inputs.iter().rev() {
            let value = thread.stack.pop().unwrap_or(Slot::Index(None));
            self.store(thread.frame, *input, None, None, value)?;
        }
        Ok(())
    }

    /// Ends the present activation without looking at its results.
    pub fn leave(&mut self, thread: &mut Thread) {
        let Some(call) = thread.calls.pop() else { return };
        thread.pc = call.back;
        let own = std::mem::replace(&mut thread.frame, call.frame);
        let locals = &self.program.program.routines[call.routine as usize].locals;
        if let Some(frame) = own
            && !locals.is_empty()
        {
            self.state.frames[frame as usize] = Vec::new();
            self.state.free_frames.push(frame);
            self.state.locals -= locals.iter().map(size).sum::<usize>();
        }
    }

    /// Ends all activity in a block. Returns whether the present process,
    /// which has its number only if it can wait, is over.
    pub fn disable(&mut self, block: u32, thread: &mut Thread, own: Option<u32>) -> Outcome<bool> {
        let inside = |thread: &Thread| thread.blocks.iter().position(|b| b.number == block);
        // What the branches of a process do in a block belongs to the block.
        let mut over = false;
        for number in (0..).take(self.state.threads.len()) {
            if Some(number) == own {
                continue;
            }
            let other = &self.state.threads[number as usize];
            if !other.alive || inside(other).is_none() {
                continue;
            }
            let mut other = std::mem::take(&mut self.state.threads[number as usize]);
            if other.children > 0 {
                over |= self.end_branches(number, thread.parent);
            }
            let position = inside(&other).unwrap_or(0);
            self.jump_out(&mut other, position);
            other.children = 0;
            self.state.threads[number as usize] = other;
            self.wake(number)?;
        }
        if !over && let Some(position) = inside(thread) {
            self.jump_out(thread, position);
        }
        if over {
            self.unwind(thread, 0);
        }
        Ok(over)
    }

    /// Goes to the end of a block.
    fn jump_out(&mut self, thread: &mut Thread, position: usize) {
        let block = thread.blocks[position];
        thread.blocks.truncate(position);
        self.unwind(thread, block.calls);
        thread.stack.truncate(block.stack);
        thread.pc = block.end;
    }

    /// Ends all branches of a process, and theirs. Returns whether the present
    /// process is among them, whose place does not know its parent.
    fn end_branches(&mut self, parent: u32, own_parent: Option<u32>) -> bool {
        let mut over = false;
        let mut ended = vec![parent];
        while let Some(parent) = ended.pop() {
            over |= own_parent == Some(parent);
            for number in (0..).take(self.state.threads.len()) {
                let place = &mut self.state.threads[number as usize];
                if place.alive && place.parent == Some(parent) {
                    let thread = std::mem::take(place);
                    self.remove(number, thread);
                    ended.push(number);
                }
            }
        }
        over
    }

    /// Lets a process wait for events.
    pub fn wait_for(&mut self, watch: u32, number: u32, thread: &mut Thread) -> Outcome {
        let program = self.program;
        let terms = &program.program.watches[watch as usize];
        thread.watch = Some(watch);
        thread.seen.clear();
        for term in terms {
            let seen = match term.watched {
                Watched::Code(entry) => Some(self.evaluate(entry, thread.frame)?),
                _ => None,
            };
            thread.seen.push(seen);
        }
        for (index, term) in (0..).zip(terms) {
            for signal in &term.inputs {
                let waiter = Waiter { thread: number, generation: thread.generation, term: index };
                self.add_waiter(*signal, waiter);
            }
        }
        Ok(())
    }

    fn add_waiter(&mut self, signal: SignalId, waiter: Waiter) {
        let threads = &self.state.threads;
        let waiters = &mut self.state.waiting[signal as usize];
        if waiters.list.len() >= waiters.full {
            // Others may have gone on because of another signal.
            waiters.list.retain(|own| {
                own.thread == waiter.thread && own.generation == waiter.generation
                    || threads
                        .get(own.thread as usize)
                        .is_some_and(|thread| thread.alive && thread.generation == own.generation)
            });
            waiters.full = waiters.list.len() * 2 + 8;
        }
        waiters.list.push(waiter);
    }

    /// Lets all processes go on that wait for a change of a signal. For a
    /// vector, there is its value before.
    pub fn notify(&mut self, signal: SignalId, before: Option<&Bits>) -> Outcome {
        if self.state.waiting[signal as usize].list.is_empty() {
            return Ok(());
        }
        let list = std::mem::take(&mut self.state.waiting[signal as usize].list);
        self.spend(list.len() as u64 / 4)?;
        let mut kept = Vec::with_capacity(list.len());
        for waiter in list {
            let thread = &self.state.threads[waiter.thread as usize];
            if !thread.alive || thread.generation != waiter.generation {
                continue;
            }
            let Some(watch) = thread.watch else { continue };
            let program = self.program;
            let term = &program.program.watches[watch as usize][waiter.term as usize];
            if self.fires(term, waiter, signal, before)? {
                self.wake(waiter.thread)?;
            } else {
                kept.push(waiter);
            }
        }
        // Nothing was added, since only running processes begin to wait.
        self.state.waiting[signal as usize].list = kept;
        Ok(())
    }

    fn fires(
        &mut self,
        term: &Term,
        waiter: Waiter,
        signal: SignalId,
        before: Option<&Bits>,
    ) -> Outcome<bool> {
        let entry = match (term.watched, before) {
            (Watched::Code(entry), _) => entry,
            (Watched::Signal, None) => return Ok(true),
            (Watched::Bit(_), None) => return Ok(false),
            (Watched::Bit(bit), Some(before)) => {
                let after = self.bit(signal, bit);
                return Ok(passes(term.edge, before.get(bit), after));
            }
            (Watched::Signal, Some(before)) => {
                let after = self.bit(signal, 0);
                return Ok(term.edge == Edge::Any || passes(term.edge, before.get(0), after));
            }
        };
        let frame = self.state.threads[waiter.thread as usize].frame;
        let after = self.evaluate(entry, frame)?;
        let seen = &mut self.state.threads[waiter.thread as usize].seen[waiter.term as usize];
        let before = seen.replace(after.clone());
        Ok(match (before, after) {
            (Some(Value::Bits(before)), Value::Bits(after)) if term.edge == Edge::Any => {
                Binary::Different.apply(&before, &after).is_true() == Some(true)
            }
            (Some(Value::Bits(before)), Value::Bits(after)) => {
                passes(term.edge, before.get(0), after.get(0))
            }
            (Some(Value::Real(before)), Value::Real(after)) => {
                term.edge == Edge::Any && before.to_bits() != after.to_bits()
            }
            _ => false,
        })
    }

    fn bit(&self, signal: SignalId, bit: u32) -> Bit {
        match &self.state.values[signal as usize] {
            Stored::Bits(bits) => bits.get(bit),
            _ => Bit::X,
        }
    }
}
