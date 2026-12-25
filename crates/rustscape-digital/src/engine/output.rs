//! Tasks that show, record or read something.

use super::machine::Slot;
use super::threads::Thread;
use super::{MOST_OUTPUT, Moment, Monitor, Outcome, Record, Run};
use crate::arithmetic::to_real;
use crate::bits::{Bit, Bits};
use crate::program::{Argument, Op, Show, ShowKind, SignalKind};
use crate::show::{Context, Shown, Value, compose, text};

/// Whether two lists of arguments differ in more than the time.
fn differ(program: &Show, before: &[Shown], after: &[Shown]) -> bool {
    let time = |argument: &Argument| matches!(argument, Argument::Value { time: true, .. });
    let pairs = before.iter().zip(after).zip(&program.arguments);
    pairs.into_iter().any(|((before, after), argument)| !time(argument) && before != after)
}

fn number(stack: &mut Vec<Slot>) -> f64 {
    match stack.pop() {
        Some(Slot::Bits(bits)) => to_real(&bits, true),
        Some(Slot::Real(value)) => value,
        _ => 0.0,
    }
}

#[expect(clippy::cast_possible_truncation, reason = "it is limited")]
fn whole(stack: &mut Vec<Slot>, least: i32, most: i32) -> i32 {
    number(stack).clamp(f64::from(least), f64::from(most)) as i32
}

fn name(stack: &mut Vec<Slot>) -> String {
    match stack.pop() {
        Some(Slot::Bits(bits)) => text(&bits),
        _ => String::new(),
    }
}

impl Run<'_> {
    pub fn task(&mut self, thread: &mut Thread, op: Op) -> Outcome {
        let program = &self.program.program;
        let stack = &mut thread.stack;
        match op {
            Op::Show(number) => return self.show(number, thread.frame),
            Op::Compose(number) => {
                let show = &program.shows[number as usize];
                let shown = self.arguments(show, thread.frame)?;
                let text = self.composed(show, &shown);
                thread.stack.push(Slot::Bits(Bits::from_text(&text)));
            }
            Op::Monitoring(on) => {
                self.state.monitoring = on;
                if let Some(monitor) = self.state.monitor.as_mut().filter(|_| on) {
                    monitor.last = None;
                }
            }
            Op::TimeFormat => {
                let format = &mut self.state.time_format;
                format.width = whole(stack, 0, 1000).unsigned_abs() as usize;
                format.suffix = match stack.pop() {
                    Some(Slot::Bits(bits)) => text(&bits),
                    _ => String::new(),
                };
                format.digits = whole(stack, 0, 30).unsigned_abs() as usize;
                format.unit = whole(stack, -18, 2);
            }
            Op::ReadMemory(memory) => {
                let memory = &program.memories[memory as usize];
                let limits: Vec<f64> = (0..memory.limits).map(|_| number(stack)).collect();
                let name = name(stack);
                return self.read_memory(memory, &name, &limits);
            }
            Op::DumpFile => {
                let name = name(stack);
                self.state.dump.file.get_or_insert(name);
            }
            Op::DumpVariables(selection) => self.select(&program.selections[selection as usize]),
            Op::Dumping(on) => self.pause_recording(on),
            // While recording pauses, there are no values to write.
            Op::DumpAll if !self.state.recording.on => {}
            Op::DumpAll => self.want(Record::All),
            Op::DumpLimit => {
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let limit = number(stack).clamp(0.0, 1e18) as u64;
                self.state.dump.limit = Some(limit);
            }
            _ => return Err(self.failure("internal", "an operation without a meaning")),
        }
        Ok(())
    }

    fn show(&mut self, number: u32, frame: Option<u32>) -> Outcome {
        let show = &self.program.program.shows[number as usize];
        match show.kind {
            ShowKind::Now => {
                let shown = self.arguments(show, frame)?;
                self.say(show, &shown)
            }
            ShowKind::Strobe => {
                self.spend(1)?;
                self.state.strobes.push(number);
                Ok(())
            }
            ShowKind::Monitor => {
                self.state.monitor = Some(Monitor { show: number, last: None });
                Ok(())
            }
        }
    }

    fn arguments(&mut self, show: &Show, frame: Option<u32>) -> Outcome<Vec<Shown>> {
        let mut result = Vec::with_capacity(show.arguments.len());
        for argument in &show.arguments {
            result.push(match argument {
                Argument::Text(text) => Shown::Text(text.clone()),
                Argument::Empty => Shown::Empty,
                Argument::Value { entry, signed, net, .. } => {
                    let value = self.evaluate(*entry, frame)?;
                    let strength = net.map(|(signal, bit)| self.strength(signal, bit));
                    Shown::Value { value, signed: *signed, strength, unit: show.unit }
                }
            });
        }
        Ok(result)
    }

    fn composed(&self, show: &Show, shown: &[Shown]) -> String {
        let context = Context {
            scope: &show.scope,
            radix: show.radix,
            time: &self.state.time_format,
            tick: self.program.program.tick,
        };
        compose(shown, &context)
    }

    fn say(&mut self, show: &Show, shown: &[Shown]) -> Outcome {
        let mut text = self.composed(show, shown);
        if show.line {
            text.push('\n');
        }
        self.spend(text.len() as u64 / 16)?;
        self.produce(text.len())?;
        // What `$write` leaves open is one message with what follows.
        match self.state.messages.last_mut() {
            Some((time, last)) if *time == self.state.time && !last.ends_with('\n') => {
                *last += &text;
            }
            _ => self.state.messages.push((self.state.time, text)),
        }
        Ok(())
    }

    /// Counts output that waits to be taken.
    fn produce(&mut self, bytes: usize) -> Outcome {
        self.state.written += bytes + 32;
        if self.state.written + self.state.recorded > MOST_OUTPUT {
            let message = "the output that nobody has taken needs too much memory";
            return Err(self.failure("too-large", message));
        }
        Ok(())
    }

    /// Shows what observes the end of a moment.
    pub fn observe(&mut self) -> Outcome {
        let program = &self.program.program;
        for number in std::mem::take(&mut self.state.strobes) {
            let show = &program.shows[number as usize];
            let shown = self.arguments(show, None)?;
            self.say(show, &shown)?;
        }
        let Some(monitor) = self.state.monitor.take() else { return Ok(()) };
        let show = &program.shows[monitor.show as usize];
        let shown = self.arguments(show, None)?;
        let new = monitor.last.as_ref().is_none_or(|last| differ(show, last, &shown));
        let due = new && self.state.monitoring;
        if due {
            self.say(show, &shown)?;
        }
        let last = if due { Some(shown) } else { monitor.last };
        self.state.monitor = Some(Monitor { last, ..monitor });
        Ok(())
    }

    /// Records some more items from now on.
    pub fn select(&mut self, items: &[u32]) {
        let recording = &mut self.state.recording;
        if recording.outside {
            return;
        }
        if recording.selected.is_empty() {
            let count = self.program.program.items.len();
            recording.selected = vec![false; count];
            recording.marked = vec![false; count];
            recording.on = true;
        }
        for item in items {
            if let Some(selected) = recording.selected.get_mut(*item as usize) {
                *selected = true;
            }
        }
        self.want(Record::Begin);
    }

    fn pause_recording(&mut self, on: bool) {
        let recording = &mut self.state.recording;
        if recording.outside || recording.selected.is_empty() || recording.on == on {
            return;
        }
        recording.on = on;
        self.want(if on { Record::On } else { Record::Off });
    }

    fn want(&mut self, record: Record) {
        let recording = &mut self.state.recording;
        if recording.outside || recording.selected.is_empty() {
            return;
        }
        // The begin has all values, whatever else happens at the same time.
        if recording.wanted != Some(Record::Begin) {
            recording.wanted = Some(record);
        }
    }

    /// Remembers that items have changed.
    pub fn mark(&mut self, items: &[u32]) {
        let recording = &mut self.state.recording;
        if recording.selected.is_empty() || !recording.on {
            return;
        }
        for item in items {
            let index = *item as usize;
            if recording.selected[index] && !recording.marked[index] {
                recording.marked[index] = true;
                recording.changed.push(*item);
            }
        }
    }

    /// Records the changes of a moment.
    pub fn record(&mut self) {
        let recording = &mut self.state.recording;
        let mut changed = std::mem::take(&mut recording.changed);
        changed.sort_unstable();
        for item in &changed {
            recording.marked[*item as usize] = false;
        }
        let record = recording.wanted.take().unwrap_or(Record::Changes);
        let items = if record != Record::Changes {
            let all = (0..).zip(&recording.selected).filter(|(_, selected)| **selected);
            all.map(|(item, _)| item).collect()
        } else if changed.is_empty() {
            return;
        } else {
            changed.clone()
        };
        let program = &self.program.program;
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            let parts = &program.items[item as usize].parts;
            let event = parts.first().is_some_and(|part| {
                program.signals[part.signal as usize].kind == SignalKind::Event
            });
            if event {
                // It has no value, but may have happened at this time.
                if record == Record::Off || changed.binary_search(&item).is_err() {
                    continue;
                }
                values.push((item, Value::Bits(Bits::single(Bit::One))));
            } else if let Some(value) = self.state.item(parts) {
                let hidden = record == Record::Off;
                values.push((
                    item,
                    match value {
                        Value::Bits(bits) if hidden => Value::Bits(Bits::unknown(bits.width())),
                        value => value,
                    },
                ));
            }
        }
        let size: usize = values
            .iter()
            .map(|(_, value)| match value {
                Value::Bits(bits) => 48 + bits.width() as usize / 4,
                Value::Real(_) => 48,
            })
            .sum();
        self.state.recorded += size + 64;
        self.state.moments.push(Moment { time: self.state.time, record, values });
    }
}
