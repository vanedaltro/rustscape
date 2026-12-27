//! What the engine says, as JSON.

use std::ops::Range;

use rustscape::diagram::{
    Block, BlockPort, BlockText, Carrier, Cell, ConnectionEnd, ConnectionText, End, Setting, Sheet,
    Wire,
};
use rustscape::documentation::{Entry, Field, PortKind};
use rustscape::language::syntax::Span;
use rustscape::results::EnergyReport;
use rustscape::session::{Channel, Error, Fault, FaultChange, readable, severity};
use rustscape::{Count, Diagnostic, Origin, Wants, Word};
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

/// The faults of a model with their own parameters.
pub fn faults(list: &[Fault]) -> Value {
    let parameter = |(name, value, text): &(String, String, String)| json!({"name": name, "value": value, "text": text});
    let fault = |own: &Fault| {
        json!({
            "name": own.name,
            "text": own.description,
            "grows": own.grows,
            "parameters": own.parameters.iter().map(parameter).collect::<Vec<_>>()
        })
    };
    list.iter().map(fault).collect()
}

/// When faults began and ended during a run.
pub fn changes(list: &[FaultChange]) -> Value {
    let one = |own: &FaultChange| json!({"fault": own.fault, "time": own.time, "began": own.began});
    list.iter().map(one).collect()
}

/// Messages with their places in the text that an editor shows, in bytes.
pub fn placed(list: &[Diagnostic], place: impl Fn(&Diagnostic) -> Option<Range<usize>>) -> Value {
    let one = |own: &Diagnostic| {
        let mut value = message(own);
        value["span"] = json!(place(own).map(|place| [place.start, place.end]));
        value
    };
    list.iter().map(one).collect()
}

fn field(own: &Field) -> Value {
    json!({
        "name": own.name,
        "text": own.text,
        "value": own.value,
        "kind": own.kind,
        "choices": own.choices
    })
}

/// A component for a palette and a sheet of parameters.
pub fn entry(own: &Entry) -> Value {
    let port = |(kind, own): &(PortKind, Field)| {
        let mut value = field(own);
        value["role"] = json!(match kind {
            PortKind::Node => "node",
            PortKind::Input => "input",
            PortKind::Output => "output",
        });
        value
    };
    json!({
        "name": own.name,
        "title": own.title,
        "description": own.description,
        "area": own.area,
        "mechanism": own.mechanism,
        "ports": own.ports.iter().map(port).collect::<Vec<_>>(),
        "parameters": own.parameters.iter().map(field).collect::<Vec<_>>(),
        "faults": own.faults.iter().map(field).collect::<Vec<_>>()
    })
}

/// The numbers and choices that something in a mechanism can be given. Names of
/// other things and shapes are left to the text.
fn word(own: &Word) -> Value {
    let kind = |wants: &Wants| {
        Some(match wants {
            Wants::Numbers(units, count) => {
                let unit = units.first().copied().unwrap_or_default();
                let unit = if unit == "1" { "" } else { unit };
                match count {
                    Count::One => unit.to_owned(),
                    Count::Exactly(length) => format!("1 by {length} array {unit}"),
                    Count::Any => format!("1 by n array {unit}"),
                    Count::Rows(length) => format!("n by {length} array {unit}"),
                }
            }
            Wants::Truth => "true or false".to_owned(),
            Wants::Motion(unit) => (*unit).to_owned(),
            _ => return None,
        })
    };
    let setting = |own: &rustscape::Setting| {
        let kind = kind(&own.wants)?;
        let kind = kind.trim_end();
        Some(json!({"name": own.name, "text": own.text, "value": "", "kind": kind, "choices": []}))
    };
    own.settings.iter().filter_map(setting).collect()
}

fn carrier(own: &Carrier) -> Value {
    match own {
        Carrier::Domain(name) => json!(name),
        Carrier::Signal => Value::Null,
    }
}

/// A diagram with the places of everything in its text.
pub fn sheet(own: &Sheet, editable: bool) -> Value {
    let span = |span: Option<Span>| json!(span.map(|span| [span.start, span.end]));
    let ends = |ends: &[End]| ends.iter().map(|end| [end.block, end.port]).collect::<Vec<_>>();
    let diagram = &own.diagram;
    let port = |own: &BlockPort| {
        json!({
            "name": own.name,
            "label": own.label,
            "side": own.side,
            "role": own.role,
            "domain": carrier(&own.carrier)
        })
    };
    let setting = |own: &Setting| {
        json!({
            "name": own.name,
            "value": own.value,
            "span": span(Some(own.span)),
            "value_span": span(Some(own.value_span))
        })
    };
    let cells = diagram.cells();
    let blocks = diagram.blocks.iter().zip(&own.blocks).zip(&cells);
    let block = |((block, text), cell): ((&Block, &BlockText), &Cell)| {
        json!({
            "name": block.name,
            "kind": block.kind,
            "component": block.component,
            "ports": block.ports.iter().map(port).collect::<Vec<_>>(),
            "place": block.place,
            "turn": block.turn,
            "cell": cell,
            "span": span(text.span),
            "name_span": span(text.name),
            "component_span": span(text.component),
            "place_span": span(text.place),
            "turn_span": span(text.turn),
            "settings": text.settings.iter().map(setting).collect::<Vec<_>>(),
            "movable": text.movable,
            "locked": text.locked,
            "fixed": text.fixed,
            "composite": block.composite,
            "fields": text.word.as_ref().map(word)
        })
    };
    let wire = |own: &Wire| json!({"domain": carrier(&own.carrier), "ends": ends(&own.ends)});
    let end = |own: &ConnectionEnd| json!({"span": span(Some(own.span)), "ends": ends(&own.ends)});
    let connection = |own: &ConnectionText| {
        json!({
            "span": span(Some(own.span)),
            "ends": own.ends.iter().map(end).collect::<Vec<_>>(),
            "wires": own.wires,
            "locked": own.locked
        })
    };
    json!({
        "name": own.name(),
        "path": own.path(),
        "editable": editable,
        "blocks": blocks.map(block).collect::<Vec<_>>(),
        "wires": diagram.wires.iter().map(wire).collect::<Vec<_>>(),
        "connections": own.connections.iter().map(connection).collect::<Vec<_>>()
    })
}
