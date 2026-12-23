//! The Scape modelling language and its Simscape-compatible profile.
//!
//! [`model::Project`] collects model files, checks them and builds models from
//! them. The other modules are its parts: [`syntax`] turns text into a tree,
//! and [`value`] computes with values that are known at compile time.
//!
//! How models are written is described in `docs/language/reference.md`.

pub mod model;
mod spelling;
pub mod syntax;
pub mod value;
