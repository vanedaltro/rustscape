//! Errors.
//!
//! Every function that can fail returns a status. If it is not
//! `RUSTSCAPE_STATUS_OK`, `rustscape_last_error` gives the details in the same
//! thread. `docs/bindings.md` describes the fields and the codes.

use std::cell::RefCell;
use std::ffi::{CString, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;

use rustscape::Diagnostic;
use rustscape::session::{Error, Outcome};

use crate::callback::Raised;
use crate::foreign::{Give, In, Made, RecordOut, Text};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;

/// How a function ended.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_status {
    /// It did what it should.
    Ok = 0,
    /// Something is wrong with a model, an option or a run. The code of the
    /// error says what.
    Error = 1,
    /// The program used the interface in a wrong way: a null pointer, an object
    /// that was released or is in use, a wrong size, a text that is not UTF-8.
    InvalidArgument = 2,
    /// A mistake in rustscape itself. The object that it happened in can only
    /// be released; all others can still be used.
    Internal = 3,
}

const INVALID: &str = "invalid-argument";
const INTERNAL: &str = "internal";

/// An error of the program that uses this interface.
pub fn invalid(text: impl Into<String>) -> Error {
    Diagnostic::error(INVALID, text).into()
}

fn status(error: &Error) -> rustscape_status {
    match error.code() {
        INVALID => rustscape_status::InvalidArgument,
        INTERNAL => rustscape_status::Internal,
        _ => rustscape_status::Error,
    }
}

/// A text for C. Zero bytes inside, which C cannot represent, are replaced.
pub fn c_text(text: &str) -> CString {
    CString::new(text).or_else(|_| CString::new(text.replace('\0', "\u{fffd}"))).unwrap_or_default()
}

/// An error with its texts for C.
#[derive(Debug)]
pub struct Problem {
    error: Error,
    code: CString,
    message: CString,
    text: CString,
    file: Option<CString>,
    help: Option<CString>,
    original: Option<Arc<Raised>>,
}

impl From<Error> for Problem {
    fn from(error: Error) -> Self {
        Self {
            code: c_text(error.code()),
            message: c_text(error.message()),
            text: c_text(&error.to_string()),
            file: error.file().map(c_text),
            help: error.help().map(c_text),
            original: error.original(),
            error,
        }
    }
}

thread_local! {
    static LAST: RefCell<Option<Arc<Problem>>> = const { RefCell::new(None) };
}

fn remember(problem: Option<Arc<Problem>>) {
    // Forgetting the old one can call a function of the program, which can fail
    // and leave an error too. The new one must be the last.
    drop(LAST.try_with(RefCell::take));
    drop(LAST.try_with(|last| last.replace(problem)));
}

/// Runs the body of an exported function: an error becomes the last one of this
/// thread, and a panic becomes an error.
pub fn call(body: impl FnOnce() -> Outcome<()>) -> rustscape_status {
    let error = match catch_unwind(AssertUnwindSafe(body)) {
        Ok(Ok(())) => return rustscape_status::Ok,
        Ok(Err(error)) => error,
        Err(payload) => {
            let text = payload.downcast_ref::<String>().map(String::as_str);
            let text = text.or_else(|| payload.downcast_ref::<&str>().copied());
            let text = format!("internal error: {}", text.unwrap_or("unknown"));
            // Dropping an unknown payload could panic again.
            std::mem::forget(payload);
            Diagnostic::error(INTERNAL, text).help("please report this").into()
        }
    };
    let status = status(&error);
    // Nothing of this can panic, but C programs should not depend on that.
    let kept = catch_unwind(AssertUnwindSafe(|| remember(Some(Arc::new(error.into())))));
    if kept.is_err() { rustscape_status::Internal } else { status }
}

/// An error. Its owner can keep it as long as necessary and give it to other
/// threads.
pub struct rustscape_error {
    _private: [u8; 0],
}

impl Opaque for rustscape_error {
    type Value = Arc<Problem>;
    const NAME: &'static str = "error";
}

/// The parts of an error. Set `size` before asking for them. The texts belong to
/// the error.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_error_info {
    /// The size of this struct.
    pub size: usize,
    /// The kind of problem, such as `unit-mismatch`. Programs should look at
    /// this.
    pub code: Text,
    /// What is wrong, in one sentence.
    pub message: Text,
    /// All messages with their source lines, as the command line shows them.
    pub text: Text,
    /// The file that the error is about, or null.
    pub file: Text,
    /// The line in the file from one, or 0.
    pub line: u32,
    /// The column in characters from one, or 0.
    pub column: u32,
    /// Advice, or null.
    pub help: Text,
    /// The time in seconds for errors in a run, otherwise NaN. For a function of
    /// the program, it is the time that the function was asked for.
    pub time: f64,
    /// 1 if a function of the program failed, otherwise 0.
    pub has_original: i32,
    /// What this function returned.
    pub original_status: i32,
    /// What it passed to `rustscape_callback_error`, or null. It belongs to the
    /// error.
    pub original: *mut c_void,
}

/// Gives the last error of this thread as an object, or a null pointer if
/// there was none. Functions that succeed do not change it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_last_error(error: Made<rustscape_error>) -> rustscape_status {
    call(|| {
        error.clear("error")?;
        if let Ok(Some(last)) = LAST.try_with(|last| last.borrow().clone()) {
            error.put(last);
        }
        Ok(())
    })
}

/// The text of the last error of this thread, or an empty text. It is valid
/// until another function fails in this thread or the error is forgotten.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_last_error_text() -> Text {
    let text = LAST.try_with(|last| last.borrow().as_ref().map(|own| Text::of(&own.text)));
    text.ok().flatten().unwrap_or_else(|| Text::of(c""))
}

/// Forgets the last error of this thread, and what a function of the program
/// attached to it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_clear_last_error() {
    // The result of forgetting is always a success.
    let _ = call(|| {
        remember(None);
        Ok(())
    });
}

/// Gives the parts of an error.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_error_get(
    error: In<rustscape_error>,
    info: RecordOut<rustscape_error_info>,
) -> rustscape_status {
    call(|| {
        let own = error.get()?;
        let original = own.original.as_ref();
        let parts = rustscape_error_info {
            size: 0,
            code: Text::of(&own.code),
            message: Text::of(&own.message),
            text: Text::of(&own.text),
            file: Text::of_optional(own.file.as_ref()),
            line: own.error.line().unwrap_or(0),
            column: own.error.column().unwrap_or(0),
            help: Text::of_optional(own.help.as_ref()),
            time: own.error.time().unwrap_or(f64::NAN),
            has_original: i32::from(original.is_some()),
            original_status: original.map_or(0, |own| own.status),
            original: original.map_or(ptr::null_mut(), |own| own.value()),
        };
        info.put(&parts, "info")
    })
}

/// Gives all messages of an error, and the warnings that came with them.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_error_messages(
    error: In<rustscape_error>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(error.get()?.error.messages()));
        Ok(())
    })
}

/// Releases an error.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_error_release(error: Give<rustscape_error>) -> rustscape_status {
    call(|| error.release())
}

/// The text of the last error of this thread, for tests.
#[cfg(test)]
pub fn last_text() -> String {
    LAST.with(|last| last.borrow().as_ref().map_or_else(String::new, |own| own.error.to_string()))
}
