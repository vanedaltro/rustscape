//! What the engine says about tables and fits. See the module `fit` of `rustscape-web`.
//!
//! They are read by hand: the code that `serde` makes for so many fields takes much
//! more room in the page. What an answer does not have is empty.

use serde_json::Value;

use crate::engine::Message;

fn text(own: &Value) -> String {
    own.as_str().unwrap_or_default().to_owned()
}

fn maybe(own: &Value) -> Option<String> {
    own.as_str().map(str::to_owned)
}

fn line(own: &Value) -> Option<usize> {
    usize::try_from(own.as_u64()?).ok()
}

fn count(own: &Value) -> usize {
    line(own).unwrap_or_default()
}

fn list<T>(own: &Value, read: impl Fn(&Value) -> T) -> Vec<T> {
    own.as_array().map_or_default(|own| own.iter().map(read).collect())
}

fn known(own: &Value) -> Vec<Option<f64>> {
    list(own, Value::as_f64)
}

fn numbers(own: &Value) -> Vec<f64> {
    list(own, |own| own.as_f64().unwrap_or(f64::NAN))
}

/// What the view shows of a message.
pub fn message(own: &Value) -> Message {
    Message {
        severity: text(&own["severity"]),
        text: text(&own["text"]),
        help: maybe(&own["help"]),
        ..Message::default()
    }
}

pub fn messages(own: &Value) -> Vec<Message> {
    list(&own["messages"], message)
}

/// How a table is understood, as `docs/command-line.md` describes it, or why it cannot be
/// read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub trouble: Option<String>,
    pub encoding: String,
    pub separator: String,
    pub decimal: String,
    pub names_line: Option<usize>,
    pub first_line: Option<usize>,
    pub rows: usize,
    pub columns: Vec<Column>,
    pub questions: Vec<Asked>,
    pub notes: Vec<String>,
}

impl Table {
    pub fn read(own: &Value) -> Self {
        Self {
            trouble: maybe(&own["trouble"]),
            encoding: text(&own["encoding"]),
            separator: text(&own["separator"]),
            decimal: text(&own["decimal"]),
            names_line: line(&own["names_line"]),
            first_line: line(&own["first_line"]),
            rows: count(&own["rows"]),
            columns: list(&own["columns"], Column::read),
            questions: list(&own["questions"], Asked::read),
            notes: list(&own["notes"], |own| text(&own["message"])),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Column {
    /// What names the column in a question.
    pub key: String,
    pub name: String,
    pub title: String,
    pub unit: Option<String>,
    pub unit_is_stated: bool,
    pub kind: String,
    pub lowest: Option<f64>,
    pub highest: Option<f64>,
    pub missing: usize,
    pub unreadable: usize,
    pub shown: Vec<String>,
}

impl Column {
    pub fn read(own: &Value) -> Self {
        Self {
            key: text(&own["key"]),
            name: text(&own["name"]),
            title: text(&own["title"]),
            unit: maybe(&own["unit"]),
            unit_is_stated: own["unit_is_stated"].as_bool() == Some(true),
            kind: text(&own["kind"]),
            lowest: own["lowest"].as_f64(),
            highest: own["highest"].as_f64(),
            missing: count(&own["missing"]),
            unreadable: count(&own["unreadable"]),
            shown: list(&own["shown"], text),
        }
    }
}

/// Something with two meanings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub choice: String,
    pub answers: Vec<String>,
    pub message: String,
}

impl Asked {
    pub fn read(own: &Value) -> Self {
        Self {
            choice: text(&own["choice"]),
            answers: list(&own["answers"], text),
            message: text(&own["message"]["message"]),
        }
    }
}

/// What is wrong with each line of a question.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Checks {
    pub vary: Vec<Option<String>>,
    pub trials: Vec<TrialChecks>,
}

impl Checks {
    pub fn read(own: &Value) -> Self {
        Self { vary: list(&own["vary"], maybe), trials: list(&own["trials"], TrialChecks::read) }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrialChecks {
    pub columns: Vec<Option<String>>,
    pub rest: Option<String>,
}

impl TrialChecks {
    pub fn read(own: &Value) -> Self {
        Self { columns: list(&own["columns"], maybe), rest: maybe(&own["rest"]) }
    }
}

/// The answer to the begin of a fit and to each step of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    pub messages: Vec<Message>,
    /// At the begin.
    pub units: Vec<String>,
    pub series: Vec<Series>,
    /// Why the model as it is has no curves.
    pub failed: Option<String>,
    pub done: bool,
    /// How often all runs were computed.
    pub evaluations: usize,
    pub sum: Option<f64>,
    /// The values of the parameters up to now, in the units of the answer.
    pub now: Vec<Option<f64>>,
    /// At the end, for each series: what the model computes, and whether what is left of
    /// it is not random.
    pub after: Vec<Option<Vec<Option<f64>>>>,
    pub patterns: Vec<bool>,
    /// The answer of the command line.
    pub text: String,
    /// The parameters at the end, in the units of the text.
    pub values: Vec<Parameter>,
}

impl Step {
    pub fn read(own: &Value) -> Self {
        Self {
            units: list(&own["units"], text),
            series: list(&own["series"], Series::read),
            failed: maybe(&own["failed"]),
            done: own["done"].as_bool() == Some(true),
            evaluations: count(&own["evaluations"]),
            sum: own["sum"].as_f64(),
            now: known(&own["now"]),
            after: list(&own["after"], |own| own.is_array().then(|| known(own))),
            patterns: list(&own["patterns"], |own| own.as_bool() == Some(true)),
            text: text(&own["text"]),
            values: list(&own["values"], Parameter::read),
            messages: list(&own["messages"], message),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

impl Parameter {
    pub fn read(own: &Value) -> Self {
        Self {
            name: text(&own["name"]),
            value: own["value"].as_f64().unwrap_or(f64::NAN),
            unit: text(&own["unit"]),
        }
    }
}

/// What was measured of a variable, and what the model computes as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub trial: String,
    pub name: String,
    pub unit: String,
    pub times: Vec<f64>,
    pub measured: Vec<f64>,
    /// A letter for each value: `f` if the fit follows it, `c` if it only checks the
    /// fit, and `n` if it is left out.
    pub used: String,
    pub before: Option<Vec<Option<f64>>>,
}

impl Series {
    pub fn read(own: &Value) -> Self {
        Self {
            trial: text(&own["trial"]),
            name: text(&own["name"]),
            unit: text(&own["unit"]),
            times: numbers(&own["times"]),
            measured: numbers(&own["measured"]),
            used: text(&own["used"]),
            before: own["before"].is_array().then(|| known(&own["before"])),
        }
    }
}
