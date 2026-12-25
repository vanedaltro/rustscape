//! Runs a program.

mod access;
mod check;
mod compiled;
mod files;
mod machine;
mod nets;
mod output;
mod schedule;
mod threads;

use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use crate::bits::{Bit, Bits};
use crate::program::{Address, Program, SignalId};
use crate::show::{Shown, TimeFormat, Value};
use compiled::Compiled;
use machine::Slot;
use threads::Thread;

type Outcome<T = ()> = Result<T, Diagnostic>;

/// Entries that may wait in all queues together. A long vector counts as
/// several.
const MOST_EVENTS: usize = 4_000_000;

/// Processes that may exist at the same time.
const MOST_THREADS: usize = 200_000;

/// Activations of routines within each other.
const MOST_CALLS: usize = 10_000;

/// Words of 64 bits that all activations of routines may have together.
const MOST_LOCALS: usize = 1 << 24;

/// Bytes of output that may wait to be taken.
const MOST_OUTPUT: usize = 256 << 20;

/// Options of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// Directories in which `$readmemh` and `$readmemb` look for files, one
    /// after the other.
    pub directories: Vec<PathBuf>,
    /// Operations that may be done without time going on. More are taken for
    /// an endless loop.
    pub steps: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { directories: vec![PathBuf::new()], steps: 50_000_000 }
    }
}

/// How an advance ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The time was reached, and something will happen later.
    Reached,
    /// The time was reached, and nothing will happen any more.
    Idle,
    /// `$stop`: the run can go on.
    Stopped,
    /// `$finish`: the run is over.
    Finished,
}

/// Values that were recorded at one time.
#[derive(Debug, Clone, PartialEq)]
pub struct Moment {
    /// The time in ticks.
    pub time: u64,
    /// Why they were recorded.
    pub record: Record,
    /// Positions in [`Program::items`] with their values at the end of this
    /// time. A named event has one bit.
    pub values: Vec<(u32, Value)>,
}

/// Why values were recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Record {
    /// They have changed.
    Changes,
    /// Recording has begun; all selected values are there.
    Begin,
    /// Recording pauses; the values count as unknown from here on.
    Off,
    /// It goes on; all values are there.
    On,
    /// All values were asked for.
    All,
}

/// What the program itself wants to be recorded.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dump {
    /// The file that `$dumpfile` names.
    pub file: Option<String>,
    /// The size in bytes after which `$dumplimit` ends the file.
    pub limit: Option<u64>,
}

/// An event in a queue.
#[derive(Debug, Clone)]
enum Event {
    /// A process goes on, unless something else has happened to it.
    Resume(u32, u64),
    /// The inputs of a driver have changed.
    Evaluate(u32),
    /// A delayed value of a driver arrives, unless it was replaced.
    Drive(u32, u64),
    /// A delayed value of a net arrives, unless it was replaced.
    Net(SignalId, u64),
    /// Charges of a net may be old enough to be lost.
    Decay(SignalId),
    /// The inputs of a procedural continuous assignment have changed.
    Bind(u32),
    /// A non-blocking assignment.
    Update(Box<Update>),
}

/// The index of an element, if it is known.
#[derive(Debug, Clone, Copy)]
struct Element(Option<i64>);

/// A non-blocking assignment whose operands are known.
#[derive(Debug, Clone)]
struct Update {
    signal: SignalId,
    /// The element, if it is one of an array.
    element: Option<Element>,
    /// The first bit and the width of a part.
    part: Option<(Option<i64>, u32)>,
    value: Slot,
}

#[derive(Debug, Clone)]
enum Stored {
    Bits(Bits),
    Real(f64),
    Array(Arc<Vec<Bits>>),
    RealArray(Arc<Vec<f64>>),
    Event,
}

/// The state of a driver.
#[derive(Debug, Clone)]
struct Driving {
    value: Bits,
    /// It may be off instead.
    doubtful: bool,
    /// A value on its way.
    pending: Option<(Bits, bool)>,
    generation: u64,
    /// Its evaluation is in the queue.
    queued: bool,
    /// The inputs of a table at the last evaluation, and its state.
    inputs: Bits,
    state: Bit,
}

/// What a net with a delay or a charge needs.
#[derive(Debug, Clone, Default)]
struct Late {
    pending: Option<Bits>,
    generation: u64,
    /// Since when each bit has no driver, if it has none.
    alone: Vec<Option<u64>>,
}

/// Bits of a signal that a procedural continuous assignment holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    binding: u32,
    force: bool,
    /// The lowest bit in the signal, and in the value of the binding.
    offset: u32,
    from: u32,
    width: u32,
}

/// A process that waits for a change of a signal.
#[derive(Debug, Clone, Copy)]
struct Waiter {
    thread: u32,
    generation: u64,
    term: u32,
}

#[derive(Debug, Clone, Default)]
struct Waiters {
    list: Vec<Waiter>,
    /// The length at which old entries are removed.
    full: usize,
}

#[derive(Debug, Clone)]
struct Monitor {
    show: u32,
    last: Option<Vec<Shown>>,
}

/// What is recorded.
#[derive(Debug, Clone, Default)]
struct Recording {
    selected: Vec<bool>,
    /// Recording has not been paused.
    on: bool,
    /// The caller has chosen, so the program has no say.
    outside: bool,
    changed: Vec<u32>,
    marked: Vec<bool>,
    /// What to write at the end of the moment.
    wanted: Option<Record>,
}

/// Everything that changes during a run.
#[derive(Debug, Clone)]
struct State {
    time: u64,
    started: bool,
    ended: Option<Status>,
    values: Vec<Stored>,
    drivers: Vec<Driving>,
    late: BTreeMap<SignalId, Late>,
    /// What the caller drives.
    outside: BTreeMap<SignalId, Bits>,
    pieces: BTreeMap<SignalId, Vec<Piece>>,
    /// The values of the bindings that hold something.
    bound: Vec<Option<Value>>,
    active: VecDeque<Event>,
    inactive: VecDeque<Event>,
    updates: Vec<Update>,
    future: BTreeMap<u64, Vec<Event>>,
    /// Entries in all queues.
    events: usize,
    waiting: Vec<Waiters>,
    threads: Vec<Thread>,
    free_threads: Vec<u32>,
    frames: Vec<Vec<Stored>>,
    free_frames: Vec<u32>,
    /// Words in all frames, and in the values that new processes begin with.
    locals: usize,
    /// Operations since time went on.
    steps: u64,
    strobes: Vec<u32>,
    monitor: Option<Monitor>,
    monitoring: bool,
    seed: f64,
    time_format: TimeFormat,
    messages: Vec<(u64, String)>,
    recording: Recording,
    moments: Vec<Moment>,
    /// Bytes in messages, about.
    written: usize,
    /// Bytes in moments, about.
    recorded: usize,
    dump: Dump,
}

/// The state of an engine at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot(Box<State>);

/// A running design.
#[derive(Debug, Clone)]
pub struct Engine {
    program: Arc<Compiled>,
    settings: Settings,
    state: State,
}

/// The program and the state while something runs.
struct Run<'e> {
    program: &'e Compiled,
    settings: &'e Settings,
    state: &'e mut State,
}

impl Engine {
    /// Prepares a run at the time zero.
    ///
    /// # Errors
    ///
    /// Fails if the program refers to something that it does not have.
    pub fn new(program: Program, settings: Settings) -> Outcome<Self> {
        check::check(&program)?;
        let program = Arc::new(Compiled::new(program));
        let state = State::new(&program);
        let mut engine = Self { program, settings, state };
        engine.run().prepare();
        Ok(engine)
    }

    fn run(&mut self) -> Run<'_> {
        Run { program: &self.program, settings: &self.settings, state: &mut self.state }
    }

    /// The program.
    #[must_use]
    pub fn program(&self) -> &Program {
        &self.program.program
    }

    /// The present time in ticks.
    #[must_use]
    pub const fn time(&self) -> u64 {
        self.state.time
    }

    /// When the next event happens, as far as it is known. This is the present
    /// time if there is still something to do now.
    #[must_use]
    pub fn next_time(&self) -> Option<u64> {
        if self.state.ended == Some(Status::Finished) {
            return None;
        }
        if !self.state.started || self.state.is_busy() {
            return Some(self.state.time);
        }
        self.state.future.keys().next().copied()
    }

    /// Does everything up to a time, and at this time. The time is then the
    /// present one, unless the run has ended before. A time in the past only
    /// does what is left at the present time.
    ///
    /// # Errors
    ///
    /// Fails if the design does not let time go on, or needs too much memory.
    /// The engine must then not be used any more, except to restore a
    /// snapshot.
    pub fn advance(&mut self, time: u64) -> Outcome<Status> {
        loop {
            match self.next_time().filter(|next| *next <= time) {
                Some(_) => {
                    let status = self.step()?;
                    if matches!(status, Status::Stopped | Status::Finished) {
                        return Ok(status);
                    }
                }
                None if self.state.ended == Some(Status::Finished) => return Ok(Status::Finished),
                None => {
                    self.state.time = self.state.time.max(time);
                    self.state.steps = 0;
                    return Ok(self.status());
                }
            }
        }
    }

    /// Gives all variables their first values, before any process runs. Values
    /// that are set later, but before the first advance, then stay.
    ///
    /// # Errors
    ///
    /// As [`Engine::advance`].
    pub fn prepare(&mut self) -> Outcome<()> {
        if self.state.started { Ok(()) } else { self.run().start() }
    }

    /// Makes a time the present one, without what happens at this time. What is
    /// due before happens. Values that are set then come before it.
    ///
    /// # Errors
    ///
    /// As [`Engine::advance`].
    pub fn approach(&mut self, time: u64) -> Outcome<Status> {
        if time > self.state.time {
            let status = self.advance(time - 1)?;
            if matches!(status, Status::Stopped | Status::Finished) {
                return Ok(status);
            }
            self.state.time = time;
        }
        Ok(self.status())
    }

    /// Does everything at the time of the next event, which becomes the
    /// present one.
    ///
    /// # Errors
    ///
    /// As [`Engine::advance`].
    pub fn step(&mut self) -> Outcome<Status> {
        if self.state.ended == Some(Status::Finished) {
            return Ok(Status::Finished);
        }
        self.state.ended = None;
        self.run().step()?;
        Ok(self.status())
    }

    fn status(&self) -> Status {
        self.state.ended.unwrap_or_else(|| {
            if self.next_time().is_some() { Status::Reached } else { Status::Idle }
        })
    }

    /// Runs code of the program on its own and returns the value that it
    /// leaves. Nothing else happens, so it must not wait.
    ///
    /// # Errors
    ///
    /// Fails if it does not end, leaves nothing, or needs too much memory.
    pub fn evaluate(&mut self, entry: Address) -> Outcome<Value> {
        self.state.steps = 0;
        self.run().evaluate(entry, None)
    }

    /// Finds an item by its path, such as `top.counter.q`.
    #[must_use]
    pub fn find(&self, path: &str) -> Option<u32> {
        self.program.by_path.get(path).copied()
    }

    /// The path of an item.
    #[must_use]
    pub fn path(&self, item: u32) -> Option<String> {
        let item = self.program.program.items.get(item as usize)?;
        Some(self.program.path(item))
    }

    /// The present value of an item. An array and an event have none.
    #[must_use]
    pub fn value(&self, item: u32) -> Option<Value> {
        let parts = &self.program.program.items.get(item as usize)?.parts;
        self.state.item(parts)
    }

    /// An element of an array, counted from the first index in its
    /// declaration.
    #[must_use]
    pub fn element(&self, item: u32, element: usize) -> Option<Value> {
        let [part] = self.program.program.items.get(item as usize)?.parts[..] else { return None };
        match self.state.values.get(part.signal as usize)? {
            Stored::Array(words) => words.get(element).cloned().map(Value::Bits),
            Stored::RealArray(words) => words.get(element).copied().map(Value::Real),
            _ => None,
        }
    }

    /// Gives an item a value from outside at the present time; what follows
    /// from it happens with the next advance. A net gets one more driver, of
    /// the usual strength, which stays until the next call; `z` turns it off.
    /// Returns whether the item can have such a value.
    ///
    /// # Errors
    ///
    /// As [`Engine::advance`].
    pub fn set(&mut self, item: u32, value: &Value) -> Outcome<bool> {
        let Some(item) = self.program.program.items.get(item as usize) else { return Ok(false) };
        let parts = item.parts.clone();
        self.run().set(&parts, value)
    }

    /// Copies the complete state.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot(Box::new(self.state.clone()))
    }

    /// Goes back to a state of an engine with the same program. Messages and
    /// moments that were taken since then stay taken.
    pub fn restore(&mut self, snapshot: &Snapshot) {
        self.state.clone_from(&snapshot.0);
    }

    /// Records the changes of some items from the present time on. The tasks
    /// of the program for this have no effect then.
    pub fn record(&mut self, items: &[u32]) {
        self.state.recording.outside = false;
        self.run().select(items);
        self.state.recording.outside = true;
    }

    /// Forgets what was selected and recorded, and begins again at the present
    /// time with other items.
    pub fn record_anew(&mut self, items: &[u32]) {
        self.state.recording = Recording::default();
        self.take_moments();
        self.record(items);
        // Otherwise the first step does this, when all values are there.
        if self.state.started {
            self.run().record();
        }
    }

    /// Whether anything is recorded.
    #[must_use]
    pub fn is_recording(&self) -> bool {
        self.state.recording.selected.contains(&true)
    }

    /// Whether an item is recorded.
    #[must_use]
    pub fn is_recorded(&self, item: u32) -> bool {
        self.state.recording.selected.get(item as usize).copied().unwrap_or(false)
    }

    /// What was recorded since the last call.
    pub fn take_moments(&mut self) -> Vec<Moment> {
        self.state.recorded = 0;
        std::mem::take(&mut self.state.moments)
    }

    /// What the program has written since the last call, with the times.
    pub fn take_messages(&mut self) -> Vec<(u64, String)> {
        self.state.written = 0;
        std::mem::take(&mut self.state.messages)
    }

    /// What the program says about the file for its recorded values.
    #[must_use]
    pub const fn dump(&self) -> &Dump {
        &self.state.dump
    }
}
