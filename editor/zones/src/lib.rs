//! The time zones of the world for `jiff`, which needs them where the system has
//! none.
//!
//! On the desktop this is the same as the crate that it replaces. In a browser
//! it is empty: no part of the editor shows a time in the zone of a place, the
//! page itself writes the times of kept models, and everybody who opens the
//! editor would have to load 0.1 MB for nothing.

#![no_std]

#[cfg(not(target_family = "wasm"))]
pub extern crate jiff_tzdb;

/// No time zones, with the functions that `jiff` calls.
#[cfg(target_family = "wasm")]
pub mod jiff_tzdb {
    /// The version of the data, of which there is none.
    pub static VERSION: Option<&str> = None;

    /// The data of a time zone, which nobody has here.
    #[must_use]
    pub const fn get(_name: &str) -> Option<(&'static str, &'static [u8])> {
        None
    }

    /// The names of all time zones: none.
    #[must_use]
    pub const fn available() -> core::iter::Empty<&'static str> {
        core::iter::empty()
    }
}
