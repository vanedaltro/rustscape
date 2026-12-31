//! A language server for Scape and Verilog-A.
//!
//! [`serve`] talks to an editor in the language server protocol. The program
//! `rustscape-lsp` does so through its standard input and output.
//!
//! [`Texts`] gives the same help to a program that keeps the texts itself.
//!
//! The files of a project are kept in a `Snapshot` with all changes that are
//! not saved. `Project` knows what has to be looked at after a change, and
//! threads do it, so that the next key never waits for the analysis of the last
//! one. Names are followed on the syntax trees alone, so that files with
//! mistakes have answers as well.

mod bench;
mod complete;
mod format;
mod hover;
mod jobs;
mod mechanism;
mod names;
mod parts;
mod project;
mod rename;
mod report;
mod rpc;
mod server;
mod snapshot;
#[cfg(test)]
mod tests;
mod text;
mod texts;
mod uri;
mod verilog;

pub use server::serve;
pub use texts::{Texts, place};
