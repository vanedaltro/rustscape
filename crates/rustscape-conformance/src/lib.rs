//! Runs reference cases and reports which language features are proven to work.
//!
//! A case is a directory holding a `case.toml` manifest, a model and, when the
//! reference is not a formula, a CSV file. The format is documented in
//! `conformance/README.md`.

pub mod clauses;
pub mod compare;
pub mod digital;
pub mod engine;
pub mod expr;
pub mod manifest;
pub mod mixed;
pub mod report;
pub mod suite;
pub mod trajectory;
