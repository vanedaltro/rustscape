//! Analyses of compiled models.

mod eigen;
mod experiment;
mod gradient;
mod linear;
mod matrix;
mod names;
mod point;
mod precise;
mod reduce;
mod response;
mod roots;
mod sparse;
mod threshold;

use rustscape_ir::{Diagnostic, Severity};

pub use experiment::Experiment;
pub use linear::{DelayedTerms, Linear, linearise};
pub use matrix::{Matrix, SparseMatrix};
pub use names::Channel;
pub use point::{
    EquationReport, OperatingPoint, PointReport, RateReport, operating_point, report, trim,
};
pub use reduce::{MOST_STATES, StateSpace};
pub use response::{FrequencyResponse, logarithmic};
pub use rustscape_solve::{Complex, Free, Trim};

/// A result, or messages that explain why there is none.
pub type Outcome<T> = Result<T, Vec<Diagnostic>>;

fn error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, message)
}

fn warning(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Warning, message)
}
