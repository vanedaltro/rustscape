//! The C interfaces of units.
//!
//! # How it stays safe
//!
//! The library of a unit is code of others, which can do anything. It is loaded
//! only because a user named the file of the unit. What can be ensured here is
//! that this side keeps the rules of the standard:
//!
//! - `library` loads a library and finds its functions, with the types of the
//!   standard. `two` and `three` call them, and `log` is called by them. No
//!   other module is `unsafe`.
//! - Every call passes pointers to memory that lives longer than the call and
//!   has the size that the call states.
//! - An instance owns its pointer, its library and the saved states, and frees
//!   them in the order of the standard. After a fatal error it calls nothing
//!   more.
//! - The functions that a unit calls touch nothing but a list of messages, and
//!   do not panic.

#[cfg(not(any(unix, windows)))]
mod absent;
mod library;
mod log;
mod three;
mod two;

use std::path::PathBuf;
use std::sync::Arc;

use super::document::{Type, Version};
use super::{Kind, wire};

pub use library::{Loaded, Shared};

/// Why a function of a unit has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// There is none for these values, but others can be tried.
    Discard(String),
    /// The instance cannot be used any more.
    Broken(String),
}

pub type Outcome<T> = Result<T, Trouble>;

/// The numbers of one variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub reference: u32,
    pub kind: Type,
    pub count: usize,
    /// Its name, for messages.
    pub name: String,
}

/// What must be known to make instances of a unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Setup {
    pub version: Version,
    pub kind: Kind,
    pub library: PathBuf,
    /// The directory `resources`.
    pub resources: PathBuf,
    pub token: String,
    /// The name of the instance.
    pub name: String,
    pub categories: Vec<String>,
    pub once_per_process: bool,
    pub states: usize,
    pub indicators: usize,
    pub inputs: Vec<Slot>,
    /// How many of the slots of inputs can change continuously.
    pub continuous_inputs: usize,
    pub parameters: Vec<Slot>,
    pub outputs: Vec<Slot>,
    pub held: Vec<Slot>,
}

/// What a unit says after its discrete variables were updated.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Update {
    pub again: bool,
    pub terminate: bool,
    pub states_changed: bool,
    pub next: Option<f64>,
}

/// One instance. The functions have the meaning of those of the standard with
/// similar names.
pub trait Native: Send {
    fn set(&mut self, slots: &[Slot], values: &[f64]) -> Outcome<()>;
    fn get(&mut self, slots: &[Slot], values: &mut [f64]) -> Outcome<()>;
    fn enter_initialization(&mut self, time: f64, stop: Option<f64>, tolerance: f64)
    -> Outcome<()>;
    fn exit_initialization(&mut self) -> Outcome<()>;
    fn enter_event_mode(&mut self) -> Outcome<()>;
    fn update_discrete(&mut self) -> Outcome<Update>;
    fn enter_continuous_mode(&mut self) -> Outcome<()>;
    fn set_time(&mut self, time: f64) -> Outcome<()>;
    fn set_states(&mut self, values: &[f64]) -> Outcome<()>;
    fn states(&mut self, values: &mut [f64]) -> Outcome<()>;
    fn derivatives(&mut self, values: &mut [f64]) -> Outcome<()>;
    fn indicators(&mut self, values: &mut [f64]) -> Outcome<()>;
    /// Whether an event follows, and whether the unit wants to end.
    fn completed_step(&mut self) -> Outcome<(bool, bool)>;
    /// Returns whether the unit wants to end.
    fn do_step(&mut self, time: f64, step: f64) -> Outcome<bool>;
    fn save(&mut self) -> Outcome<u64>;
    fn load(&mut self, saved: u64) -> Outcome<()>;
    fn free(&mut self, saved: u64);
}

/// Makes an instance.
pub fn instantiate(setup: &Setup, library: &Arc<Loaded>) -> Outcome<Box<dyn Native>> {
    Ok(match setup.version {
        Version::Two => Box::new(two::Instance::new(setup, library)?),
        Version::Three => Box::new(three::Instance::new(setup, library)?),
    })
}

/// How a call ended, from the number that the unit returned.
fn check(status: i32, function: &str, log: &log::Log) -> Outcome<()> {
    let text = |how: &str| {
        let messages = log.take();
        match messages.as_slice() {
            [] => format!("`{function}` {how}"),
            _ => format!("`{function}` {how}: {}", messages.join("; ")),
        }
    };
    match status {
        0 | 1 => Ok(()),
        2 => Err(Trouble::Discard(text("gave no result"))),
        3 => Err(Trouble::Broken(text("failed"))),
        4 => Err(Trouble::Broken(text("failed for good"))),
        5 => Err(Trouble::Broken(text("goes on by itself, which it may not"))),
        other => Err(Trouble::Broken(text(&format!("returned {other}, which means nothing")))),
    }
}

/// An integer for a unit.
fn whole(slot: &Slot, value: f64) -> Outcome<f64> {
    let rounded = value.round();
    match slot.kind.range() {
        Some((least, most)) if !(least..=most).contains(&rounded) => {
            Err(Trouble::Discard(format!("`{}` cannot be {value}", slot.name)))
        }
        _ => Ok(rounded),
    }
}

/// The parts of a list of slots that have the same type and follow each other,
/// with the places of their values.
fn runs(slots: &[Slot]) -> impl Iterator<Item = (Type, &[Slot], std::ops::Range<usize>)> {
    let mut place = 0;
    slots.chunk_by(|a, b| a.kind == b.kind).map(move |run| {
        let count: usize = run.iter().map(|slot| slot.count).sum();
        let range = place..place + count;
        place = range.end;
        (run[0].kind, run, range)
    })
}

impl wire::Pack for Slot {
    fn pack(&self, to: &mut wire::Writer) {
        to.put(&self.reference);
        to.put(&(self.kind as u8));
        to.put(&self.count);
        to.put(&self.name);
    }

    fn unpack(from: &mut wire::Reader<'_>) -> Option<Self> {
        let kinds = [
            Type::Float64,
            Type::Float32,
            Type::Int8,
            Type::UInt8,
            Type::Int16,
            Type::UInt16,
            Type::Int32,
            Type::UInt32,
            Type::Int64,
            Type::UInt64,
            Type::Boolean,
            Type::String,
            Type::Binary,
            Type::Clock,
        ];
        let reference = from.get()?;
        let kind = *kinds.get(usize::from(from.get::<u8>()?))?;
        Some(Self { reference, kind, count: from.get()?, name: from.get()? })
    }
}
