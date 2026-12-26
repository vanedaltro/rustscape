//! Loads the library of a unit.

#![allow(unsafe_code, reason = "loading a library and its functions")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

#[cfg(any(unix, windows))]
use libloading::Library;

#[cfg(not(any(unix, windows)))]
use super::absent::Library;

/// The library of a unit in this process.
#[derive(Debug)]
pub struct Loaded {
    library: Library,
    /// Whether an instance exists, for units that can have only one.
    taken: AtomicBool,
}

/// The only instance of a unit that cannot have several.
#[derive(Debug)]
pub struct Only(Arc<Loaded>);

impl Drop for Only {
    fn drop(&mut self) {
        self.0.taken.store(false, Ordering::Release);
    }
}

impl Loaded {
    /// Loads a library. Its code runs from now on.
    pub fn new(path: &Path) -> Result<Self, String> {
        // SAFETY: loading runs code of the library, whose behaviour nobody can
        // check. The user asked for this by naming the file of the unit.
        let library = unsafe { open(path) };
        let library = library.map_err(|problem| {
            // What the system says, such as that it was made for another processor.
            let inner = std::error::Error::source(&problem);
            let reason = inner.map_or_else(|| problem.to_string(), ToString::to_string);
            format!("its library cannot be loaded: {reason}")
        })?;
        Ok(Self { library, taken: AtomicBool::new(false) })
    }

    /// Takes the only instance that there can be.
    pub fn take(self: &Arc<Self>) -> Result<Only, String> {
        if self.taken.swap(true, Ordering::AcqRel) {
            return Err("the unit can have only one instance in a program; run each in a process \
                 of its own"
                .to_owned());
        }
        Ok(Only(Arc::clone(self)))
    }

    /// Finds a function.
    ///
    /// # Safety
    ///
    /// `T` must be the type of a pointer to the function that the standard
    /// declares under this name, and may only be called while the library is
    /// loaded.
    pub unsafe fn function<T: Copy>(&self, name: &str) -> Result<T, String> {
        // SAFETY: the caller chose the type that belongs to the name.
        let found = unsafe { self.library.get::<T>(name.as_bytes()) };
        found.map(|symbol| *symbol).map_err(|_| format!("its library has no function `{name}`"))
    }
}

/// Loads a library, also if it needs others in its directory.
#[cfg(windows)]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library as Own};
    // SAFETY: as for the caller.
    unsafe { Own::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map(Library::from)
}

#[cfg(not(windows))]
unsafe fn open(path: &Path) -> Result<Library, libloading::Error> {
    // SAFETY: as for the caller.
    unsafe { Library::new(path) }
}

/// A library that is loaded when it is first needed, and unloaded after its
/// last instance.
#[derive(Debug, Default)]
pub struct Shared(Mutex<Weak<Loaded>>);

impl Shared {
    pub fn load(&self, path: &Path) -> Result<Arc<Loaded>, String> {
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(loaded) = known.upgrade() {
            return Ok(loaded);
        }
        let loaded = Arc::new(Loaded::new(path)?);
        *known = Arc::downgrade(&loaded);
        Ok(loaded)
    }
}
