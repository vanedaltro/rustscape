//! Runs compiled models: finds a consistent start, advances time and handles
//! events.
//!
//! [`Simulator`] is the entry point. It owns the state of one run; many can
//! share one compiled model, also on different threads.

mod buffer;
mod complex;
mod constrained;
mod delay;
mod diagnose;
mod dual;
mod event;
mod impulse;
mod integrate;
pub mod linear;
mod plan;
mod shape;
mod signals;
mod simulator;
mod start;
pub mod tape;
mod trace;

pub use complex::Complex;
pub use simulator::{Cancel, HostFunctions, Method, Progress, Settings, Simulator, Snapshot};
pub use start::{OperatingPoint, Start};
pub use trace::{ModeChange, Sampling, Trace};
