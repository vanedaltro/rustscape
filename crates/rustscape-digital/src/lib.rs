//! An event-driven engine for digital designs with four-state logic.
//!
//! A front end describes a design as a [`Program`]: signals, drivers and code
//! with resolved names and sizes. An [`Engine`] runs it with the regions that
//! IEEE Std 1364 prescribes: active events, those with a zero delay, updates
//! of non-blocking assignments, and what observes the end of a moment. Where
//! the standard leaves the order open, it is first come, first served, so
//! each run gives the same events in the same order.
//!
//! Time is a whole number of ticks, the finest precision of the design, so
//! that it never drifts. The complete state can be copied with
//! [`Engine::snapshot`] and put back.
//!
//! [`wave`] writes what [`Engine`] records as VCD or FST.

mod arithmetic;
mod bits;
mod engine;
mod program;
mod show;
mod strength;
mod table;
pub mod wave;

pub use arithmetic::{Binary, Unary, clog2, from_decimal, from_real, merge, to_real};
pub use bits::{Bit, Bits, MAX_WIDTH};
pub use engine::{Dump, Engine, Moment, Record, Settings, Snapshot, Status};
pub use program::{
    Address, Argument, Binding, Clock, Declared, Delay, Driver, Edge, Item, Memory, Op, Part,
    Process, ProcessKind, Program, Radix, RealFunction, RealOperator, Routine, Scope, ScopeKind,
    Show, ShowKind, Signal, SignalId, SignalKind, Source, Term, Variable, Watched,
};
pub use show::{Value, formats, formats_with};
pub use strength::{Drive, NetKind, Resolution, Strength};
pub use table::{Entry, Row, Table};
