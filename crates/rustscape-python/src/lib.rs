//! The Python package `rustscape`.
//!
//! This crate only translates between Python and `rustscape::session`; the
//! modules in `python/rustscape` add what is easier to write in Python.
//! `docs/bindings/python.md` describes the package for users.
//!
//! Three rules hold everywhere:
//!
//! - whatever computes releases the interpreter lock first; see `running`,
//! - nobody waits for a lock of this crate while holding that of the
//!   interpreter, so that they cannot wait for each other,
//! - a panic becomes an exception and spoils only its own object.

#![allow(clippy::doc_markdown, reason = "Python shows the comments of its classes to users")]
#![allow(clippy::needless_pass_by_value, reason = "PyO3 converts arguments into values")]
#![allow(clippy::unused_self, reason = "Python calls methods with an object")]

mod analysis;
mod assembly;
mod build;
mod compiled;
mod data;
mod difference;
mod digital;
mod error;
mod exclusive;
mod faults;
mod functions;
mod mixed;
mod model_tests;
mod netlist;
mod network;
mod notebook;
mod optimise;
mod periodic;
mod project;
mod report;
mod results;
mod running;
mod simulation;
mod watch;

/// What `rustscape` and `rustscape.build` are made of.
///
/// The free-threaded build of Python is not supported yet.
#[pyo3::pymodule(gil_used = true)]
mod _native {
    #[pymodule_export]
    use crate::analysis::{Design, Distribution, Linear, Stop, fit, logarithmic};
    #[pymodule_export]
    use crate::assembly::Assembly;
    #[pymodule_export]
    use crate::build::{
        Child, Component, Definition, Domain, Expr, Function, Library, Node, Table, array,
        quantity, time,
    };
    #[pymodule_export]
    use crate::compiled::CompiledModel;
    #[pymodule_export]
    use crate::difference::Comparison;
    #[pymodule_export]
    use crate::digital::{DigitalModel, DigitalSimulation, DigitalSnapshot};
    #[pymodule_export]
    use crate::faults::FaultTable;
    #[pymodule_export]
    use crate::mixed::{MixedModel, MixedSimulation, MixedSnapshot};
    #[pymodule_export]
    use crate::model_tests::{TestReport, run_tests};
    #[pymodule_export]
    use crate::netlist::{Netlist, NetlistTable};
    #[pymodule_export]
    use crate::network::{Line, Network};
    #[pymodule_export]
    use crate::periodic::PeriodicState;
    #[pymodule_export]
    use crate::project::{Model, Project, hertz, seconds};
    #[pymodule_export]
    use crate::results::{Numbers, Results};
    #[pymodule_export]
    use crate::simulation::{Canceller, Simulation, Snapshot};
    #[pymodule_export]
    use crate::watch::{Watch, read_changes, write_changes};
}
