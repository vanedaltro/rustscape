//! The only code that loads a library and calls it.
//!
//! # How it stays safe
//!
//! Nobody can check what native code does. Whoever names a library trusts it,
//! as the documentation of this crate says. What this module can guarantee is
//! its own side:
//!
//! - All that a library says about itself is read once, when it is loaded, and
//!   copied into structures of our own. Counts and sizes have limits, pointers
//!   must be aligned and not null, texts must end, and every offset must lie
//!   within the memory of an instance or a model. What fails is an error.
//! - Memory that the library writes to belongs to an [`instance::Instance`]
//!   alone. It is only accessed through raw pointers, zeroed at first, aligned
//!   to 16 bytes and followed by a zone that is checked after the setup.
//! - A pointer that the library returns for a parameter or a result is used only
//!   if it lies within this memory.
//! - An instance holds the library, which stays loaded as long as any exists.
//! - An instance is used by one thread at a time. Functions of the library may
//!   run in several threads for different instances, as in other simulators.
//!
//! Each block with `unsafe` says on which of these it relies.

#[cfg(not(any(unix, windows)))]
mod absent;
pub mod callback;
pub mod instance;
pub mod library;
mod memory;
mod raw;

pub use raw::{FATAL, FINISH, NOISE, RESULTS, STOP};

/// Everything that the equations need.
pub const VALUES: u32 = raw::RESIDUALS | raw::SLOPES;
/// An operating point.
pub const STATIC: u32 = raw::FOR_DC | raw::FOR_STATIC;
/// The model calls our functions for limits.
pub const WITH_LIMITS: u32 = raw::LIMIT;

/// The names of analyses in the language of the models, and their flags.
pub const ANALYSES: [(&str, u32); 6] = [
    ("dc", raw::FOR_DC),
    ("ac", raw::FOR_AC),
    ("noise", raw::FOR_NOISE),
    ("tran", raw::FOR_TRANSIENT),
    ("ic", raw::FOR_START),
    ("static", raw::FOR_STATIC),
];
