//! Delayed signals.
//!
//! The inputs of delays are kept as the polynomials that the solver itself uses
//! between its steps. A step never needs a value that is not known yet, and
//! ends where a delayed signal has a jump or kink.

use std::collections::BTreeSet;

use rustscape_compile::{DelayPlan, Runtime, SymbolId};
use rustscape_ir::{Diagnostic, Graph, Op};

use crate::buffer::{Buffer, Kept, NODES};
use crate::plan::Influence;
use crate::simulator::{Outcome, Simulator};
use crate::tape::Tape;

/// Jumps in derivatives higher than this do not disturb the solver, whose
/// formulas have at most this order.
pub(crate) const SMOOTH: u8 = 5;

/// The number of pieces of one past from which on kinks begin no more of them.
const CROWDED: usize = 16;

/// How often delays that depend on the solution are computed again.
pub(crate) const REPEATS: usize = 25;

/// Computes what delays need, and holds the past of their inputs.
pub(crate) struct Delays {
    /// Input, delay and maximum of each.
    tape: Tape,
    histories: Vec<Option<Tape>>,
    /// Whether no delay depends on the solution or the time.
    constant: bool,
    /// Empty until a run starts.
    pub buffers: Vec<Buffer>,
    /// Delays whose input another simulator has, which hands over its past.
    foreign: BTreeSet<usize>,
    /// Delays whose past another simulator gets.
    sent: BTreeSet<usize>,
}

/// Where a delay reads its buffer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cursor {
    piece: usize,
    /// How fast the time that is read advances, relative to time.
    rate: f64,
}

/// A step that goes too far for a delay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Overshoot {
    /// Only this part of the step is possible.
    Part(f64),
    /// The time that is read is at a jump and moves the other way than before.
    Turn { delay: usize, rate: f64 },
}

/// Input, delay and maximum at one time.
#[derive(Debug, Clone, Copy)]
struct Reading {
    input: f64,
    delay: f64,
    maximum: f64,
}

impl Delays {
    pub fn new(graph: &Graph, runtime: &Runtime, symbols: usize, parameters: usize) -> Self {
        let roots: Vec<_> =
            runtime.delays.iter().flat_map(|d| [d.input, d.delay, d.maximum]).collect();
        let tape = |roots: &[_]| Tape::new(graph, roots, symbols, parameters, &[]);
        let histories = runtime.delays.iter().map(|d| d.history.map(|h| tape(&[h]))).collect();
        let lengths: Vec<_> = runtime.delays.iter().flat_map(|d| [d.delay, d.maximum]).collect();
        let constant = graph.reachable(&lengths).into_iter().all(|id| {
            !matches!(
                graph.op(id),
                Op::Variable(_) | Op::Time | Op::Draw(..) | Op::Call(..) | Op::CallDifference(..)
            )
        });
        Self {
            tape: tape(&roots),
            histories,
            constant,
            buffers: Vec::new(),
            foreign: BTreeSet::new(),
            sent: BTreeSet::new(),
        }
    }
}

impl Simulator {
    fn plans_of_delays(&self) -> &[DelayPlan] {
        &self.model.runtime().delays
    }

    pub(crate) fn has_delays(&self) -> bool {
        !self.delays.tape.is_empty()
    }

    fn read_delays(&self, time: f64, values: &[f64]) -> Vec<Reading> {
        // During a step, conditions keep their value until an event changes it.
        let list = if self.state.system.is_some() {
            self.context_at(time).run_part(&self.plan(self.current()).delays, values)
        } else {
            self.run_base(&self.delays.tape, time, values)
        };
        let reading = |[input, delay, maximum]: &[f64; 3]| Reading {
            input: *input,
            delay: *delay,
            maximum: *maximum,
        };
        list.as_chunks().0.iter().map(reading).collect()
    }

    /// How precisely the time of a jump in a delayed signal matters.
    fn slack(&self, time: f64, delay: f64) -> f64 {
        let rounding = 8.0 * f64::EPSILON * time.abs().max(delay.abs());
        self.settings.event_tolerance.min(1e-6 * delay.abs()).max(rounding)
    }

    /// Computes delayed signals from the other values. Returns whether any of
    /// them changed noticeably.
    pub(crate) fn fill_delays(&self, time: f64, values: &mut [f64]) -> bool {
        if !self.has_delays() {
            return false;
        }
        let mut changed = false;
        let readings = self.read_delays(time, values);
        for (k, (plan, reading)) in self.plans_of_delays().iter().zip(readings).enumerate() {
            let at = time - reading.delay;
            let kept = match (self.delays.buffers.get(k), self.state.cursors.get(k)) {
                (Some(buffer), Some(cursor)) => buffer.read(cursor.piece, at),
                _ => Kept::Before(at.min(time)),
            };
            let index = plan.output.index();
            let value = match (kept, &self.delays.histories[k]) {
                (Kept::Value(value), _) => value,
                // The history is what the delay returns now, not the signal at
                // the time looked back to.
                (Kept::Before(_), Some(tape)) => self.run_base(tape, time, values)[0],
                // Without a history, the value at the start counts, which is
                // found together with all others at the start.
                (Kept::Before(_), None) => {
                    self.state.held_back.get(k).map_or(values[index], |v| *v)
                }
            };
            let size = self.model.scaling(plan.output).0;
            let allowed = 1e-3
                * (self.settings.relative_tolerance * value.abs()
                    + self.settings.absolute_tolerance * size);
            changed |= (values[index] - value).abs() > allowed || value.is_nan();
            values[index] = value;
        }
        changed
    }

    /// Fills in constant delays, which depend on nothing but the time. The others
    /// need the values that they change themselves.
    pub(crate) fn fill_constant_delays(&self, time: f64, values: &mut [f64]) {
        if self.delays.constant {
            self.fill_delays(time, values);
        }
    }

    /// Input, delay and maximum of each delay at a time within the last step.
    fn read_past(&self, time: f64) -> Vec<Reading> {
        if self.delays.constant && self.state.system.is_some() {
            let known = &self.plan(self.current()).known_to_delays;
            self.read_delays(time, &self.interpolate_some(time, known))
        } else {
            self.read_delays(time, &self.interpolate(time))
        }
    }

    /// Checks delays at one time.
    fn check_delays(&self, time: f64, readings: &[Reading]) -> Outcome<()> {
        let mut errors = Vec::new();
        for (plan, reading) in self.plans_of_delays().iter().zip(readings) {
            let name = self.model.name(plan.of);
            let Reading { delay, maximum, .. } = *reading;
            let text = if plan.integral.is_some() {
                if delay > 0.0 && delay.is_finite() {
                    continue;
                }
                format!("the window of the integral `{name}` is {delay} s but must be positive")
            } else if !(delay > 0.0 && delay.is_finite()) {
                format!("the delay of `{name}` is {delay} s at {time} s but must be positive")
            } else if delay > maximum * (1.0 + 1e-9) || maximum.is_nan() {
                format!(
                    "the delay of `{name}` is {delay} s at {time} s, longer than its maximum of \
                     {maximum} s"
                )
            } else {
                continue;
            };
            errors.push(Diagnostic::error("invalid-delay", text).at(&plan.origin, "defined here"));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    /// Begins to keep the inputs of delays at the start of a run.
    pub(crate) fn start_delays(&mut self) -> Outcome<()> {
        let time = self.state.time;
        let readings = self.read_delays(time, &self.state.values);
        self.check_delays(time, &readings)?;
        let plans = self.plans_of_delays();
        let held: Vec<f64> = plans.iter().map(|p| self.state.values[p.output.index()]).collect();
        let buffer = |(plan, reading): (&DelayPlan, &Reading)| {
            Buffer::new(time, reading.input, u8::from(plan.history.is_none()))
        };
        self.delays.buffers = plans.iter().zip(&readings).map(buffer).collect();
        self.state.held_back = held;
        self.state.cursors = vec![Cursor { piece: 0, rate: 1.0 }; readings.len()];
        Ok(())
    }

    /// The first time after now at which a step must end, because a delay
    /// would need later values, or has a jump there.
    pub(crate) fn delay_horizon(&self) -> f64 {
        let time = self.state.time;
        let mut horizon = f64::INFINITY;
        if !self.has_delays() {
            return horizon;
        }
        let readings = self.read_delays(time, &self.state.values);
        for ((reading, cursor), buffer) in
            readings.iter().zip(&self.state.cursors).zip(&self.delays.buffers)
        {
            let rest = buffer.span(cursor.piece).1 - (time - reading.delay);
            if cursor.rate > 1e-3 && rest > 0.0 {
                // Exact for constant delays.
                let end = if cursor.rate.to_bits() == 1.0_f64.to_bits() {
                    buffer.span(cursor.piece).1 + reading.delay
                } else {
                    time + rest / cursor.rate
                };
                horizon = horizon.min(end);
            }
        }
        horizon
    }

    /// Checks whether a step to a time with the given values passes the end of
    /// what a delay may read.
    pub(crate) fn overshoot(&self, end: f64, values: &[f64]) -> Option<Overshoot> {
        if !self.has_delays() {
            return None;
        }
        let start = self.state.time;
        let before = self.read_delays(start, &self.state.values);
        let after = self.read_delays(end, values);
        let mut part: Option<f64> = None;
        for (k, (old, new)) in before.iter().zip(&after).enumerate() {
            let (from, to) = (start - old.delay, end - new.delay);
            let (buffer, piece) = (&self.delays.buffers[k], self.state.cursors[k].piece);
            let (first, last) = buffer.span(piece);
            let slack = self.slack(end, new.delay);
            let (limit, open, rate) = if to > last + slack {
                (last, !buffer.is_complete(piece), 1.0)
            } else if to < first - slack {
                (first, false, -1.0)
            } else {
                continue;
            };
            if !open && (limit - from).abs() <= slack {
                return Some(Overshoot::Turn { delay: k, rate });
            }
            let own = ((limit - from) / (to - from)).clamp(0.0, 1.0);
            part = Some(part.map_or(own, |part| part.min(own)));
        }
        part.map(Overshoot::Part)
    }

    /// Makes a delay read from the piece on the other side of a jump.
    pub(crate) fn turn(&mut self, delay: usize, rate: f64) -> Outcome<()> {
        self.state.cursors[delay].rate = rate;
        self.handle_event(self.delay_break())
    }

    /// Keeps the inputs of delays during the part of the last step up to a
    /// time.
    pub(crate) fn record_past(&mut self, start: f64, end: f64) -> Outcome<()> {
        if !self.has_delays() || end <= start {
            return Ok(());
        }
        let mut nodes = Vec::new();
        for node in NODES {
            let time = if node < 1.0 { start + node * (end - start) } else { end };
            let readings = self.read_past(time);
            self.check_delays(time, &readings)?;
            nodes.push(readings);
        }
        for (k, buffer) in self.delays.buffers.iter_mut().enumerate() {
            if !self.delays.foreign.contains(&k) {
                let values = std::array::from_fn(|node| nodes[node][k].input);
                buffer.push(start, end, values);
            }
            let change = (nodes[4][k].delay - nodes[3][k].delay) / (0.25 * (end - start));
            let steady = nodes[4][k].delay.to_bits() == nodes[0][k].delay.to_bits();
            self.state.cursors[k].rate = if steady { 1.0 } else { 1.0 - change };
        }
        Ok(())
    }

    /// Whether a delayed signal has a jump or kink now, and which derivative
    /// jumps.
    pub(crate) fn delay_break(&self) -> Option<u8> {
        if !self.has_delays() {
            return None;
        }
        let time = self.state.time;
        let readings = self.read_delays(time, &self.state.values);
        let mut level = None;
        for ((reading, cursor), buffer) in
            readings.iter().zip(&self.state.cursors).zip(&self.delays.buffers)
        {
            let (at, slack) = (time - reading.delay, self.slack(time, reading.delay));
            let (first, last) = buffer.span(cursor.piece);
            let next = if buffer.is_complete(cursor.piece) && at >= last - slack {
                buffer.level(cursor.piece + 1)
            } else if cursor.rate < 0.0 && at <= first + slack {
                buffer.level(cursor.piece)
            } else {
                continue;
            };
            level = Some(level.map_or(next, |level: u8| level.min(next)));
        }
        level
    }

    /// Lets delays read what follows the current time. Returns whether any of
    /// them reads another piece than before.
    pub(crate) fn move_cursors(&mut self) -> Outcome<bool> {
        if !self.has_delays() {
            return Ok(false);
        }
        let mut moved = false;
        let time = self.state.time;
        let readings = self.read_delays(time, &self.state.values);
        for (k, reading) in readings.iter().enumerate() {
            let (at, slack) = (time - reading.delay, self.slack(time, reading.delay));
            let (buffer, cursor) = (&self.delays.buffers[k], &mut self.state.cursors[k]);
            if at < buffer.oldest() - slack {
                let plan = &self.model.runtime().delays[k];
                let name = self.model.name(plan.of);
                let (what, help) = if plan.integral.is_some() {
                    ("window of the integral", "start with the longest window")
                } else {
                    ("delay of", "start with the longest delay as its maximum")
                };
                let text = format!(
                    "the {what} `{name}` grew to {} s, but earlier values are not known",
                    reading.delay
                );
                return Err(vec![
                    Diagnostic::error("invalid-delay", text)
                        .at(&plan.origin, "defined here")
                        .help(help),
                ]);
            }
            let piece = buffer.find(at, slack, cursor.rate < 0.0);
            moved |= piece != cursor.piece;
            cursor.piece = piece;
        }
        Ok(moved)
    }

    /// Begins new pieces of the past after an event. If it was only a jump in a
    /// derivative of delayed signals, `level` tells in which.
    pub(crate) fn split_past(&mut self, level: Option<u8>) -> Outcome<()> {
        if !self.has_delays() {
            return Ok(());
        }
        let time = self.state.time;
        let readings = self.read_delays(time, &self.state.values);
        self.check_delays(time, &readings)?;
        let plan = std::sync::Arc::clone(&self.plans[self.current()].0);
        for (k, buffer) in self.delays.buffers.iter_mut().enumerate() {
            if self.delays.foreign.contains(&k) {
                continue;
            }
            // A wave that goes to and fro would bring each jump back for ever, however
            // small it has become. What the tolerances allow is at most a kink. Another
            // simulator need not stop for those, which its steps can follow, and nor need
            // this one if there are many of them: waves with several delays that meet
            // would make ever more.
            let small = buffer.latest().is_some_and(|before| {
                let (value, plan) = (readings[k].input, &self.model.runtime().delays[k]);
                let typical = self.model.scaling(plan.of).0;
                let allowed = self.settings.relative_tolerance * value.abs()
                    + self.settings.absolute_tolerance * typical;
                (value - before).abs() <= allowed
            });
            if small && (self.delays.sent.contains(&k) || buffer.count() > CROWDED) {
                continue;
            }
            let own = match (level, plan.influences[k]) {
                (None, _) => 0,
                (Some(level), Influence::Direct) => level,
                (Some(level), Influence::Integrated) => level + 1,
                (Some(_), Influence::Nothing) => continue,
            };
            let own = own.max(u8::from(small));
            if own <= SMOOTH {
                buffer.split(time, readings[k].input, own);
            }
        }
        Ok(())
    }

    /// The number of the delay with a result of this name.
    pub(crate) fn delay_named(&self, name: &str) -> Option<usize> {
        self.plans_of_delays().iter().position(|plan| self.model.name(plan.of) == name)
    }

    /// Says that the past of a delayed signal comes from another simulator.
    pub(crate) fn expect_past(&mut self, delay: usize) {
        self.delays.foreign.insert(delay);
    }

    /// Says that another simulator gets the past of a delayed signal.
    pub(crate) fn send_past(&mut self, delay: usize) {
        self.delays.sent.insert(delay);
    }

    /// How long a delay is now.
    pub(crate) fn delay_length(&self, delay: usize) -> f64 {
        self.read_delays(self.state.time, &self.state.values)[delay].delay
    }

    /// The past of a delayed signal.
    pub(crate) fn past(&self, delay: usize) -> Buffer {
        self.delays.buffers[delay].clone()
    }

    /// Takes the past of a delayed signal over from another simulator that has the
    /// same delay. Its pieces have the same numbers there, so that the place where
    /// this one reads stays right.
    pub(crate) fn receive_past(&mut self, delay: usize, past: Buffer) {
        self.delays.buffers[delay] = past;
    }

    /// Goes on in a received past if a jump in it arrives just now.
    pub(crate) fn follow_past(&mut self) -> Outcome<()> {
        match self.delay_break() {
            Some(level) => self.handle_event(Some(level)),
            None => Ok(()),
        }
    }

    /// Forgets what no delay can reach any more, and keeps running integrals
    /// small, so that they do not lose digits in long runs.
    pub(crate) fn tidy_past(&mut self) {
        if !self.has_delays() {
            return;
        }
        let time = self.state.time;
        let readings = self.read_delays(time, &self.state.values);
        let model = std::sync::Arc::clone(&self.model);
        for (k, plan) in model.runtime().delays.iter().enumerate() {
            let reading = readings[k];
            let longest = reading.maximum.max(reading.delay);
            let slack = self.slack(time, longest);
            let piece = self.state.cursors[k].piece;
            self.delays.buffers[k].forget(time - longest - slack, piece);
            let Some(sum) = plan.integral.map(SymbolId::index) else { continue };
            let (output, size) = (plan.output.index(), self.model.scaling(plan.of).0);
            let left = self.state.values[output];
            let within = (self.state.values[sum] - left).abs();
            if left.abs() > within.max(size) {
                self.delays.buffers[k].shift(-left);
                self.state.held_back[k] -= left;
                for symbol in [sum, output] {
                    self.state.values[symbol] -= left;
                    for past in &mut self.state.history.points {
                        std::sync::Arc::make_mut(&mut past.values)[symbol] -= left;
                    }
                }
            }
        }
    }
}
