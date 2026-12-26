//! What the engine says, as JSON.

use rustscape::results::EnergyReport;
use rustscape::session::{Channel, Error, readable, severity};
use rustscape::{Diagnostic, Origin};
use serde_json::{Value, json};

/// Messages of the compiler or the solver, with their places.
pub fn messages<'m>(list: impl IntoIterator<Item = &'m Diagnostic>) -> Value {
    list.into_iter().map(message).collect()
}

fn message(own: &Diagnostic) -> Value {
    let place = |(origin, label): &(Origin, String)| match origin {
        Origin::Source { file, line, column } => {
            Some(json!({"file": &**file, "line": line, "column": column, "text": label}))
        }
        Origin::Generated { .. } => None,
    };
    json!({
        "severity": severity(own),
        "code": own.code,
        "text": own.message,
        "help": own.help,
        "places": own.labels.iter().filter_map(place).collect::<Vec<_>>(),
        "full": readable(own)
    })
}

/// An answer that says why something failed.
pub fn failed(error: &Error) -> Value {
    json!({"ok": false, "messages": messages(error.messages()), "time": error.time()})
}

/// An answer to a request that the page should not have made.
pub fn refused(text: &str) -> Value {
    failed(&Diagnostic::error("invalid-request", text).into())
}

/// The recorded variables with their last values. A number that is not finite
/// has no form in JSON and becomes nothing.
pub fn columns(columns: &[Channel], last: impl Fn(&Channel) -> Option<f64>) -> Value {
    let column = |own: &Channel| json!({"name": own.name, "unit": own.unit, "last": last(own)});
    columns.iter().map(column).collect()
}

/// The accounts in joules, with their sum as the last one.
pub fn energy(report: &EnergyReport) -> Value {
    let accounts = report.accounts.iter().cloned().chain([report.total()]);
    let account = |own: rustscape::results::EnergyAccount| {
        json!({
            "name": own.component,
            "supplied": own.supplied,
            "stored": own.stored,
            "dissipated": own.dissipated,
            "unresolved": own.unresolved,
            "heat": own.thermal.then_some(own.heat)
        })
    };
    json!({
        "accounts": accounts.map(account).collect::<Vec<_>>(),
        "left_out": report.left_out.iter().map(ToString::to_string).collect::<Vec<_>>()
    })
}
