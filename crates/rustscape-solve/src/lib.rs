//! Runs compiled models: finds a consistent start, advances time and handles
//! events.
//!
//! [`Simulator`] is the entry point. It owns the state of one run; many can
//! share one compiled model, also on different threads.

mod buffer;
mod companion;
mod complex;
mod constrained;
mod count;
mod delay;
mod diagnose;
mod dual;
mod event;
mod host;
mod impulse;
mod inspect;
mod integrate;
mod interrupt;
pub mod linear;
mod plan;
mod shape;
mod signals;
mod simulator;
mod start;
mod tally;
pub mod tape;
mod trace;
mod trim;

pub use companion::{Companion, Failure, Place, Read};
pub use complex::Complex;
pub use count::{EventSource, RunStatistics};
pub use host::{HostFunctions, InputFunction, TimeFunction};
pub use inspect::Moment;
pub use interrupt::{interruptible, is_interrupted, is_interruptible};
pub use simulator::{
    Cancel, EventOutcome, Exchange, Layout, Method, Progress, Receive, SavedExchange, Settings,
    Simulator, Snapshot,
};
pub use start::{OperatingPoint, Start};
pub use tally::{Sample, Tally};
pub use trace::{ModeChange, Sampling, Trace};
pub use trim::{Free, Trim};
