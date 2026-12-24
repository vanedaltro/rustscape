//! Messages of a unit.

#![allow(unsafe_code, reason = "functions that a unit calls")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Mutex, PoisonError};

/// Messages that are kept, and characters of each.
const MOST: usize = 10;
const LENGTH: usize = 1000;

/// The last messages of one instance. The unit gets its address, so it must not
/// move.
#[derive(Debug, Default)]
pub struct Log(Mutex<VecDeque<String>>);

impl Log {
    fn add(&self, message: &str) {
        let clean = message.trim().chars().map(|c| if c.is_control() { ' ' } else { c });
        let text: String = clean.take(LENGTH).collect();
        if text.is_empty() {
            return;
        }
        let mut list = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if list.back() != Some(&text) {
            list.push_back(text);
        }
        if list.len() > MOST {
            list.pop_front();
        }
    }

    /// The messages since the last time.
    pub fn take(&self) -> Vec<String> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).drain(..).collect()
    }

    /// What a unit gets as its environment.
    pub fn address(&self) -> *mut c_void {
        std::ptr::from_ref(self).cast_mut().cast()
    }
}

/// Keeps a message, at most a limited number of characters of it.
///
/// # Safety
///
/// `message` must be null or a text that ends with a zero, and `environment`
/// null or the address of a log that exists.
unsafe fn note(environment: *mut c_void, status: c_int, message: *const c_char) {
    if message.is_null() || environment.is_null() || status < 1 {
        return;
    }
    // SAFETY: the caller says that both are valid. A log is only used through
    // shared references.
    let (log, text) = unsafe { (&*environment.cast::<Log>(), CStr::from_ptr(message)) };
    let bytes = text.to_bytes();
    log.add(&String::from_utf8_lossy(&bytes[..bytes.len().min(4 * LENGTH)]));
}

/// `fmi2CallbackLogger`.
///
/// The standard declares further arguments of any number, which belong to the
/// message as in `printf`. Rust can define such functions only since a version
/// that is newer than the oldest one that this library supports. All platforms
/// that it supports pass the first arguments in the same way for both kinds of
/// functions, and the others stay unread, so the message is shown as it was
/// written, with its placeholders.
pub unsafe extern "C" fn two(
    environment: *mut c_void,
    _instance: *const c_char,
    status: c_int,
    _category: *const c_char,
    message: *const c_char,
) {
    // SAFETY: the unit got the address of its log as the environment, and the
    // standard makes the message a text.
    unsafe { note(environment, status, message) }
}

/// `fmi3LogMessageCallback`.
pub unsafe extern "C" fn three(
    environment: *mut c_void,
    status: c_int,
    _category: *const c_char,
    message: *const c_char,
) {
    // SAFETY: as above.
    unsafe { note(environment, status, message) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_short_and_few() {
        let log = Log::default();
        let send = |status, text: &CStr| {
            // SAFETY: both live longer than the call.
            unsafe { three(log.address(), status, std::ptr::null(), text.as_ptr()) }
        };
        send(3, c"wrong\nvalue");
        // Good news is not kept, and repeated messages only once.
        send(0, c"fine");
        send(3, c"wrong\nvalue");
        // SAFETY: null is allowed.
        unsafe { three(std::ptr::null_mut(), 3, std::ptr::null(), c"x".as_ptr()) };
        // SAFETY: as above.
        unsafe { three(log.address(), 3, std::ptr::null(), std::ptr::null()) };
        assert_eq!(log.take(), ["wrong value"]);
        let endless = std::ffi::CString::new("x".repeat(100_000)).unwrap();
        for number in 0..50 {
            log.add(&format!("message {number}"));
        }
        send(1, &endless);
        let kept = log.take();
        assert_eq!(kept.len(), MOST);
        assert_eq!(kept.last().unwrap().len(), LENGTH);
        assert_eq!(log.take(), Vec::<String>::new());
    }
}
