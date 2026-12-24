//! Objects that one caller at a time can use.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, PoisonError, TryLockError};

/// Why an object cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Somebody else uses it at this moment.
    Busy,
    /// An earlier use panicked.
    Broken,
    /// This use panicked.
    Panicked,
}

/// Something that refuses a second use instead of waiting, because the second
/// can be a function that the first one called. After a panic nobody can use it
/// any more.
#[derive(Debug)]
pub struct Exclusive<T>(Mutex<Option<T>>);

impl<T> Exclusive<T> {
    /// Protects a value.
    pub fn new(value: T) -> Self {
        Self(Mutex::new(Some(value)))
    }

    /// Uses the value.
    pub fn with<R>(&self, work: impl FnOnce(&mut T) -> R) -> Result<R, Refusal> {
        let mut own = match self.0.try_lock() {
            Ok(own) => own,
            Err(TryLockError::WouldBlock) => return Err(Refusal::Busy),
            Err(TryLockError::Poisoned(own)) => PoisonError::into_inner(own),
        };
        let value = own.as_mut().ok_or(Refusal::Broken)?;
        catch_unwind(AssertUnwindSafe(|| work(value))).map_err(|_| {
            // Destroying what is left may panic as well.
            let left = own.take();
            let _ = catch_unwind(AssertUnwindSafe(|| drop(left)));
            Refusal::Panicked
        })
    }

    /// Takes the value away for good.
    #[allow(dead_code, reason = "a test includes this file without its other users")]
    pub fn take(&self) -> Option<T> {
        self.0.try_lock().ok()?.take()
    }
}
