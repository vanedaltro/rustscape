//! Functions that a library calls: one for messages, and those that limit how
//! far a voltage moves in one iteration.
//!
//! A library gets no pointer to anything of ours that these functions would
//! use. They write into a list of the present thread, and only while
//! [`listen`] waits for a call to return.

#![allow(unsafe_code, reason = "functions that a library calls")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::cell::RefCell;
use std::ffi::{c_char, c_void};

use rustscape_ir::Level;

use super::raw;

/// Messages of one call that are kept, and bytes of each.
const MOST: usize = 100;
const LONGEST: usize = 4000;

/// Something that a model writes.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub level: Level,
    pub text: String,
}

/// A voltage that a model wants to be limited.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limited {
    /// The proposed voltage, the thermal and the critical one.
    Junction(f64, f64, f64),
    /// The proposed voltage and the threshold.
    Gate(f64, f64),
    /// Between drain and source, or by a tolerance: the solver needs no help.
    Other,
}

/// What a library said during one call.
#[derive(Debug, Default)]
pub struct Heard {
    pub messages: Vec<Message>,
    pub limited: Vec<Limited>,
}

thread_local! {
    static HEARD: RefCell<Option<Heard>> = const { RefCell::new(None) };
}

/// Calls something and collects what the library says meanwhile.
pub fn listen<T>(call: impl FnOnce() -> T) -> (T, Heard) {
    let before = HEARD.replace(Some(Heard::default()));
    let result = call();
    (result, HEARD.replace(before).unwrap_or_default())
}

fn hear(add: impl FnOnce(&mut Heard)) {
    // Nobody may listen, as in a thread that the library started, and a thread
    // may be about to end.
    let _ = HEARD.try_with(|heard| {
        if let Ok(mut heard) = heard.try_borrow_mut()
            && let Some(heard) = heard.as_mut()
        {
            add(heard);
        }
    });
}

/// Reads a text that ends with a zero, or the first bytes of a longer one.
///
/// # Safety
///
/// `text` must be null or point to bytes that can be read up to a zero.
pub unsafe fn text(text: *const c_char, longest: usize) -> Option<Vec<u8>> {
    if text.is_null() {
        return None;
    }
    let mut bytes = Vec::new();
    while bytes.len() < longest {
        // SAFETY: no zero came before this byte, so it can be read.
        let byte = unsafe { text.cast::<u8>().add(bytes.len()).read() };
        if byte == 0 {
            break;
        }
        bytes.push(byte);
    }
    Some(bytes)
}

/// Gets the messages of a library.
pub unsafe extern "C" fn log(_handle: *mut c_void, message: *mut c_char, level: u32) {
    // SAFETY: the interface makes the message a text.
    let Some(bytes) = (unsafe { text(message, LONGEST) }) else { return };
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if level & raw::UNWRITTEN != 0 {
        text = format!("a message could not be written: {text}");
    }
    let level = match level & raw::LEVEL {
        2 => Level::Info,
        3 => Level::Warning,
        4 | 5 => Level::Error,
        // 0 and 1 are `$debug` and `$display`.
        _ => Level::Output,
    };
    if level != Level::Output {
        text.truncate(text.trim_end().len());
    }
    hear(|heard| {
        if heard.messages.len() < MOST {
            heard.messages.push(Message { level, text });
        }
    });
}

/// The solver limits its steps itself, so nothing is limited here: the functions
/// only notice what a model asks for.
unsafe extern "C" fn junction(
    _start: u8,
    _changed: *mut u8,
    new: f64,
    _old: f64,
    thermal: f64,
    critical: f64,
) -> f64 {
    hear(|heard| heard.limited.push(Limited::Junction(new, thermal, critical)));
    new
}

unsafe extern "C" fn gate(
    _start: u8,
    _changed: *mut u8,
    new: f64,
    _old: f64,
    threshold: f64,
) -> f64 {
    hear(|heard| heard.limited.push(Limited::Gate(new, threshold)));
    new
}

unsafe extern "C" fn drain(_start: u8, _changed: *mut u8, new: f64, _old: f64) -> f64 {
    hear(|heard| heard.limited.push(Limited::Other));
    new
}

unsafe extern "C" fn logarithmic(
    _start: u8,
    _changed: *mut u8,
    new: f64,
    _old: f64,
    _tolerance: f64,
) -> f64 {
    hear(|heard| heard.limited.push(Limited::Other));
    new
}

/// The function for a limiter with a number of further arguments.
pub fn limiter(name: &str, count: u32) -> Option<*const c_void> {
    Some(match (name, count) {
        ("pnjlim", 2) => junction as *const c_void,
        ("fetlim", 1) => gate as *const c_void,
        ("limvds", 0) => drain as *const c_void,
        ("limitlog", 1) => logarithmic as *const c_void,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(text: &std::ffi::CStr, level: u32) {
        // SAFETY: the text lives longer than the call, which does not change it.
        unsafe { log(std::ptr::null_mut(), text.as_ptr().cast_mut(), level) }
    }

    #[test]
    fn collects_messages_of_a_call() {
        send(c"nobody listens", 1);
        let ((), heard) = listen(|| {
            send(c"I = 1\n", 1);
            send(c"careful\n", 3);
            send(c"%q", 20);
            // SAFETY: null is allowed.
            unsafe { log(std::ptr::null_mut(), std::ptr::null_mut(), 1) };
        });
        let found: Vec<_> = heard.messages.iter().map(|m| (m.level, m.text.as_str())).collect();
        let expected = [
            (Level::Output, "I = 1\n"),
            (Level::Warning, "careful"),
            (Level::Error, "a message could not be written: %q"),
        ];
        assert_eq!(found, expected);
        let endless = std::ffi::CString::new("x".repeat(100_000)).unwrap();
        let ((), heard) = listen(|| (0..1000).for_each(|_| send(&endless, 1)));
        assert_eq!(heard.messages.len(), MOST);
        assert_eq!(heard.messages[0].text.len(), LONGEST);
    }

    #[test]
    fn knows_limiters_by_name_and_arguments() {
        for (name, count) in [("pnjlim", 2), ("fetlim", 1), ("limvds", 0), ("limitlog", 1)] {
            assert!(limiter(name, count).is_some());
            assert!(limiter(name, count + 1).is_none());
        }
        assert!(limiter("mylim", 0).is_none());
    }
}
