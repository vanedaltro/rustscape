//! Stands for the reader of archives in a browser, which has no files.

use std::convert::Infallible;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;

/// Limits for an archive, which mean nothing here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Limits {
    /// Files and directories in the archive.
    pub entries: usize,
    /// Bytes of the description after decompression.
    pub description: u64,
    /// Bytes of everything else that is needed, after decompression.
    pub contents: u64,
}

/// An opened archive, of which there is never one.
pub struct Archive(Infallible);

/// A directory with the files of one, of which there is never one either.
#[derive(Debug)]
pub struct Directory(Infallible);

pub fn random() -> u64 {
    RandomState::new().build_hasher().finish()
}

impl Directory {
    pub fn path(&self) -> &Path {
        match self.0 {}
    }
}

impl Archive {
    pub fn open(_: &Path, _: Limits) -> Result<Self, String> {
        Err("there are no files in a browser".to_owned())
    }

    pub fn description(&mut self) -> Result<String, String> {
        match self.0 {}
    }

    pub fn names(&mut self) -> Result<Vec<String>, String> {
        match self.0 {}
    }

    pub fn extract(&mut self, _: impl Fn(&str) -> bool) -> Result<Directory, String> {
        match self.0 {}
    }
}
