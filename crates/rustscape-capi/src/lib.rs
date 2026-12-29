//! The C interface of rustscape.
//!
//! This crate only translates between C and `rustscape::session`; it has no
//! behaviour of its own. `include/rustscape.h` is made from its source by
//! `cargo xtask header update`, so the comments here are those that C
//! programmers read. `docs/bindings/c.md` introduces the interface.
//!
//! # How it stays safe
//!
//! - `foreign` alone reads and writes memory of the caller, and `callback`
//!   alone calls functions of the caller. The generator of the header refuses
//!   `unsafe` code anywhere else. What remains there are the attributes that
//!   give functions their names in the library.
//! - The caller never gets the address of an object, only a number in the form
//!   of a pointer, which `object` looks up. An object that was released, or
//!   is of another kind, is therefore refused instead of misused.
//! - Every function runs inside `status::call`, which stops panics. The object
//!   that a panic happened in is refused afterwards.

#![allow(non_camel_case_types, reason = "types have the names that C programs use")]
#![allow(unsafe_code, reason = "exported names; see above for the rest")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(panic = "abort")]
compile_error!("the C interface must be built with `panic = \"unwind\"`, or it cannot stop panics");

mod assembly;
mod callback;
mod design;
mod digital;
mod explain;
mod faults;
mod fit;
mod foreign;
mod line;
mod linear;
mod list;
mod message;
mod mixed;
mod model;
mod netlist;
mod network;
mod noise;
mod object;
mod optimise;
mod options;
mod output;
mod periodic;
mod point;
mod project;
mod report;
mod results;
mod sensitivity;
mod simulation;
mod split;
mod status;
mod sweep;
mod unit;
mod version;
mod watch;

#[cfg(test)]
mod tests;
