//! Messages for people and for programs.

use std::io::{ErrorKind, Write};

use rustscape::{Diagnostic, Origin, Severity};
use serde_json::{Value, json};

use crate::{Outcome, refuse};

/// Writes to standard output. It is no mistake if nobody reads on, as with
/// `| head`.
pub fn print(text: &str) -> Outcome<()> {
    let mut output = std::io::stdout().lock();
    match output.write_all(text.as_bytes()).and_then(|()| output.flush()) {
        Err(problem) if problem.kind() != ErrorKind::BrokenPipe => {
            refuse(format!("cannot write to standard output: {problem}"))
        }
        _ => Ok(()),
    }
}

/// Writes a line to standard error, if anybody listens.
pub fn complain(text: &str) {
    let _ = writeln!(std::io::stderr().lock(), "{text}");
}

pub fn severity(message: &Diagnostic) -> &'static str {
    match message.severity {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Note => "note",
    }
}

/// A message with its code, places and source line.
pub fn readable(message: &Diagnostic) -> String {
    let text = message.to_string();
    let name = severity(message);
    match (&message.code, text.strip_prefix(name)) {
        (Some(code), Some(rest)) => format!("{name}[{code}]{rest}"),
        _ => text,
    }
}

/// A message as described in `docs/command-line.md`.
pub fn machine_readable(message: &Diagnostic) -> Value {
    let labels: Vec<Value> = message
        .labels
        .iter()
        .map(|(origin, text)| match origin {
            Origin::Source { file, line, column } => {
                json!({ "file": &**file, "line": line, "column": column, "text": text })
            }
            Origin::Generated { .. } => {
                let text = format!("{origin}: {text}");
                json!({ "file": null, "line": null, "column": null, "text": text })
            }
        })
        .collect();
    json!({
        "severity": severity(message),
        "code": message.code.as_deref(),
        "message": message.message,
        "labels": labels,
        "excerpt": message.excerpt.as_deref(),
        "help": message.help.as_deref(),
    })
}

pub fn is_error(message: &Diagnostic) -> bool {
    message.severity == Severity::Error
}
