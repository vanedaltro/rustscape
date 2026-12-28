//! Turns a flat equation model into a system that can be solved step by step.
//!
//! [`compile`] prepares a [`Model`](rustscape_ir::Model) once. A model with
//! switches has a different structure for each combination of conditions, so
//! [`CompiledModel::system`] analyses each such [`Mode`] when it is first
//! needed and remembers the result.
//!
//! A [`System`] says which quantities are states and how to compute all others
//! from them, one [`Block`] after another.

mod alias;
mod checks;
mod clocks;
mod compiled;
mod diagnose;
mod explore;
mod fold;
mod hidden;
mod hybrid;
pub mod native;
mod phasor;
mod reduce;
mod runtime;
mod scalar;
mod share;
mod statistics;
pub mod structure;
mod system;
mod tear;
mod whole;

pub use clocks::Clock;
pub use compiled::{CompiledModel, Mode, Options, compile};
pub use fold::simplify;
pub use phasor::{Phasor, PhasorKind, PhasorPart, Phasors};
pub use reduce::Selection;
pub use runtime::{
    ChartPlan, Check, DelayPlan, EnergyPlan, EventPlan, IntegralPlan, LimitPlan, NoisePlan,
    NominalSource, RampPlan, Runtime, SamplerPlan, SlewPlan, Stage, StimulusPlan, Subject, Target,
    TransitionPlan,
};
pub use scalar::{Host, InputDerivative, Point, Symbol, SymbolId, SymbolKind};
pub use statistics::{Entry, Statistics};
pub use system::{State, System};
pub use tear::Block;
pub use whole::Whole;
