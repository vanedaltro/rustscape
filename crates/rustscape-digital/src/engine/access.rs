//! Reading and writing signals.

use std::sync::Arc;

use super::machine::Slot;
use super::{Outcome, Run, State, Stored, Update};
use crate::bits::Bits;
use crate::program::{Part, SignalId, Variable};
use crate::show::Value;

impl State {
    /// The value of some parts of signals, the highest bits first.
    pub fn parts(&self, parts: &[Part]) -> Bits {
        let part = |part: &Part| match self.values.get(part.signal as usize) {
            Some(Stored::Bits(bits)) => bits.slice(i64::from(part.offset), part.width),
            _ => Bits::unknown(part.width),
        };
        match parts {
            [single] => part(single),
            _ => Bits::concat(&parts.iter().map(part).collect::<Vec<_>>()),
        }
    }

    /// The value of a named net or variable.
    pub fn item(&self, parts: &[Part]) -> Option<Value> {
        match self.values.get(parts.first()?.signal as usize)? {
            Stored::Bits(_) => Some(Value::Bits(self.parts(parts))),
            Stored::Real(value) => Some(Value::Real(*value)),
            _ => None,
        }
    }
}

/// Puts a value into an element or a part. Returns the vector before if
/// something changes; an array and a real number have an empty answer.
fn put(
    place: &mut Stored,
    element: Option<Option<i64>>,
    part: Option<(Option<i64>, u32)>,
    value: Slot,
) -> Option<Option<Bits>> {
    let splice = |old: &mut Bits, value: Bits| -> Option<Bits> {
        let mut new = value;
        if let Some((offset, _)) = part {
            let mut whole = old.clone();
            whole.splice(offset?, &new);
            new = whole;
        }
        (new != *old).then(|| std::mem::replace(old, new))
    };
    let index = |length: usize| {
        let index = usize::try_from(element.flatten()?).ok()?;
        (index < length).then_some(index)
    };
    match (place, value) {
        (Stored::Bits(old), Slot::Bits(value)) => splice(old, value).map(Some),
        (Stored::Real(old), Slot::Real(value)) => {
            let changed = old.to_bits() != value.to_bits();
            *old = value;
            changed.then_some(None)
        }
        (Stored::Array(words), Slot::Bits(value)) => {
            let index = index(words.len())?;
            splice(&mut Arc::make_mut(words)[index], value).map(|_| None)
        }
        (Stored::RealArray(words), Slot::Real(value)) => {
            let index = index(words.len())?;
            let place = &mut Arc::make_mut(words)[index];
            let changed = place.to_bits() != value.to_bits();
            *place = value;
            changed.then_some(None)
        }
        _ => None,
    }
}

impl Run<'_> {
    pub fn load(&self, frame: Option<u32>, variable: Variable, element: Option<Slot>) -> Slot {
        let stored = match variable {
            Variable::Signal(signal) => &self.state.values[signal as usize],
            Variable::Local(local) => {
                let frame = frame.and_then(|frame| self.state.frames.get(frame as usize));
                let Some(stored) = frame.and_then(|frame| frame.get(local as usize)) else {
                    return Slot::Index(None);
                };
                stored
            }
        };
        let index = match element {
            Some(Slot::Index(Some(index))) => usize::try_from(index).ok(),
            _ => None,
        };
        match stored {
            Stored::Bits(bits) => Slot::Bits(bits.clone()),
            Stored::Real(value) => Slot::Real(*value),
            Stored::Array(words) => {
                let word = index.and_then(|index| words.get(index));
                let width = words.first().map_or(1, Bits::width);
                Slot::Bits(word.cloned().unwrap_or_else(|| Bits::unknown(width)))
            }
            Stored::RealArray(words) => {
                Slot::Real(index.and_then(|index| words.get(index)).copied().unwrap_or(0.0))
            }
            Stored::Event => Slot::Index(None),
        }
    }

    pub fn store(
        &mut self,
        frame: Option<u32>,
        variable: Variable,
        element: Option<Option<i64>>,
        part: Option<(Option<i64>, u32)>,
        value: Slot,
    ) -> Outcome {
        match variable {
            Variable::Signal(signal) => self.write(signal, element, part, value),
            Variable::Local(local) => {
                let frame = frame.and_then(|frame| self.state.frames.get_mut(frame as usize));
                if let Some(place) = frame.and_then(|frame| frame.get_mut(local as usize)) {
                    put(place, element, part, value);
                }
                Ok(())
            }
        }
    }

    /// Changes a variable, and lets everything know that depends on it.
    pub fn write(
        &mut self,
        signal: SignalId,
        element: Option<Option<i64>>,
        part: Option<(Option<i64>, u32)>,
        value: Slot,
    ) -> Outcome {
        if !self.state.pieces.is_empty() && self.state.pieces.contains_key(&signal) {
            return self.write_around(signal, part, value);
        }
        match put(&mut self.state.values[signal as usize], element, part, value) {
            Some(before) => self.changed(signal, before.as_ref()),
            None => Ok(()),
        }
    }

    /// Changes only what no procedural continuous assignment holds.
    fn write_around(
        &mut self,
        signal: SignalId,
        part: Option<(Option<i64>, u32)>,
        value: Slot,
    ) -> Outcome {
        let (Slot::Bits(value), Stored::Bits(old)) = (value, &self.state.values[signal as usize])
        else {
            return Ok(());
        };
        let mut new = old.clone();
        match part {
            Some((Some(offset), _)) => new.splice(offset, &value),
            Some((None, _)) => return Ok(()),
            None => new = value,
        }
        for piece in self.state.pieces.get(&signal).into_iter().flatten() {
            let offset = i64::from(piece.offset);
            new.splice(offset, &old.slice(offset, piece.width));
        }
        self.replace(signal, new)
    }

    /// Gives a signal a new vector, whatever holds it.
    pub fn replace(&mut self, signal: SignalId, new: Bits) -> Outcome {
        match put(&mut self.state.values[signal as usize], None, None, Slot::Bits(new)) {
            Some(before) => self.changed(signal, before.as_ref()),
            None => Ok(()),
        }
    }

    /// The same for some of its bits.
    pub fn replace_part(&mut self, part: Part, new: Bits) -> Outcome {
        let place = Some((Some(i64::from(part.offset)), part.width));
        let values = &mut self.state.values[part.signal as usize];
        match put(values, None, place, Slot::Bits(new)) {
            Some(before) => self.changed(part.signal, before.as_ref()),
            None => Ok(()),
        }
    }

    /// Lets everything know that depends on a signal.
    pub fn changed(&mut self, signal: SignalId, before: Option<&Bits>) -> Outcome {
        let program = self.program;
        let fan = &program.fans[signal as usize];
        let bits = match (before, &self.state.values[signal as usize]) {
            (Some(before), Stored::Bits(now)) => before.difference(now),
            _ => None,
        };
        let (low, high) = bits.unwrap_or((0, u32::MAX));
        for (driver, first, last) in &fan.drivers {
            if *first <= high && low <= *last {
                self.queue_driver(*driver)?;
            }
        }
        for binding in &fan.bindings {
            if self.state.bound[*binding as usize].is_some() {
                self.activate(super::Event::Bind(*binding))?;
            }
        }
        self.mark(&fan.items);
        self.notify(signal, before)
    }

    /// Schedules a non-blocking assignment.
    pub fn schedule(&mut self, update: Update, delay: u64) -> Outcome {
        if delay == 0 {
            return self.update(update);
        }
        self.later(delay, super::Event::Update(Box::new(update)))
    }
}
