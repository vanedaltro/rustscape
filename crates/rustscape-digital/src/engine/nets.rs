//! Drivers, the values of nets, and procedural continuous assignments.

use super::machine::Slot;
use super::{Event, Outcome, Piece, Run, Stored};
use crate::bits::{Bit, Bits};
use crate::program::{Address, Delay, Part, SignalId, SignalKind, Source};
use crate::show::Value;
use crate::strength::{Drive, NetKind, Resolution, Strength};

/// How long a change takes. A value that may be off instead is not known, even
/// if it can only be one of 0 and 1.
fn wait(delay: Delay, before: &Bits, after: &Bits, doubtful: bool) -> u64 {
    if doubtful {
        return delay.rise.min(delay.fall).min(delay.off);
    }
    let all_off = (0..after.width()).all(|index| after.get(index) == Bit::Z);
    if after.width() > 1 {
        return match () {
            () if all_off => delay.off,
            () if after.is_zero() && !before.is_zero() => delay.fall,
            () => delay.rise,
        };
    }
    match after.get(0) {
        Bit::One => delay.rise,
        Bit::Zero => delay.fall,
        Bit::Z => delay.off,
        Bit::X => delay.rise.min(delay.fall).min(delay.off),
    }
}

/// Removes some bits from the pieces of one sort.
fn cut(pieces: &mut Vec<Piece>, force: bool, offset: u32, width: u32) {
    let end = offset + width;
    let mut kept = Vec::with_capacity(pieces.len());
    for piece in pieces.drain(..) {
        let last = piece.offset + piece.width;
        if piece.force != force || last <= offset || end <= piece.offset {
            kept.push(piece);
            continue;
        }
        if piece.offset < offset {
            kept.push(Piece { width: offset - piece.offset, ..piece });
        }
        if last > end {
            let from = piece.from + (end - piece.offset);
            kept.push(Piece { offset: end, from, width: last - end, ..piece });
        }
    }
    *pieces = kept;
}

/// The bits that stand for a real number on its way to a net.
fn bits_of(value: f64) -> Bits {
    Bits::from_u64(64, value.to_bits())
}

/// The number that a driver gives a net, or nothing if it is off or has not
/// given one yet.
fn number_of(bits: &Bits) -> Option<f64> {
    bits.to_u64().map(f64::from_bits)
}

impl Run<'_> {
    /// The value of a net with a real number from all of its drivers.
    fn resolved_real(&self, signal: SignalId, resolution: Resolution) -> f64 {
        let links = self.program.links[signal as usize].iter();
        let own = links.filter_map(|link| {
            let value = &self.state.drivers[link.driver as usize].value;
            number_of(&value.slice(i64::from(link.from), link.width))
        });
        let outside = self.state.outside.get(&signal).and_then(number_of);
        resolution.resolve(own.chain(outside))
    }

    /// The present value of a net as the bits that its drivers give.
    fn present(&self, signal: SignalId) -> Option<Bits> {
        match &self.state.values[signal as usize] {
            Stored::Bits(bits) => Some(bits.clone()),
            Stored::Real(value) => Some(bits_of(*value)),
            _ => None,
        }
    }

    /// What each bit of a net is driven with, all drivers together.
    fn driven(&self, signal: SignalId, bit: u32, kind: NetKind, kept: Bit) -> Drive {
        let program = &self.program.program;
        let links = self.program.links[signal as usize].iter();
        let links = links.filter(|link| (link.to..link.to + link.width).contains(&bit));
        let drives = links.map(|link| {
            let driver = &program.drivers[link.driver as usize];
            let state = &self.state.drivers[link.driver as usize];
            let bit = state.value.get(link.from + bit - link.to);
            let drive = Drive::new(bit, driver.strength.0, driver.strength.1);
            if state.doubtful { drive.perhaps_off() } else { drive }
        });
        let outside = self
            .state
            .outside
            .get(&signal)
            .map(|bits| Drive::new(bits.get(bit), Strength::Strong, Strength::Strong));
        Drive::resolve(drives.chain(outside), kind, kept)
    }

    /// The value and strength of one bit of a signal, for `%v`.
    pub fn strength(&self, signal: SignalId, bit: u32) -> String {
        let Stored::Bits(value) = &self.state.values[signal as usize] else {
            return String::new();
        };
        let value = value.get(bit);
        let forced = self
            .state
            .pieces
            .get(&signal)
            .into_iter()
            .flatten()
            .any(|piece| (piece.offset..piece.offset + piece.width).contains(&bit));
        let drive = match &self.program.program.signals[signal as usize].kind {
            SignalKind::Net { kinds, .. } if !forced => {
                let kind =
                    kinds.iter().find(|(first, width, _)| (*first..first + width).contains(&bit));
                self.driven(signal, bit, kind.map_or(NetKind::Wire, |kind| kind.2), value)
            }
            _ => Drive::new(value, Strength::Strong, Strength::Strong),
        };
        drive.letters()
    }

    /// The value of a net from all of its drivers.
    pub fn resolved(&self, signal: SignalId, width: u32) -> Bits {
        let index = signal as usize;
        if self.program.plain[index] && !self.state.outside.contains_key(&signal) {
            return self.resolved_plain(signal, width);
        }
        let Stored::Bits(kept) = &self.state.values[index] else { return Bits::unknown(width) };
        let mut result = Bits::unknown(width);
        if let SignalKind::Net { kinds, .. } = &self.program.program.signals[index].kind {
            for (first, count, kind) in kinds {
                for bit in *first..first + count {
                    // A charge that nothing has driven yet is not known.
                    let kept = if kept.get(bit) == Bit::Z { Bit::X } else { kept.get(bit) };
                    result.set(bit, self.driven(signal, bit, *kind, kept).bit());
                }
            }
        }
        result
    }

    /// The same if all drivers have the usual strength.
    fn resolved_plain(&self, signal: SignalId, width: u32) -> Bits {
        let mut result = Bits::filled(width, Bit::Z);
        for (count, link) in self.program.links[signal as usize].iter().enumerate() {
            let value = &self.state.drivers[link.driver as usize].value;
            let (from, to) = (i64::from(link.from), i64::from(link.to));
            let own = value.slice(from, link.width);
            if count == 0 {
                result.splice(to, &own);
                continue;
            }
            let other = result.slice(to, link.width);
            let both = Bits::build(link.width, |index| {
                let (a, b) = (own.word(index), other.word(index));
                let (a_off, b_off) = (!a[0] & a[1], !b[0] & b[1]);
                // Where both drive and differ, nothing is known.
                let conflict = !a_off & !b_off & (a[0] ^ b[0] | a[1] ^ b[1]);
                let take = |plane: usize| a[plane] & !a_off | b[plane] & a_off;
                [take(0) | conflict, take(1) | conflict]
            });
            result.splice(to, &both);
        }
        result
    }

    /// Lets a driver find its value when its turn comes. A table sees each
    /// change of its inputs at once, so that it can tell their order.
    pub fn queue_driver(&mut self, driver: u32) -> Outcome {
        let program = self.program;
        if let Source::Table { entry, table } = program.program.drivers[driver as usize].source {
            self.look_up(driver, entry, table)?;
        }
        if std::mem::replace(&mut self.state.drivers[driver as usize].queued, true) {
            return Ok(());
        }
        self.activate(Event::Evaluate(driver))
    }

    /// Finds the state of a primitive with the present inputs.
    fn look_up(&mut self, driver: u32, entry: Address, table: u32) -> Outcome {
        let Value::Bits(inputs) = self.evaluate(entry, None)? else { return Ok(()) };
        let state = &mut self.state.drivers[driver as usize];
        let table = &self.program.program.tables[table as usize];
        state.state = table.output(&state.inputs, &inputs, state.state);
        state.inputs = inputs;
        Ok(())
    }

    /// Finds the value of a driver.
    pub fn drive(&mut self, driver: u32) -> Outcome {
        let program = self.program;
        let own = &program.program.drivers[driver as usize];
        self.state.drivers[driver as usize].queued = false;
        let (value, doubtful) = match own.source {
            Source::Code(entry) => match self.evaluate(entry, None)? {
                Value::Bits(value) => (value, false),
                Value::Real(value) => (bits_of(value), false),
            },
            Source::Switch { entry, active, inverted } => {
                let mut values = self.evaluate_all(entry, None)?;
                let mut bit = || match values.pop() {
                    Some(Slot::Bits(bits)) => bits.get(0),
                    _ => Bit::X,
                };
                let (control, data) = (bit(), bit());
                let data = match (data, inverted) {
                    (Bit::Zero, true) => Bit::One,
                    (Bit::One, true) => Bit::Zero,
                    (Bit::Z, _) => Bit::X,
                    (data, _) => data,
                };
                match control {
                    Bit::X | Bit::Z => (Bits::single(data), true),
                    _ if (control == Bit::One) == active => (Bits::single(data), false),
                    _ => (Bits::single(Bit::Z), false),
                }
            }
            Source::Table { entry, table } => {
                self.look_up(driver, entry, table)?;
                (Bits::single(self.state.drivers[driver as usize].state), false)
            }
        };
        let state = &mut self.state.drivers[driver as usize];
        if own.delay.is_zero() {
            return self.apply(driver, value, doubtful);
        }
        // A new value takes the place of one on its way, unless it is the same.
        let new = (value, doubtful);
        if state.pending.as_ref() == Some(&new) {
            return Ok(());
        }
        state.generation += 1;
        state.pending = None;
        if state.value == new.0 && state.doubtful == new.1 {
            return Ok(());
        }
        let ticks = wait(own.delay, &state.value, &new.0, new.1);
        if ticks == 0 {
            return self.apply(driver, new.0, new.1);
        }
        let generation = state.generation;
        state.pending = Some(new);
        self.later(ticks, Event::Drive(driver, generation))
    }

    /// A delayed value of a driver arrives.
    pub fn arrive(&mut self, driver: u32, generation: u64) -> Outcome {
        let state = &mut self.state.drivers[driver as usize];
        if state.generation != generation {
            return Ok(());
        }
        match state.pending.take() {
            Some((value, doubtful)) => self.apply(driver, value, doubtful),
            None => Ok(()),
        }
    }

    fn apply(&mut self, driver: u32, value: Bits, doubtful: bool) -> Outcome {
        let state = &mut self.state.drivers[driver as usize];
        if state.value == value && state.doubtful == doubtful {
            return Ok(());
        }
        state.value = value;
        state.doubtful = doubtful;
        let program = self.program;
        let targets = &program.program.drivers[driver as usize].targets;
        if let [part] = targets[..]
            && program.alone[driver as usize]
            && !self.state.pieces.contains_key(&part.signal)
            && !self.state.outside.contains_key(&part.signal)
        {
            let value = self.state.drivers[driver as usize].value.clone();
            return self.replace_part(part, value);
        }
        self.resolve_all(targets)
    }

    fn resolve_all(&mut self, targets: &[Part]) -> Outcome {
        for (index, part) in targets.iter().enumerate() {
            if !targets[..index].iter().any(|other| other.signal == part.signal) {
                self.resolve(part.signal)?;
            }
        }
        Ok(())
    }

    /// Finds the value of a net again after a driver has changed.
    fn resolve(&mut self, signal: SignalId) -> Outcome {
        let program = self.program;
        self.spend(program.links[signal as usize].len() as u64 / 4)?;
        let (value, delay) = match &program.program.signals[signal as usize].kind {
            SignalKind::Net { width, delay, decay, .. } => {
                let value = self.resolved(signal, *width);
                if decay.is_some() {
                    self.age(signal)?;
                }
                (value, delay)
            }
            SignalKind::RealNet { resolution, delay } => {
                (bits_of(self.resolved_real(signal, *resolution)), delay)
            }
            _ => return Ok(()),
        };
        if delay.is_zero() {
            return self.show_net(signal, value);
        }
        let Some(present) = self.present(signal) else { return Ok(()) };
        let ticks = wait(*delay, &present, &value, false);
        let same = present == value;
        let late = self.state.late.entry(signal).or_default();
        if late.pending.as_ref() == Some(&value) {
            return Ok(());
        }
        late.generation += 1;
        late.pending = None;
        if same {
            return Ok(());
        }
        if ticks == 0 {
            return self.show_net(signal, value);
        }
        let generation = late.generation;
        late.pending = Some(value);
        self.later(ticks, Event::Net(signal, generation))
    }

    /// A delayed value of a net arrives.
    pub fn settle(&mut self, signal: SignalId, generation: u64) -> Outcome {
        let Some(late) = self.state.late.get_mut(&signal) else { return Ok(()) };
        if late.generation != generation {
            return Ok(());
        }
        match late.pending.take() {
            Some(value) => self.show_net(signal, value),
            None => Ok(()),
        }
    }

    /// Gives a net its value, except where a `force` holds it.
    fn show_net(&mut self, signal: SignalId, mut value: Bits) -> Outcome {
        if let Some(pieces) = self.state.pieces.get(&signal) {
            for piece in pieces {
                match &self.state.bound[piece.binding as usize] {
                    Some(Value::Bits(held)) => {
                        let part = held.slice(i64::from(piece.from), piece.width);
                        value.splice(i64::from(piece.offset), &part);
                    }
                    Some(Value::Real(held)) => value = bits_of(*held),
                    None => {}
                }
            }
        }
        self.replace(signal, value)
    }

    /// Remembers which charges have no driver, and looks at them later.
    pub fn age(&mut self, signal: SignalId) -> Outcome {
        let SignalKind::Net { width, decay: Some(decay), .. } =
            self.program.program.signals[signal as usize].kind
        else {
            return Ok(());
        };
        let alone: Vec<bool> = (0..width)
            .map(|bit| self.driven(signal, bit, NetKind::Wire, Bit::Z) == Drive::OFF)
            .collect();
        let time = self.state.time;
        let late = self.state.late.entry(signal).or_default();
        let mut begins = !self.state.started || time == 0;
        for (since, alone) in late.alone.iter_mut().zip(alone) {
            if !alone {
                *since = None;
            } else if since.is_none() {
                *since = Some(time);
                begins = true;
            }
        }
        if begins { self.later(decay, Event::Decay(signal)) } else { Ok(()) }
    }

    /// Loses the charges that have been without a driver for long enough.
    pub fn decay(&mut self, signal: SignalId) -> Outcome {
        let SignalKind::Net { decay: Some(decay), .. } =
            self.program.program.signals[signal as usize].kind
        else {
            return Ok(());
        };
        let Stored::Bits(mut value) = self.state.values[signal as usize].clone() else {
            return Ok(());
        };
        let time = self.state.time;
        let late = self.state.late.entry(signal).or_default();
        for (bit, since) in (0..).zip(&late.alone) {
            if since.is_some_and(|since| time - since >= decay) {
                value.set(bit, Bit::X);
            }
        }
        self.show_net(signal, value)
    }

    /// Gives an item a value from outside.
    pub fn set(&mut self, parts: &[Part], value: &Value) -> Outcome<bool> {
        let Some(first) = parts.first() else { return Ok(false) };
        let slot = match (&self.program.program.signals[first.signal as usize].kind, value) {
            (SignalKind::Net { .. }, Value::Bits(bits)) => {
                let mut offset = 0;
                for part in parts.iter().rev() {
                    let SignalKind::Net { width, .. } =
                        self.program.program.signals[part.signal as usize].kind
                    else {
                        continue;
                    };
                    let whole = self.state.outside.entry(part.signal);
                    let whole = whole.or_insert_with(|| Bits::filled(width, Bit::Z));
                    let resized = bits.resize(bits.width().max(offset + part.width), false);
                    let own = resized.slice(i64::from(offset), part.width);
                    whole.splice(i64::from(part.offset), &own);
                    offset += part.width;
                }
                self.state.steps = 0;
                self.resolve_all(parts)?;
                return Ok(true);
            }
            (SignalKind::RealNet { .. }, value) => {
                let value = match value {
                    Value::Real(value) => bits_of(*value),
                    // `z` turns the driver off; other bits are no number.
                    Value::Bits(bits) if (0..bits.width()).all(|bit| bits.get(bit) == Bit::Z) => {
                        Bits::filled(64, Bit::Z)
                    }
                    Value::Bits(_) => return Ok(false),
                };
                self.state.outside.insert(first.signal, value);
                self.state.steps = 0;
                self.resolve_all(parts)?;
                return Ok(true);
            }
            (SignalKind::Bits(width), Value::Bits(bits)) => Slot::Bits(bits.resize(*width, false)),
            (SignalKind::Real, Value::Real(value)) => Slot::Real(*value),
            _ => return Ok(false),
        };
        self.state.steps = 0;
        self.write(first.signal, None, None, slot)?;
        Ok(true)
    }

    /// Begins a procedural continuous assignment.
    pub fn begin(&mut self, binding: u32) -> Outcome {
        let program = self.program;
        let own = &program.program.bindings[binding as usize];
        self.free(&own.targets, own.force);
        let mut from = 0;
        for part in own.targets.iter().rev() {
            let piece =
                Piece { binding, force: own.force, offset: part.offset, from, width: part.width };
            self.state.pieces.entry(part.signal).or_default().push(piece);
            from += part.width;
        }
        self.state.bound[binding as usize] = Some(Value::Real(0.0));
        self.bind(binding)
    }

    /// Finds the value of a procedural continuous assignment again.
    pub fn bind(&mut self, binding: u32) -> Outcome {
        if self.state.bound[binding as usize].is_none() {
            return Ok(());
        }
        let program = self.program;
        let own = &program.program.bindings[binding as usize];
        let value = self.evaluate(own.entry, None)?;
        self.state.bound[binding as usize] = Some(value);
        self.hold(&own.targets)
    }

    /// Writes what the procedural continuous assignments give to signals.
    fn hold(&mut self, targets: &[Part]) -> Outcome {
        for part in targets {
            let mut pieces = self.state.pieces.get(&part.signal).cloned().unwrap_or_default();
            // `force` comes last, so it wins.
            pieces.sort_by_key(|piece| piece.force);
            let Stored::Bits(mut value) = self.state.values[part.signal as usize].clone() else {
                let held = pieces
                    .last()
                    .and_then(|piece| self.state.bound[piece.binding as usize].clone());
                if let (Some(Value::Real(held)), Stored::Real(old)) =
                    (held, &mut self.state.values[part.signal as usize])
                {
                    let same = old.to_bits() == held.to_bits();
                    *old = held;
                    if !same {
                        self.changed(part.signal, None)?;
                    }
                }
                continue;
            };
            for piece in pieces {
                if let Some(Value::Bits(held)) = &self.state.bound[piece.binding as usize] {
                    let own = held.slice(i64::from(piece.from), piece.width);
                    value.splice(i64::from(piece.offset), &own);
                }
            }
            self.replace(part.signal, value)?;
        }
        Ok(())
    }

    /// Takes signals from the procedural continuous assignments of one sort.
    fn free(&mut self, targets: &[Part], force: bool) {
        for part in targets {
            let Some(pieces) = self.state.pieces.get_mut(&part.signal) else { continue };
            let before: Vec<u32> = pieces.iter().map(|piece| piece.binding).collect();
            cut(pieces, force, part.offset, part.width);
            if pieces.is_empty() {
                self.state.pieces.remove(&part.signal);
            }
            for binding in before {
                let mut others = self.state.pieces.values().flatten();
                if !others.any(|piece| piece.binding == binding) {
                    self.state.bound[binding as usize] = None;
                }
            }
        }
    }

    /// Ends procedural continuous assignments. A variable keeps its value
    /// unless an `assign` still holds it; a net follows its drivers again.
    pub fn release(&mut self, alias: u32, force: bool) -> Outcome {
        let program = self.program;
        let targets = &program.program.aliases[alias as usize];
        self.free(targets, force);
        self.resolve_all(targets)?;
        self.hold(targets)
    }
}
