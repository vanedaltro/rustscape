//! What the page calls.
//!
//! The page writes a request to the place that `request` returns, calls
//! `answer`, and reads `length` bytes at `text`. After a request for a column,
//! `length` counts numbers at `numbers`. A place is valid until the next call.
//!
//! A file that texts name comes in the same place, and `file` takes it.
//!
//! No address comes in, so nothing here has to trust one.

#![allow(unsafe_code, reason = "exported names, and nothing else")]

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::Engine;

struct Desk {
    engine: Engine,
    request: Vec<u8>,
    answer: Vec<u8>,
    numbers: Vec<f64>,
}

static DESK: Mutex<Desk> = Mutex::new(Desk {
    engine: Engine::new(),
    request: Vec::new(),
    answer: Vec::new(),
    numbers: Vec::new(),
});

/// Why the engine gave up. It is apart from the rest, which stays locked then.
static PROBLEM: Mutex<String> = Mutex::new(String::new());

fn desk() -> MutexGuard<'static, Desk> {
    DESK.lock().unwrap_or_else(PoisonError::into_inner)
}

fn problem_text() -> MutexGuard<'static, String> {
    PROBLEM.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Prepares the engine. The page calls this once and first.
#[unsafe(no_mangle)]
pub extern "C" fn prepare() {
    std::panic::set_hook(Box::new(|panic| *problem_text() = panic.to_string()));
}

/// Makes room for a request of this many bytes in UTF-8.
#[unsafe(no_mangle)]
pub extern "C" fn request(length: usize) -> *mut u8 {
    let mut desk = desk();
    desk.request = vec![0; length];
    desk.request.as_mut_ptr()
}

/// Works on the request. The result is the length of the answer in bytes.
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> usize {
    let mut desk = desk();
    let request = std::mem::take(&mut desk.request);
    // The old answer makes room first.
    desk.answer = Vec::new();
    desk.answer = desk.engine.answer(&request);
    desk.answer.len()
}

/// Takes the bytes of the request as a file that texts name, such as a STEP
/// file. Its path is in the last `name` bytes. If `kept` is zero, the engine
/// forgets the file with this path. The result is 1 if the path is a text.
#[unsafe(no_mangle)]
pub extern "C" fn file(name: usize, kept: usize) -> usize {
    let mut desk = desk();
    let mut bytes = std::mem::take(&mut desk.request);
    let path = bytes.split_off(bytes.len().saturating_sub(name));
    let Ok(path) = String::from_utf8(path) else { return 0 };
    desk.engine.file(&path, (kept != 0).then_some(bytes));
    1
}

/// Where the answer is.
#[unsafe(no_mangle)]
pub extern "C" fn text() -> *const u8 {
    desk().answer.as_ptr()
}

/// Copies a column of the results in its declared unit; column 0 has the times.
/// The result is the count of numbers, which is zero if there is no such column.
#[unsafe(no_mangle)]
pub extern "C" fn column(index: usize) -> usize {
    let mut desk = desk();
    desk.numbers = Vec::new();
    desk.numbers = desk.engine.column(index).unwrap_or_default();
    desk.numbers.len()
}

/// Copies the values of a column from a row on, as far as they can be shown while
/// the run goes on. The result is the count of numbers.
#[unsafe(no_mangle)]
pub extern "C" fn tail(index: usize, from: usize) -> usize {
    let mut desk = desk();
    desk.numbers = desk.engine.tail(index, from).unwrap_or_default();
    desk.numbers.len()
}

/// Where the numbers of the column are.
#[unsafe(no_mangle)]
pub extern "C" fn numbers() -> *const f64 {
    desk().numbers.as_ptr()
}

/// The length in bytes of what the engine said when it gave up. It can be called
/// after that, as can `problem`.
#[unsafe(no_mangle)]
pub extern "C" fn problem_length() -> usize {
    problem_text().len()
}

/// Where that text is.
#[unsafe(no_mangle)]
pub extern "C" fn problem() -> *const u8 {
    problem_text().as_ptr()
}
