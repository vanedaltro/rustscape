//! Questions about radio circuits, which a build with the feature `radio` has.
//!
//! The numbers are those of `rustscape radio` and `rustscape periodic`, which can do
//! more. Fields come as somebody wrote them, so that what is wrong is said here once.

mod state;
mod sweep;

use rustscape::session::{Channel, Options, Outcome};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::editor::Files;
use crate::engine::Engine;

/// What the page can ask.
#[derive(Debug, Deserialize)]
#[serde(tag = "act", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    /// The inputs of a model, which waves can drive, with their values.
    Names {
        text: String,
        #[serde(default)]
        files: Files,
    },
    /// The S-parameters between the ports of a model.
    Sweep(Box<sweep::Sweep>),
    /// Looks for a state that repeats. The answer has the names of everything with a
    /// spectrum.
    Find(Box<state::Wanted>),
    /// The spectrum of a variable of the last state, in SI units.
    Spectrum { name: String },
}

/// An error about what somebody wrote into a field.
fn wrong(text: impl Into<String>) -> rustscape::session::Error {
    rustscape::Diagnostic::error("invalid-value", text).into()
}

impl Engine {
    pub(crate) fn radio(&mut self, action: Action) -> Outcome<Value> {
        match action {
            Action::Names { text, files } => {
                let (_, _, compiled) = self.compile(&text, &files, &[], &[])?;
                // A model that cannot begin still has its names.
                let run = compiled.simulate(&Options::until(0.0)).ok();
                let one = |own: &Channel| {
                    let value =
                        run.as_ref().and_then(|run| run.value(&own.name, Some(&own.unit)).ok());
                    let value = value.filter(|own| own.is_finite());
                    json!({"name": own.name, "unit": own.unit, "value": value})
                };
                let inputs: Vec<Value> = compiled.inputs().iter().map(one).collect();
                Ok(json!({"ok": true, "inputs": inputs}))
            }
            Action::Sweep(sweep) => self.sweep(&sweep),
            Action::Find(wanted) => self.find_state(&wanted),
            Action::Spectrum { name } => self.spectrum(&name),
        }
    }
}
