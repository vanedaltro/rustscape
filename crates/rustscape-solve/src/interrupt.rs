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

struct Asked {
    check: Check,
    /// The answer that ended the work.
    refusal: RefCell<Option<HostError>>,
    /// Who is asked about the work around this one.
    outer: Option<Rc<Asked>>,
}

impl Asked {
    fn refusal(&self) -> Option<HostError> {
        // The function may begin runs of its own, so nothing stays borrowed.
        let known = self.refusal.borrow().clone();
        if known.is_some() {
            return known;
        }
        let ask = || (self.check)().err();
        let error = ask().or_else(|| self.outer.as_ref()?.refusal())?;
        self.refusal.replace(Some(error.clone()));
        Some(error)
    }
}

thread_local! {
    static ASKED: RefCell<Option<Rc<Asked>>> = const { RefCell::new(None) };
}

/// Puts back what was there before, also after a panic.
struct Restore(Option<Rc<Asked>>);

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
/// Within such work, all functions around it are asked as well, the innermost
/// first.
///
/// The function is called often, so it should answer at once most of the time.
/// After an error it is not called again. A run that was stopped is at its last
/// good step and can go on.
pub fn interruptible<T>(
    check: impl Fn() -> Result<(), HostError> + 'static,
    work: impl FnOnce() -> T,
) -> T {
    let outer = ASKED.with(|asked| asked.borrow().clone());
    let asked = Rc::new(Asked { check: Rc::new(check), refusal: RefCell::default(), outer });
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
    ASKED.with(|asked| asked.borrow().clone())?.refusal()
}

/// Fails if the work on this thread should end. The time of the run becomes
/// part of the error. Every step of a [`Simulator`](crate::Simulator) begins
/// with this; other engines do the same.
///
/// # Errors
///
/// Has the code `interrupted` and the error of the function that was asked.
pub fn poll(time: f64) -> Outcome<()> {
    let Some(error) = refusal() else { return Ok(()) };
    let text = format!("interrupted at {time} s: {}", error.message());
    Err(vec![Diagnostic::error("interrupted", text).caused_by(error, time)])
}
