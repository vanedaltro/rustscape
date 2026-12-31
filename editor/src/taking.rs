//! Values that an analysis has found, on their way into the text.

use gpui::{App, Entity};
use serde_json::{Value, json};

use crate::document::{Document, News};

/// The change of the text that gives a parameter a value, or why there is none.
pub fn act(name: &str, value: &str, unit: Option<&str>) -> Result<Value, String> {
    match name.split_once('.') {
        None if !name.contains('(') => {
            Ok(json!({"act": "value", "parameter": name, "value": value, "unit": unit}))
        }
        Some((block, parameter)) if !name.contains('(') && !parameter.contains('.') => {
            Ok(json!({"act": "set", "block": block, "parameter": parameter,
                "value": value, "unit": unit}))
        }
        _ => Err(format!("{name} is not in this text, but in that of a part inside of it")),
    }
}

/// Changes that are one step for undo. They are about the model, also if a part of it is
/// open; then the window goes back to the model first.
#[derive(Debug, Default)]
pub struct Taking {
    /// The number of the change.
    number: Option<u64>,
    waiting: Option<Vec<Value>>,
}

impl Taking {
    pub fn is_busy(&self) -> bool {
        self.number.is_some()
    }

    /// Waits for the way back to the model, as if a part of it were open.
    #[cfg(test)]
    pub fn wait(&mut self, acts: Vec<Value>) {
        self.waiting = Some(acts);
    }

    #[cfg(test)]
    pub fn is_idle(&self) -> bool {
        self.number.is_none() && self.waiting.is_none()
    }

    pub fn begin(&mut self, acts: Vec<Value>, document: &Entity<Document>, cx: &mut App) {
        if document.read(cx).is_model() {
            self.change(acts, document, cx);
        } else {
            self.waiting = Some(acts);
            document.update(cx, |own, cx| own.up(0, cx));
        }
    }

    fn change(&mut self, acts: Vec<Value>, document: &Entity<Document>, cx: &mut App) {
        let acts = acts.into_iter().map(Into::into).collect();
        self.number = Some(document.update(cx, |own, cx| own.change(acts, cx)));
    }

    /// Follows the document. The result is there when the values are in the text, or why
    /// they are not.
    pub fn hear(
        &mut self,
        news: &News,
        document: &Entity<Document>,
        cx: &mut App,
    ) -> Option<Result<(), String>> {
        match news {
            // What was wanted of the earlier model is not for this one.
            News::Opened => *self = Self::default(),
            News::Done { number, .. } if self.number == Some(*number) => {
                self.number = None;
                return Some(Ok(()));
            }
            News::Refused { number, why } if self.number == Some(*number) => {
                self.number = None;
                return Some(Err(why.to_string()));
            }
            // The window did not go to the model, and nobody expects it later.
            News::Said(why) if self.waiting.take().is_some() => return Some(Err(why.to_string())),
            _ => {}
        }
        if document.read(cx).is_model()
            && let Some(acts) = self.waiting.take()
        {
            self.change(acts, document, cx);
        }
        None
    }
}
