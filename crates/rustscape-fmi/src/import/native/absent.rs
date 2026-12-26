//! What stands for a library on a platform that loads none, such as a browser.

#![allow(unsafe_code, reason = "the same functions as where libraries exist")]

use std::convert::Infallible;
use std::path::Path;

use libloading::Error;

/// A library that was loaded, of which there is never one.
#[derive(Debug)]
pub struct Library(Infallible);

impl Library {
    /// Always fails.
    ///
    /// # Safety
    ///
    /// No code runs, so there is nothing to observe.
    pub unsafe fn new(_: &Path) -> Result<Self, Error> {
        Err(Error::DlOpenUnknown)
    }

    /// # Safety
    ///
    /// Nobody can call this.
    pub unsafe fn get<T>(&self, _: &[u8]) -> Result<Box<T>, Error> {
        match self.0 {}
    }
}
