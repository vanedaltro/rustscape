//! Interrupting work from the thread that does it.
//!
//! Some programs can only find out on the working thread that they should stop:
//! Python notices Ctrl-C there. [`interruptible`] asks them between the steps
//! of every run, also of those that analyses make.

use std::cell::RefCell;
use std::rc::Rc;

use rustscape_ir::{Diagnostic, HostError};

use crate::simulator::Outcome;

/// Asks whether to go on.
type Check = Rc<dyn Fn() -> Result<(), HostError>>;

#[derive(Clone)]
struct Asked {
    check: Check,
    /// The answer that ended the work.
    refusal: Option<HostError>,
}

thread_local! {
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

/// Puts back what was there before, also after a panic.
struct Restore(Option<Asked>);

impl Drop for Restore {
    fn drop(&mut self) {
        let before = self.0.take();
        ASKED.with(|asked| asked.replace(before));
    }
}

/// Does some work and calls `check` on this thread before each start and step
/// of a run in it. An error stops the run with the code `interrupted` and this
/// error as its cause, as well as everything that waits for the run.
///
/// The function is called often, so it should answer at once most of the time.
/// After an error it is not called again. A run that was stopped is at its last
/// good step and can go on.
pub fn interruptible<T>(
    check: impl Fn() -> Result<(), HostError> + 'static,
    work: impl FnOnce() -> T,
) -> T {
    let asked = Asked { check: Rc::new(check), refusal: None };
    let _restore = Restore(ASKED.with(|own| own.replace(Some(asked))));
    work()
}

/// Whether the work on this thread should end. Loops around several runs ask
/// this, so that they do not begin another one.
#[must_use]
pub fn is_interrupted() -> bool {
    refusal().is_some()
}

/// Whether the work on this thread can be interrupted at all.
#[must_use]
pub fn is_interruptible() -> bool {
    ASKED.with(|asked| asked.borrow().is_some())
}

fn refusal() -> Option<HostError> {
    // The function may begin runs of its own, so nothing stays borrowed.
    let Asked { check, refusal } = ASKED.with(|asked| asked.borrow().clone())?;
    if refusal.is_some() {
        return refusal;
    }
    let error = check().err()?;
    ASKED.with(|asked| {
        if let Some(asked) = asked.borrow_mut().as_mut() {
            asked.refusal = Some(error.clone());
        }
    });
    Some(error)
}

/// Fails if the work should end.
pub(crate) fn poll(time: f64) -> Outcome<()> {
    let Some(error) = refusal() else { return Ok(()) };
    let text = format!("interrupted at {time} s: {}", error.message());
    Err(vec![Diagnostic::error("interrupted", text).caused_by(error, time)])
}
