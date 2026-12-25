//! Runs both parts together.
//!
//! The analog part leads: it makes a step, and the digital part then does what
//! is due up to its end. If a digital event within the step changes something
//! for the analog part, the step is taken back and made again up to this
//! event. If the digital part reads analog values, no step passes a digital
//! event in the first place, so that each sees the values of its own time.
//!
//! Digital time is a whole number of ticks. An analog crossing comes to the
//! digital part at the first tick that is not before it.

use std::collections::VecDeque;

use super::{Counter, Feed, Giver, MixedModel, Taker};
use crate::Diagnostic;
use crate::Level;
use crate::digital::{self, Bit, Bits, Engine, Moment, Status, Value};
use crate::results::Results as Recorded;
use crate::session::signals::Recorded as DigitalRecord;
use crate::session::simulation::exclusive;
use crate::session::{DigitalModel, Error, Options, Outcome, Results, Simulation, Snapshot};
use crate::solver::{Cancel, Progress, Start};
use crate::verilog::Plane;

/// How often both parts may answer each other at one time.
const ROUNDS: usize = 10_000;

/// How often the start is tried until both parts agree.
const STARTS: usize = 100;

/// The most steps without leading after one that was taken back.
const CAUTION: u32 = 64;

/// The size of the longest tick that a program in Verilog-AMS can have, as a
/// power of ten.
const FEMTO: i32 = -15;

/// Picoseconds in a second.
const PICO: f64 = 1e12;

/// A change of a pin at an exact time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Edge {
    /// The time in picoseconds since the beginning of the run.
    pub time: u64,
    /// The position in [`MixedModel::pins`].
    pub pin: usize,
    /// The level from this time on.
    pub level: bool,
}

/// Something that a program wrote during a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// The time in seconds.
    pub time: f64,
    /// How serious it is. The digital part only informs.
    pub level: Level,
    /// The text, for ordinary output with its line breaks.
    pub text: String,
}

/// What the coupling remembers.
#[derive(Debug, Clone)]
struct Memory {
    /// What each input has, if it has something yet.
    given: Vec<Option<f64>>,
    /// How far each counter was seen.
    seen: Vec<f64>,
    /// What each sampled value was.
    sampled: Vec<Option<f64>>,
    /// The levels of the pins.
    pins: Vec<bool>,
    /// The state of each event, which changes when it happens.
    events: Vec<bool>,
    /// Crossings for the digital part.
    crossed: Vec<(Taker, bool)>,
    /// Edges that are still to come, by time.
    edges: VecDeque<Edge>,
    /// The digital time up to which no step may go.
    barrier: Option<u64>,
    /// How many steps not to lead, and how many after the next failure.
    caution: u32,
    penalty: u32,
}

/// The state of both parts at one moment.
#[derive(Debug, Clone)]
pub struct MixedSnapshot {
    analog: Snapshot,
    engine: Option<digital::Snapshot>,
    memory: Memory,
    finished: bool,
    recording: Option<Recording>,
}

/// A run of a model with a digital and an analog part.
///
/// Everything happens at the same times however the run is divided into
/// advances.
#[derive(Debug)]
pub struct MixedSimulation {
    model: MixedModel,
    analog: Simulation,
    pub(super) engine: Option<Engine>,
    memory: Memory,
    started: bool,
    finished: bool,
    /// Whether the digital part asked for a pause.
    paused: bool,
    /// What was written and which pins have changed since someone asked.
    written: Vec<Written>,
    moments: Vec<Moment>,
    changes: Vec<Edge>,
    /// What [`record_digital`](Self::record_digital) wants, and has.
    pub(super) recording: Option<Recording>,
    taken_back: u64,
}

/// Digital values that the run itself keeps.
#[derive(Debug, Clone)]
pub(super) struct Recording {
    pub items: Vec<u32>,
    pub recorded: DigitalRecord,
}

fn endless(time: f64) -> Diagnostic {
    let text = format!("the digital and the analog part keep changing each other at {time} s");
    Diagnostic::error("endless-loop", text)
        .help("a delay or a transition time in one of the two ends such a loop")
}

/// The first picosecond that is not before a time.
fn picoseconds(time: f64) -> u64 {
    let near = (time * PICO).round();
    let near = if near / PICO < time { near + 1.0 } else { near };
    whole(near)
}

/// A time in ticks; saturates.
#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "this is meant")]
fn whole(number: f64) -> u64 {
    number as u64
}

#[expect(clippy::cast_precision_loss, reason = "rounding to the nearest is right")]
fn number(value: u64) -> f64 {
    value as f64
}

impl MixedSimulation {
    pub(super) fn new(model: &MixedModel, options: &Options) -> Outcome<Self> {
        let mut options = options.clone();
        if model.analog().inner().symbol_count() == 0 && options.record == ["**"] {
            // Everything is digital.
            options.record.clear();
        }
        let analog = model.analog().simulate(&options)?;
        let engine = model.digital().map(DigitalModel::engine).transpose()?;
        let coupling = &model.coupling;
        let memory = Memory {
            given: vec![None; coupling.feeds.len()],
            seen: vec![0.0; coupling.counters.len()],
            sampled: vec![None; coupling.samples.len()],
            pins: vec![false; coupling.pins.len()],
            events: vec![false; coupling.counters.len()],
            crossed: Vec::new(),
            edges: VecDeque::new(),
            barrier: None,
            caution: 0,
            penalty: 1,
        };
        Ok(Self {
            model: model.clone(),
            analog,
            engine,
            memory,
            started: false,
            finished: false,
            paused: false,
            written: Vec::new(),
            moments: Vec::new(),
            changes: Vec::new(),
            recording: None,
            taken_back: 0,
        })
    }

    /// The model.
    #[must_use]
    pub fn model(&self) -> &MixedModel {
        &self.model
    }

    /// The analog part of the run, with its variables and results.
    #[must_use]
    pub fn analog(&self) -> &Simulation {
        &self.analog
    }

    /// The analog part, to set parameters and inputs that nothing else gives.
    /// Only this simulation may let time go on.
    pub fn analog_mut(&mut self) -> &mut Simulation {
        &mut self.analog
    }

    /// The digital part of the run, with its nets and variables.
    #[must_use]
    pub fn digital(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    /// The present time in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.analog.time()
    }

    /// How many steps of the analog part were taken back because of digital
    /// events within them.
    #[must_use]
    pub const fn steps_taken_back(&self) -> u64 {
        self.taken_back
    }

    /// The results of the analog part so far.
    #[must_use]
    pub fn results(&self) -> Results {
        self.analog.results()
    }

    /// The present level of a pin.
    #[must_use]
    pub fn level(&self, pin: usize) -> Option<bool> {
        self.memory.pins.get(pin).copied()
    }

    /// Records the changes of digital values, by the positions of
    /// [`digital::Program::items`], from the present time on, for
    /// [`take_moments`](Self::take_moments).
    pub fn record(&mut self, items: &[u32]) {
        self.recording = None;
        if let Some(engine) = &mut self.engine {
            engine.record(items);
        }
    }

    /// The changes of digital values since the last call.
    pub fn take_moments(&mut self) -> Vec<Moment> {
        std::mem::take(&mut self.moments)
    }

    /// What both parts have written since the last call, in its order.
    pub fn take_messages(&mut self) -> Vec<Written> {
        std::mem::take(&mut self.written)
    }

    /// Gives a digital net or variable a value from outside, from the present
    /// time on. A net gets one more driver, which `z` turns off.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, or it cannot have this value.
    pub fn set_digital(&mut self, path: &str, value: &Value) -> Outcome<()> {
        self.start()?;
        let tick = self.present(self.time());
        let Some(engine) = &mut self.engine else {
            let text = "the model has no digital part";
            return Err(Diagnostic::error("invalid-request", text).into());
        };
        let Some(item) = engine.find(path) else {
            let text = format!("there is no digital net or variable `{path}`");
            return Err(Diagnostic::error("unknown-name", text).into());
        };
        // The digital part has only come to its last event.
        let result =
            engine.approach(tick).and_then(|status| Ok((status, engine.set(item, value)?)));
        let result = result.map(|(status, set)| {
            self.note(status);
            set
        });
        match result {
            Ok(true) => Ok(()),
            Ok(false) => {
                let text = format!("`{path}` cannot have such a value");
                Err(Diagnostic::error("invalid-value", text).into())
            }
            Err(error) => Err(self.explain(error)),
        }
    }

    /// Saves the present state of both parts.
    #[must_use]
    pub fn snapshot(&self) -> MixedSnapshot {
        MixedSnapshot {
            analog: self.analog.snapshot(),
            engine: self.engine.as_ref().map(Engine::snapshot),
            memory: self.memory.clone(),
            finished: self.finished,
            recording: self.recording.clone(),
        }
    }

    /// Returns to a state of a run of the same model. Edges and messages that
    /// were taken since then stay taken.
    ///
    /// # Errors
    ///
    /// Fails if the snapshot belongs to another model.
    pub fn restore(&mut self, snapshot: &MixedSnapshot) -> Outcome<()> {
        self.analog.restore(&snapshot.analog)?;
        if let (Some(engine), Some(state)) = (&mut self.engine, &snapshot.engine) {
            engine.restore(state);
        }
        self.memory = snapshot.memory.clone();
        self.started = self.analog.is_started();
        (self.finished, self.paused) = (snapshot.finished, false);
        self.written.clear();
        self.moments.clear();
        self.changes.clear();
        self.restore_recording(snapshot.recording.as_ref());
        Ok(())
    }

    // --- Running

    /// Advances to a time in seconds.
    ///
    /// # Errors
    ///
    /// Fails if the time is in the past, one of the parts cannot go on, or they
    /// keep changing each other at the same time.
    pub fn advance_to(&mut self, time: f64) -> Outcome<Progress> {
        loop {
            if let Some(progress) = self.advance_once(time)? {
                return Ok(progress);
            }
        }
    }

    /// Makes a single step towards a time in seconds, and returns how the
    /// advance has ended, or nothing if more steps are needed. Between two
    /// steps, a program can take what was written and recorded.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_once(&mut self, time: f64) -> Outcome<Option<Progress>> {
        self.check_time(time)?;
        self.start()?;
        if self.finished {
            return Ok(Some(Progress::Finished));
        }
        if let Some(progress) = self.settle()? {
            return Ok(Some(progress));
        }
        self.check_recording()?;
        if self.time() >= time {
            return Ok(Some(Progress::Reached));
        }
        if self.analog.canceller().take() {
            return Ok(Some(Progress::Cancelled));
        }
        self.lead(time)?;
        Ok(None)
    }

    /// Fails for a time that no advance can reach.
    fn check_time(&self, time: f64) -> Outcome<()> {
        if !time.is_finite() || time < self.time() {
            let text = format!("cannot advance from {} s to {time} s", self.time());
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        if self.engine.is_some() && self.tick(time) == u64::MAX {
            let text = format!("the digital part cannot count its time up to {time} s");
            // A `timescale` can make ticks finer, but not coarser than these.
            let help = if self.model.program().is_some_and(|program| program.tick == FEMTO) {
                "it counts femtoseconds, which is enough for five hours"
            } else {
                "a coarser precision in `` `timescale `` allows longer runs"
            };
            return Err(Diagnostic::error("too-large", text).help(help).into());
        }
        Ok(())
    }

    /// Advances to the `stop` time of the options.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn run(&mut self) -> Outcome<Progress> {
        self.advance_to(self.analog.options().stop)
    }

    /// Advances by a time in seconds. A time of 0 does what follows from values
    /// that were set.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_by(&mut self, time: f64) -> Outcome<Progress> {
        self.advance_to(self.time() + time)
    }

    /// A handle that stops this run from another thread.
    #[must_use]
    pub fn canceller(&self) -> Cancel {
        self.analog.canceller()
    }

    /// Advances to a time in picoseconds while pins change at exact times, and
    /// returns how other pins have changed since the last call. Edges of pins
    /// that the model drives are ignored.
    ///
    /// If the program pauses or finishes, or someone cancels the run, it is not
    /// at `until` afterwards, as [`time`](Self::time) shows. Edges that are
    /// still to come then wait for the next call.
    ///
    /// The times are exact in both directions: a step of the solver ends at each
    /// edge, and a crossing has the first picosecond that is not before the
    /// moment that the solver finds, which is at most a picosecond late.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to), and if an edge is in the
    /// past or after `until`, or belongs to no pin.
    pub fn exchange(&mut self, edges: &[Edge], until: u64) -> Outcome<Vec<Edge>> {
        let present = picoseconds(self.time());
        let mut edges = edges.to_vec();
        edges.sort_by_key(|edge| edge.time);
        for edge in &edges {
            let text = if edge.pin >= self.memory.pins.len() {
                format!("there is no pin {}", edge.pin)
            } else if edge.time < present || edge.time > until {
                format!("an edge at {} ps is not between {present} ps and {until} ps", edge.time)
            } else {
                continue;
            };
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        // Edges of a call that fails before anything happens must not wait.
        self.check_time(number(until) / PICO)?;
        edges.retain(|edge| !self.model.coupling.is_output(edge.pin));
        self.memory.edges.extend(edges);
        // After a pause, earlier ones may still be waiting.
        self.memory.edges.make_contiguous().sort_by_key(|edge| edge.time);
        self.advance_to(number(until) / PICO)?;
        Ok(std::mem::take(&mut self.changes))
    }

    /// Lets everything happen that the analog part does at the end.
    ///
    /// # Errors
    ///
    /// Fails if the run has not started or the values cannot be found.
    pub fn finish(&mut self) -> Outcome<()> {
        self.analog.finish()?;
        self.collect();
        Ok(())
    }

    fn explain(&self, errors: impl Into<Error>) -> Error {
        let errors = errors.into();
        match self.model.digital() {
            Some(digital) => digital.explain_all(errors).at_time(self.time()),
            None => errors.at_time(self.time()),
        }
    }

    // --- Times

    /// How many ticks a second has.
    fn ticks(&self) -> f64 {
        let tick = self.model.program().map_or(-12, |program| program.tick);
        10_f64.powi(-tick)
    }

    fn seconds(&self, tick: u64) -> f64 {
        number(tick) / self.ticks()
    }

    /// The first tick that is not before a time.
    fn tick(&self, time: f64) -> u64 {
        let near = whole((time * self.ticks()).round());
        if self.seconds(near) < time { near.saturating_add(1) } else { near }
    }

    /// The tick that the digital part does next at a time. Late in a long run,
    /// one time in seconds stands for several ticks. Digital events at any of
    /// them are due and come one after the other, so that each sees the analog
    /// values that belong to it.
    fn present(&self, time: f64) -> u64 {
        let due = self.next_digital().filter(|next| self.seconds(*next) <= time);
        due.unwrap_or_else(|| self.tick(time))
    }

    /// The time that the digital part has reached, in ticks.
    pub(super) fn digital_time(&self) -> u64 {
        let reached = self.engine.as_ref().map_or(0, Engine::time);
        self.tick(self.time()).max(reached)
    }

    fn next_digital(&self) -> Option<u64> {
        self.engine.as_ref()?.next_time()
    }

    // --- The start

    /// Finds values from which both parts start.
    ///
    /// # Errors
    ///
    /// Fails if there are none.
    pub fn start(&mut self) -> Outcome<()> {
        if self.started {
            return Ok(());
        }
        self.apply_edges(0.0);
        // The digital part begins with zeros for all analog values. The values
        // that then follow give it another beginning, until nothing changes.
        let before = self.engine.as_ref().map(Engine::snapshot);
        let analog = self.analog.run.snapshot();
        let fresh = self.memory.clone();
        for _ in 0..STARTS {
            let samples = self.memory.sampled.clone();
            let levels = self.memory.crossed.clone();
            if let (Some(engine), Some(before)) = (&mut self.engine, &before) {
                engine.restore(before);
            }
            self.memory = Memory { sampled: samples.clone(), ..fresh.clone() };
            self.begin_digital(&levels)?;
            self.give(true)?;
            let begin: Start = self.model.analog().start().clone();
            self.analog.run.restore(&analog).map_err(|errors| self.explain(errors))?;
            self.give(true)?;
            self.analog.run.start(&begin).map_err(|errors| self.analog.explain(errors))?;
            let found = self.levels_at_start();
            self.sample();
            if self.memory.sampled == samples && found == levels {
                self.memory.crossed.clear();
                self.started = true;
                self.commit()?;
                return Ok(());
            }
            self.memory.crossed = found;
        }
        let text = "the digital and the analog part do not agree about the start";
        Err(self.explain(Diagnostic::error("endless-loop", text)))
    }

    /// Does what the digital part has at time zero.
    fn begin_digital(&mut self, levels: &[(Taker, bool)]) -> Outcome<()> {
        let Some(engine) = &mut self.engine else { return Ok(()) };
        // What a program gives its variables would replace earlier values.
        let mut result = engine.prepare();
        for (sample, value) in self.model.coupling.samples.iter().zip(&self.memory.sampled) {
            let value = Value::Real(value.unwrap_or(0.0));
            result = result.and_then(|()| engine.set(sample.item, &value).map(drop));
        }
        for (taker, level) in levels {
            if let Taker::Item(item) = taker {
                let value = bit(*level);
                result = result.and_then(|()| engine.set(*item, &value).map(drop));
            }
        }
        for wire in &self.model.coupling.driven {
            let value = bit(self.memory.pins[wire.pin]);
            result = result.and_then(|()| engine.set(wire.item, &value).map(drop));
        }
        let result = result.and_then(|()| engine.advance(0));
        let status = result.map_err(|error| self.explain(error))?;
        self.note(status);
        Ok(())
    }

    /// The levels of analog values, before any crossing.
    fn levels_at_start(&mut self) -> Vec<(Taker, bool)> {
        let mut result = Vec::new();
        for own in &self.model.coupling.thresholds {
            let value = self.analog.run.value(&own.variable).unwrap_or(0.0);
            match own.taker {
                Taker::Pin(pin) => self.memory.pins[pin] = value > own.rising,
                taker if value > own.rising => result.push((taker, true)),
                taker if value < own.falling => result.push((taker, false)),
                // Between both values, nobody knows.
                _ => {}
            }
        }
        for wire in &self.model.coupling.shown {
            let level = self.engine.as_ref().and_then(|engine| engine.value(wire.item));
            self.memory.pins[wire.pin] = level.is_some_and(|value| is_one(&value));
        }
        result
    }

    // --- What goes from one to the other

    /// What an input should have now.
    fn wanted(&self, feed: &Feed) -> Result<f64, Diagnostic> {
        let engine = self.engine.as_ref();
        let bits = |item: u32, element: Option<u32>| {
            let engine = engine?;
            let value = engine.value(item);
            value.or_else(|| engine.element(item, element? as usize))
        };
        Ok(match &feed.giver {
            Giver::Bits { item, element, offset, width, signed, plane } => {
                match bits(*item, *element) {
                    Some(Value::Real(value)) => match plane {
                        Plane::Known | Plane::Value => value,
                        _ => 0.0,
                    },
                    Some(Value::Bits(own)) => part(&own, (*offset, *width), *signed, *plane),
                    None => 0.0,
                }
            }
            Giver::Level { item, low, high, unknown } => match bits(*item, None) {
                Some(Value::Bits(own)) => match own.get(0) {
                    Bit::Zero => *low,
                    Bit::One => *high,
                    _ => *unknown,
                },
                _ => *unknown,
            },
            Giver::Pin { pin, low, high } => {
                if self.memory.pins[*pin] {
                    *high
                } else {
                    *low
                }
            }
            Giver::Number { item } => match bits(*item, None) {
                Some(Value::Real(value)) => value,
                Some(Value::Bits(own)) if own.is_known() => {
                    let signed = self.model.program().is_some_and(|program| {
                        program.items.get(*item as usize).is_some_and(|item| item.signed)
                    });
                    part(&own, (0, own.width()), signed, Plane::Value)
                }
                _ => {
                    let name = engine.and_then(|engine| engine.path(*item)).unwrap_or_default();
                    let text = format!(
                        "the digital value `{name}` is unknown at {} s, where the input `{}` \
                         needs a number",
                        self.time(),
                        feed.input
                    );
                    return Err(Diagnostic::error("unknown-digital-value", text));
                }
            },
        })
    }

    /// Gives the analog part what has changed. Returns whether something has.
    fn give(&mut self, start: bool) -> Outcome<bool> {
        let model = self.model.clone();
        let mut changed = false;
        for (index, feed) in model.coupling.feeds.iter().enumerate() {
            let value = if start && feed.counts {
                0.0
            } else {
                self.wanted(feed).map_err(|error| self.explain(error))?
            };
            if start || self.memory.given[index] != Some(value) {
                self.memory.given[index] = Some(value);
                let set = self.analog.run.set_input(&feed.input, value);
                set.map_err(|error| self.explain(error))?;
                changed = true;
            }
        }
        Ok(changed)
    }

    /// Whether an input has another value now than the analog part knows.
    fn is_changed(&self) -> bool {
        let known = self.model.coupling.feeds.iter().zip(&self.memory.given);
        let mut known = known.map(|(feed, given)| (self.wanted(feed).ok(), given));
        known.any(|(wanted, given)| wanted != *given)
    }

    /// Notes which crossings have happened since the last time.
    fn observe(&mut self) {
        let model = self.model.clone();
        let time = picoseconds(self.time());
        for (index, counter) in model.coupling.counters.iter().enumerate() {
            let Counter { variable, taker, level } = counter;
            let count = self.analog.run.value(variable).unwrap_or(0.0);
            #[expect(clippy::float_cmp, reason = "it is a whole number")]
            if count == self.memory.seen[index] {
                continue;
            }
            self.memory.seen[index] = count;
            match taker {
                Taker::Pin(pin) => self.change(*pin, *level, time),
                Taker::Item(_) => self.memory.crossed.push((*taker, *level)),
                Taker::Event(_) => {
                    self.memory.events[index] ^= true;
                    let state = self.memory.events[index];
                    self.memory.crossed.push((*taker, state));
                }
            }
        }
    }

    /// Notes a change of a pin that the program reads.
    fn change(&mut self, pin: usize, level: bool, time: u64) {
        if self.memory.pins[pin] != level {
            self.memory.pins[pin] = level;
            self.changes.push(Edge { time, pin, level });
        }
    }

    /// Reads what the digital part samples. Returns which have changed.
    fn sample(&mut self) -> Vec<(u32, f64)> {
        let mut changed = Vec::new();
        let samples = self.model.coupling.samples.iter().zip(&mut self.memory.sampled);
        for (sample, known) in samples {
            let value = self.analog.run.value(&sample.variable).unwrap_or(0.0);
            if *known != Some(value) {
                *known = Some(value);
                changed.push((sample.item, value));
            }
        }
        changed
    }

    /// Lets pins change whose time has come. Returns the digital nets that do.
    fn apply_edges(&mut self, time: f64) -> Vec<(u32, bool)> {
        let mut result = Vec::new();
        while let Some(edge) = self.memory.edges.front().copied() {
            if number(edge.time) / PICO > time {
                break;
            }
            self.memory.edges.pop_front();
            self.memory.pins[edge.pin] = edge.level;
            let driven = self.model.coupling.driven.iter().filter(|wire| wire.pin == edge.pin);
            result.extend(driven.map(|wire| (wire.item, edge.level)));
        }
        result
    }

    // --- Both parts at one time

    /// Lets both parts do everything at the present time.
    fn settle(&mut self) -> Outcome<Option<Progress>> {
        let time = self.time();
        if self.memory.barrier.is_some_and(|barrier| self.seconds(barrier) <= time) {
            self.memory.barrier = None;
        }
        for _ in 0..ROUNDS {
            let edges = self.apply_edges(time);
            for (item, level) in edges {
                self.memory.crossed.push((Taker::Item(item), level));
            }
            let mut busy = self.give(false)?;
            if busy {
                let step = self.analog.run.step(time);
                step.map_err(|errors| self.analog.explain(errors))?;
            }
            self.observe();
            if self.engine.is_some() {
                let tick = self.present(time);
                let waits = !self.memory.crossed.is_empty();
                if waits && self.seconds(tick) > time {
                    // It comes at the next tick, which the analog part meets.
                    let barrier = self.memory.barrier.map_or(tick, |own| own.min(tick));
                    self.memory.barrier = Some(barrier);
                } else if waits || self.next_digital().is_some_and(|next| next <= tick) {
                    busy |= self.happen(tick)?;
                }
            } else {
                self.memory.crossed.clear();
            }
            if let Some(progress) = self.commit()? {
                return Ok(Some(progress));
            }
            if self.finished {
                return Ok(Some(Progress::Finished));
            }
            if std::mem::take(&mut self.paused) {
                return Ok(Some(Progress::Paused));
            }
            if !busy {
                return Ok(None);
            }
        }
        Err(self.explain(endless(time)))
    }

    /// Lets the digital part do what it has at a tick, with the analog values
    /// of this time.
    fn happen(&mut self, tick: u64) -> Outcome<bool> {
        let mut values: Vec<(u32, Value)> =
            self.sample().into_iter().map(|(item, value)| (item, Value::Real(value))).collect();
        for (taker, level) in std::mem::take(&mut self.memory.crossed) {
            if let Taker::Item(item) | Taker::Event(item) = taker {
                values.push((item, bit(level)));
            }
        }
        let Some(engine) = &mut self.engine else { return Ok(false) };
        let mut result = engine.approach(tick);
        for (item, value) in &values {
            result = result.and_then(|status| engine.set(*item, value).map(|_| status));
        }
        if result.as_ref().is_ok_and(|status| *status != Status::Finished) {
            result = engine.advance(tick);
        }
        let status = result.map_err(|error| self.explain(error))?;
        self.note(status);
        self.show(tick);
        Ok(true)
    }

    fn note(&mut self, status: Status) {
        self.finished |= status == Status::Finished;
        self.paused |= status == Status::Stopped;
    }

    /// Notes changes of pins that show digital values.
    fn show(&mut self, tick: u64) {
        if self.model.coupling.shown.is_empty() {
            return;
        }
        let time = picoseconds(self.seconds(tick));
        for wire in self.model.coupling.shown.clone() {
            let value = self.engine.as_ref().and_then(|engine| engine.value(wire.item));
            self.change(wire.pin, value.is_some_and(|value| is_one(&value)), time);
        }
    }

    // --- From one time to the next

    /// Makes one step of the analog part, and lets the digital one follow.
    fn lead(&mut self, until: f64) -> Outcome<()> {
        let mut limit = until;
        if let Some(edge) = self.memory.edges.front() {
            limit = limit.min(number(edge.time) / PICO);
        }
        if let Some(barrier) = self.memory.barrier {
            limit = limit.min(self.seconds(barrier));
        }
        let next = self.next_digital().map(|tick| self.seconds(tick));
        let Some(next) = next.filter(|next| *next < limit) else {
            return self.step(limit).map(drop);
        };
        let coupling = &self.model.coupling;
        if self.memory.caution > 0 || !coupling.samples.is_empty() {
            self.memory.caution = self.memory.caution.saturating_sub(1);
            return self.step(next).map(drop);
        }
        let state = self.analog.run.snapshot();
        let Ok(reached) = self.step(limit) else {
            // The digital event may prevent what went wrong after it. If not,
            // the next step fails too.
            self.memory.barrier = self.next_digital();
            return Ok(());
        };
        if next >= reached {
            return Ok(());
        }
        let engine = self.engine.as_ref().map(Engine::snapshot);
        let changes = self.changes.len();
        let pins = self.memory.pins.clone();
        while let Some(tick) = self.next_digital().filter(|tick| self.seconds(*tick) < reached) {
            let Some(engine_now) = &mut self.engine else { break };
            let result = engine_now.step();
            let status = result.map_err(|error| self.explain(error))?;
            self.show(tick);
            let goes_on = matches!(status, Status::Reached | Status::Idle);
            if goes_on && !self.is_changed() {
                continue;
            }
            // The step has gone too far.
            self.analog.run.restore(&state).map_err(|errors| self.analog.explain(errors))?;
            drop(self.analog.run.take_messages());
            if let (Some(own), Some(engine)) = (&mut self.engine, &engine) {
                own.restore(engine);
            }
            self.changes.truncate(changes);
            self.memory.pins = pins;
            self.memory.barrier = Some(self.memory.barrier.map_or(tick, |own| own.min(tick)));
            self.memory.penalty = (2 * self.memory.penalty).min(CAUTION);
            self.memory.caution = self.memory.penalty;
            self.taken_back += 1;
            return Ok(());
        }
        self.memory.penalty = (self.memory.penalty / 2).max(1);
        Ok(())
    }

    fn step(&mut self, limit: f64) -> Outcome<f64> {
        self.analog.run.step(limit).map_err(|errors| self.analog.explain(errors))
    }

    /// Takes over what both parts have done up to now, which stays.
    fn commit(&mut self) -> Outcome<Option<Progress>> {
        let time = self.time();
        let run = &mut self.analog.run;
        let results: Result<&mut Recorded, _> = exclusive(&mut self.analog.results);
        let progress = results.and_then(|results| results.advance(run, time));
        self.collect();
        let progress = progress.map_err(|errors| self.analog.explain(errors))?;
        Ok(match progress {
            Progress::Reached => None,
            Progress::Finished => {
                self.finished = true;
                Some(progress)
            }
            _ => Some(progress),
        })
    }

    fn collect(&mut self) {
        let first = self.written.len();
        let analog = self.analog.take_messages().into_iter();
        self.written.extend(analog.map(|own| Written {
            time: own.time,
            level: own.level,
            text: own.text,
        }));
        let Some(engine) = &mut self.engine else { return };
        match &mut self.recording {
            Some(own) => own.recorded.add(engine.take_moments()),
            None => self.moments.extend(engine.take_moments()),
        }
        let messages = engine.take_messages();
        for (tick, text) in messages {
            let time = self.seconds(tick);
            self.written.push(Written { time, level: Level::Output, text });
        }
        // Within a step, each part has written on its own.
        self.written[first..].sort_by(|a, b| a.time.total_cmp(&b.time));
    }
}

fn bit(level: bool) -> Value {
    Value::Bits(Bits::single(if level { Bit::One } else { Bit::Zero }))
}

fn is_one(value: &Value) -> bool {
    matches!(value, Value::Bits(bits) if bits.get(0) == Bit::One)
}

/// Some bits as a number.
fn part(bits: &Bits, (offset, width): (u32, u32), signed: bool, plane: Plane) -> f64 {
    let is_set = |index: u32| {
        let bit = bits.get(offset + index);
        match plane {
            Plane::Known | Plane::Value => bit == Bit::One,
            Plane::Unknown => bit == Bit::X,
            Plane::Off => bit == Bit::Z,
        }
    };
    let mut sum = 0.0;
    for index in (0..width).rev() {
        let bit = if is_set(index) { 1.0 } else { 0.0 };
        let sign = if signed && index + 1 == width { -1.0 } else { 1.0 };
        sum = 2.0 * sum + sign * bit;
    }
    sum
}
