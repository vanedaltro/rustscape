//! Computing without the interpreter lock, and stopping on Ctrl-C.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::time::{Duration, Instant};

use pyo3::prelude::*;
use rustscape::HostError;
use rustscape::session::interruptible;

use crate::error::panicked;

/// How often a run asks Python whether a signal has arrived. Asking takes the
/// interpreter lock, for which other threads may have to wait.
const PAUSE: Duration = Duration::from_millis(50);

/// The exception that must end the work of a thread.
type Slot = Rc<RefCell<Option<PyErr>>>;

thread_local! {
    static SLOT: RefCell<Option<Slot>> = const { RefCell::new(None) };
}

/// Puts back the slot of the work around this one, also after a panic.
struct Restore(Option<Slot>);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = self.0.take();
        SLOT.with(|own| own.replace(before));
    }
}

/// Ends the work of this thread with an exception such as `KeyboardInterrupt`
/// that a function of the program raised.
pub fn end_with(error: PyErr) {
    SLOT.with(|own| {
        if let Some(slot) = own.borrow().as_ref() {
            slot.borrow_mut().get_or_insert(error);
        }
    });
}

/// Python handles signals only on its main thread.
fn is_main_thread(py: Python<'_>) -> PyResult<bool> {
    let threading = py.import("threading")?;
    let (own, main) =
        (threading.call_method0("current_thread")?, threading.call_method0("main_thread")?);
    Ok(own.is(&main))
}

/// The question that runs ask between two steps.
fn signals(slot: Slot) -> impl Fn() -> Result<(), HostError> {
    let (last, matters) = (Cell::new(Instant::now()), Cell::new(None));
    move || {
        let refuse = || Err(HostError::new("the program asked to stop", ()));
        if slot.borrow().is_some() {
            return refuse();
        }
        // Work within this one asks for itself, and must get the exception.
        let is_innermost = SLOT.with(|own| {
            own.borrow().as_ref().is_some_and(|innermost| Rc::ptr_eq(innermost, &slot))
        });
        if !is_innermost || matters.get() == Some(false) || last.get().elapsed() < PAUSE {
            return Ok(());
        }
        let result = Python::attach(|py| {
            if matters.get().is_none() {
                matters.set(Some(is_main_thread(py)?));
            }
            py.check_signals()
        });
        last.set(Instant::now());
        match result {
            Ok(()) => Ok(()),
            Err(error) => {
                slot.borrow_mut().get_or_insert(error);
                refuse()
            }
        }
    }
}

/// Computes something without the interpreter lock. Signals and exceptions that
/// are not errors, such as `KeyboardInterrupt`, end it and come back as they
/// are.
///
/// A panic goes on to the caller, who knows which object it spoils.
pub fn detached<T: Send>(py: Python<'_>, work: impl FnOnce() -> T + Send) -> PyResult<T> {
    let (value, error) = py.detach(|| {
        let slot = Slot::default();
        let _restore = Restore(SLOT.with(|own| own.replace(Some(Rc::clone(&slot)))));
        let value = interruptible(signals(Rc::clone(&slot)), work);
        let error = slot.borrow_mut().take();
        (value, error)
    });
    error.map_or(Ok(value), Err)
}

/// Like [`detached`], for work that changes no object, so that a panic spoils
/// none.
pub fn computed<T: Send>(py: Python<'_>, work: impl FnOnce() -> T + Send) -> PyResult<T> {
    catch_unwind(AssertUnwindSafe(|| detached(py, work))).unwrap_or_else(|_| Err(panicked(py)))
}
