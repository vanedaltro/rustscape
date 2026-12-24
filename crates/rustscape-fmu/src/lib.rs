//! The runtime library inside exported FMI units: the C functions of FMI 3.0
//! around [`rustscape_fmi::Instance`].
//!
//! The library is the same for every model. It reads the equations from the
//! resources of the unit when that is instantiated. `rustscape_fmi::export`
//! copies it into units, so exporting a model needs no compiler.
//!
//! # How it stays safe
//!
//! - `foreign` alone reads and writes memory of the caller, and `callback`
//!   alone calls the function of the caller for messages. Other `unsafe`
//!   attributes only give functions the names of the standard.
//! - The caller never gets the address of an instance or a saved state, only a
//!   number in the form of a pointer, which `table` looks up. One that was
//!   freed is refused instead of misused.
//! - Every function stops panics. The instance that a panic happened in answers
//!   `fmi3Fatal` afterwards, and can only be freed.

#![allow(non_snake_case, reason = "functions have the names of the standard")]
#![allow(unsafe_code, reason = "exported names; see above for the rest")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

#[cfg(panic = "abort")]
compile_error!("the library must be built with `panic = \"unwind\"`, or it cannot stop panics");

mod callback;
mod exchange;
mod foreign;
mod life;
mod refused;
mod simulation;
mod state;
mod table;
#[cfg(test)]
mod tests;
mod values;

/// Tells `rustscape_fmi::export` what this library is.
#[unsafe(no_mangle)]
pub static RUSTSCAPE_FMU_FORMAT: &str = rustscape_fmi::RUNTIME_MARK;
