//! Ending other programs early.

use std::process::{Child, Command, Stdio};

/// Ends a program and those that it started.
///
/// The `git` of Windows is often a small program that starts the real one. If only
/// the small one ended, the other would go on for hours, and keep open what
/// it writes to, so that nobody who reads that ever comes to an end.
pub fn stop(child: &mut Child) {
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}
