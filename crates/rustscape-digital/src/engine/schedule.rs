//! The order of events.

use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::compiled::Compiled;
use super::machine::Slot;
use super::threads::Thread;
use super::{
    Driving, Dump, Event, MOST_EVENTS, Outcome, Recording, Run, State, Stored, Update, Waiters,
};
use crate::bits::{Bit, Bits};
use crate::program::{ProcessKind, SignalKind};
use crate::show::TimeFormat;

/// How many entries an event counts for: more if its value needs much memory.
fn weight(value: &Slot) -> usize {
    match value {
        Slot::Bits(bits) => 1 + bits.words().len() / 4,
        _ => 1,
    }
}

impl Stored {
    pub fn new(kind: &SignalKind) -> Self {
        match kind {
            SignalKind::Net { width, .. } => Self::Bits(Bits::filled(*width, Bit::Z)),
            SignalKind::Bits(width) => Self::Bits(Bits::unknown(*width)),
            SignalKind::Real | SignalKind::RealNet { .. } => Self::Real(0.0),
            SignalKind::Array { width, length } => {
                Self::Array(Arc::new(vec![Bits::unknown(*width); *length as usize]))
            }
            SignalKind::RealArray(length) => Self::RealArray(Arc::new(vec![0.0; *length as usize])),
            SignalKind::Event => Self::Event,
        }
    }
}

impl State {
    pub fn new(program: &Compiled) -> Self {
        let own = &program.program;
        let drivers = own.drivers.iter().map(|driver| {
            let table = |source: &_| match source {
                crate::program::Source::Table { table, .. } => Some(&own.tables[*table as usize]),
                _ => None,
            };
            let table = table(&driver.source);
            Driving {
                value: Bits::unknown(driver.targets.iter().map(|part| part.width).sum()),
                doubtful: false,
                pending: None,
                generation: 0,
                queued: false,
                inputs: Bits::unknown(table.map_or(1, |table| table.inputs)),
                state: table.and_then(|table| table.state).unwrap_or(Bit::X),
            }
        });
        Self {
            time: 0,
            started: false,
            ended: None,
            values: own.signals.iter().map(|signal| Stored::new(&signal.kind)).collect(),
            drivers: drivers.collect(),
            late: BTreeMap::new(),
            outside: BTreeMap::new(),
            pieces: BTreeMap::new(),
            bound: vec![None; own.bindings.len()],
            active: VecDeque::new(),
            inactive: VecDeque::new(),
            updates: Vec::new(),
            future: BTreeMap::new(),
            events: 0,
            waiting: vec![Waiters::default(); own.signals.len()],
            threads: Vec::new(),
            free_threads: Vec::new(),
            frames: Vec::new(),
            free_frames: Vec::new(),
            locals: 0,
            steps: 0,
            strobes: Vec::new(),
            monitor: None,
            monitoring: true,
            seed: 0.0,
            time_format: TimeFormat { unit: own.tick, digits: 0, suffix: String::new(), width: 20 },
            messages: Vec::new(),
            recording: Recording::default(),
            moments: Vec::new(),
            written: 0,
            recorded: 0,
            dump: Dump::default(),
        }
    }

    /// Whether something is left to do at the present time.
    pub fn is_busy(&self) -> bool {
        !(self.active.is_empty()
            && self.inactive.is_empty()
            && self.updates.is_empty()
            && self.strobes.is_empty()
            && self.recording.changed.is_empty()
            && self.recording.wanted.is_none())
    }
}

impl Run<'_> {
    /// Finds the first values of all nets.
    pub fn prepare(&mut self) {
        for signal in (0..).take(self.program.links.len()) {
            if let SignalKind::Net { width, decay, .. } =
                &self.program.program.signals[signal as usize].kind
            {
                if decay.is_some() {
                    self.state.late.entry(signal).or_default().alone =
                        vec![Some(0); *width as usize];
                }
                let value = self.resolved(signal, *width);
                self.state.values[signal as usize] = Stored::Bits(value);
            }
        }
    }

    /// Everything that starts at the time zero.
    pub fn start(&mut self) -> Outcome {
        self.state.started = true;
        let program = &self.program.program;
        let processes = |kind| program.processes.iter().filter(move |own| own.kind == kind);
        for setup in processes(ProcessKind::Setup) {
            self.evaluate_nothing(setup.entry)?;
        }
        for driver in (0..).take(program.drivers.len()) {
            self.queue_driver(driver)?;
        }
        for (signal, late) in &self.state.late.clone() {
            if !late.alone.is_empty() {
                self.age(*signal)?;
            }
        }
        for kind in [ProcessKind::Always, ProcessKind::Initial] {
            for process in processes(kind) {
                self.spawn(Thread { pc: process.entry, ..Thread::default() })?;
            }
        }
        Ok(())
    }

    /// Counts entries in a queue.
    fn count(&mut self, entries: usize) -> Outcome {
        self.state.events += entries;
        if self.state.events > MOST_EVENTS {
            let message = "the events that wait at the same time need too much memory";
            return Err(self.failure("too-large", message));
        }
        Ok(())
    }

    pub fn activate(&mut self, event: Event) -> Outcome {
        self.count(1)?;
        self.state.active.push_back(event);
        Ok(())
    }

    /// For the same time, after all that is active.
    pub fn defer(&mut self, event: Event) -> Outcome {
        self.count(1)?;
        self.state.inactive.push_back(event);
        Ok(())
    }

    pub fn update(&mut self, update: Update) -> Outcome {
        self.count(weight(&update.value))?;
        self.state.updates.push(update);
        Ok(())
    }

    /// After some ticks, of which there is at least one. What would come after
    /// the end of time never comes.
    pub fn later(&mut self, delay: u64, event: Event) -> Outcome {
        let Some(time) = self.state.time.checked_add(delay) else { return Ok(()) };
        self.count(match &event {
            Event::Update(update) => weight(&update.value),
            _ => 1,
        })?;
        self.state.future.entry(time).or_default().push(event);
        Ok(())
    }

    /// A message with the present time.
    pub fn failure(&self, code: &'static str, message: impl Into<String>) -> Diagnostic {
        let message = format!("{} at {}", message.into(), self.shown_time());
        Diagnostic::error(code, message)
    }

    pub fn shown_time(&self) -> String {
        // Decimal digits only, so nothing is rounded.
        let tick = self.program.program.tick;
        let units = [(0, "s"), (-3, "ms"), (-6, "us"), (-9, "ns"), (-12, "ps"), (-15, "fs")];
        let unit = units.iter().rfind(|(power, _)| *power >= tick).unwrap_or(&units[0]);
        let digits = u32::try_from(unit.0 - tick).unwrap_or(0);
        let scale = 10_u64.saturating_pow(digits);
        let (whole, rest) = (self.state.time / scale, self.state.time % scale);
        if rest == 0 {
            return format!("{whole} {}", unit.1);
        }
        let rest = format!("{rest:0>width$}", width = digits as usize);
        format!("{whole}.{} {}", rest.trim_end_matches('0'), unit.1)
    }

    /// Goes to the next time with events, unless some are left at the present
    /// one, and does all of them.
    pub fn step(&mut self) -> Outcome {
        if !self.state.started {
            self.start()?;
        } else if !self.state.is_busy()
            && let Some((time, events)) = self.state.future.pop_first()
        {
            self.state.time = time;
            for event in events {
                match event {
                    Event::Update(update) => self.state.updates.push(*update),
                    event => self.state.active.push_back(event),
                }
            }
        }
        self.state.steps = 0;
        self.moment()?;
        self.record();
        Ok(())
    }

    /// Does everything at the present time.
    fn moment(&mut self) -> Outcome {
        while self.state.ended.is_none() {
            if let Some(event) = self.state.active.pop_front() {
                self.state.events -= 1;
                self.happen(event)?;
            } else if !self.state.inactive.is_empty() {
                std::mem::swap(&mut self.state.active, &mut self.state.inactive);
            } else if self.state.updates.is_empty() {
                return self.observe();
            } else {
                // In the order in which they were scheduled.
                let updates = std::mem::take(&mut self.state.updates);
                self.state.events -= updates.iter().map(|own| weight(&own.value)).sum::<usize>();
                for update in updates {
                    let Update { signal, element, part, value } = update;
                    self.write(signal, element, part, value)?;
                }
            }
        }
        Ok(())
    }

    fn happen(&mut self, event: Event) -> Outcome {
        if let Err(error) = self.spend(1) {
            let Event::Evaluate(driver) = event else { return Err(error) };
            let source = &self.program.program.drivers[driver as usize].source;
            return Err(self.program.at(error, source.entry()));
        }
        match event {
            Event::Resume(thread, generation) => self.resume(thread, generation),
            Event::Evaluate(driver) => self.drive(driver),
            Event::Drive(driver, generation) => self.arrive(driver, generation),
            Event::Net(signal, generation) => self.settle(signal, generation),
            Event::Decay(signal) => self.decay(signal),
            Event::Bind(binding) => self.bind(binding),
            Event::Update(update) => {
                let Update { signal, element, part, value } = *update;
                self.write(signal, element, part, value)
            }
        }
    }

    /// Takes steps from what may be done without time going on.
    pub fn spend(&mut self, steps: u64) -> Outcome {
        self.state.steps = self.state.steps.saturating_add(steps);
        if self.state.steps <= self.settings.steps {
            return Ok(());
        }
        let message = "time does not go on: a loop has no delay, or signals change each other \
            without an end,";
        let help = "a loop needs a delay or an event, such as `#1` or `@(posedge clock)`";
        Err(self.failure("endless-loop", message).help(help))
    }
}
