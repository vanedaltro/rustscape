//! Messages to the importing tool.

use std::ffi::{CString, c_char, c_void};
use std::sync::atomic::{AtomicBool, Ordering};

use rustscape_fmi::standard::Status;

/// `fmi3LogMessageCallback`.
pub type LogMessage = Option<
    unsafe extern "C" fn(
        environment: *mut c_void,
        status: Status,
        category: *const c_char,
        message: *const c_char,
    ),
>;

/// Where the messages of an instance go. Errors are always sent, because
/// nothing else tells why a function failed. Warnings are sent if the tool
/// wants them.
pub struct Logger {
    environment: *mut c_void,
    function: LogMessage,
    warnings: AtomicBool,
}

// SAFETY: the library never uses the pointer itself. It only returns it to the
// function of the tool, in the thread in which the tool called the library.
unsafe impl Send for Logger {}
// SAFETY: as above.
unsafe impl Sync for Logger {}

impl Logger {
    pub fn new(environment: *mut c_void, function: LogMessage, warnings: bool) -> Self {
        Self { environment, function, warnings: AtomicBool::new(warnings) }
    }

    pub fn choose(&self, warnings: bool) {
        self.warnings.store(warnings, Ordering::Relaxed);
    }

    pub fn send(&self, status: Status, message: &str) {
        let Some(function) = self.function else { return };
        let category = match status {
            Status::Ok | Status::Warning if !self.warnings.load(Ordering::Relaxed) => return,
            Status::Ok | Status::Warning => c"logStatusWarning",
            _ => c"logStatusError",
        };
        let message = CString::new(message.replace('\0', "\u{fffd}")).unwrap_or_default();
        // SAFETY: the tool supplied the function together with its first
        // argument for this purpose. The texts live until it returns.
        unsafe { function(self.environment, status, category.as_ptr(), message.as_ptr()) }
    }
}
