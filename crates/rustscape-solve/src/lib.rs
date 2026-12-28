//! Runs compiled models: finds a consistent start, advances time and handles
//! events.
//!
//! [`Simulator`] is the entry point. It owns the state of one run; many can
//! share one compiled model, also on different threads.

mod analog;
mod buffer;
mod ceiling;
mod certain;
mod clock;
mod companion;
mod complex;
mod constrained;
mod count;
mod crew;
mod delay;
mod diagnose;
mod dual;
mod event;
mod explain;
mod host;
mod impulse;
mod inspect;
mod integrate;
mod interrupt;
mod limit;
pub mod linear;
mod outcome;
mod pieces;
mod plan;
mod point;
mod profile;
mod shape;
mod signals;
mod simulator;
mod start;
mod tally;
pub mod tape;
mod times;
mod trace;
mod trim;
mod why;

pub use analog::Analysis;
pub use companion::{Companion, Failure, Place, Read, Said};
pub use complex::Complex;
pub use count::{EventSource, RunStatistics};
pub use explain::{LinkingEquation, MissedTarget, StartCause, StartProblem};
pub use host::{HostFunctions, InputFunction, TimeFunction};
pub use inspect::Moment;
pub use interrupt::{interruptible, is_interrupted, is_interruptible, poll};
pub use pieces::Pieces;
pub use point::ModelMessage;
pub use profile::{ComponentProfile, RunProfile, Work};
pub use simulator::{
    Cancel, EventOutcome, Exchange, Glance, Layout, Method, Progress, Receive, SavedExchange,
    Settings, Simulator, Snapshot, Watcher,
};
pub use start::{OperatingPoint, Start};
pub use tally::{Sample, Tally};
pub use times::{Activity, RunTimes};
pub use trace::{ModeChange, Sampling, Trace};
pub use trim::{Free, Trim};
pub use why::{
    ActiveCondition, AskedVariable, Assignment, CauseKind, ChangeCause, Determination,
    ExplainedChange, ExplainedValue, FailedIteration, LinkedGroup, MomentRecorder, SlowStretch,
    SpanRecorder, StepLimit, ValueEquation, ValueTerm, WorkRecorder,
};
