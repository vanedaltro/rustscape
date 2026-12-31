//! What the engine says about tables and fits. See the module `fit` of `rustscape-web`.

use serde::Deserialize;

use crate::engine::Message;

/// The answer about all tables of a question.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Tables {
    pub tables: Vec<Table>,
}

/// How a table is understood, as `docs/command-line.md` describes it, or why it cannot be
/// read.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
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
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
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

/// Something with two meanings.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub choice: String,
    pub answers: Vec<String>,
    pub message: Note,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Note {
    pub message: String,
}

/// What is wrong with each line of a question.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Checks {
    pub vary: Vec<Option<String>>,
    pub trials: Vec<TrialChecks>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TrialChecks {
    pub columns: Vec<Option<String>>,
    pub rest: Option<String>,
}

/// The answer to the begin of a fit and to each step of it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Step {
    pub ok: bool,
    pub messages: Vec<Message>,
    /// At the begin.
    pub units: Vec<String>,
    pub series: Vec<Series>,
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

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Parameter {
    pub name: String,
    pub value: f64,
    pub unit: String,
}

/// What was measured of a variable, and what the model computes with the first values.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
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
