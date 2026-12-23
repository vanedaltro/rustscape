//! Runs compiled models: finds a consistent start, advances time and handles
//! events.
//!
//! [`Simulator`] is the entry point. It owns the state of one run; many can
//! share one compiled model, also on different threads.

mod buffer;
mod constrained;
mod count;
mod delay;
mod diagnose;
mod event;
mod impulse;
mod integrate;
pub mod linear;
mod plan;
mod shape;
mod signals;
mod simulator;
mod start;
mod tally;
pub mod tape;
mod trace;

pub use count::{EventSource, RunStatistics};
pub use simulator::{
    Cancel, HostFunctions, Method, Progress, Receive, Settings, Simulator, Snapshot,
};
pub use start::{OperatingPoint, Start};
pub use tally::{Sample, Tally};
pub use trace::{ModeChange, Sampling, Trace};
