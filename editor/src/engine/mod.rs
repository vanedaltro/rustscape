//! How the window reaches the engine.
//!
//! The window sends requests to an [`Engine`] and hears [`Event`]s. In a
//! browser the engine runs in the worker of the page that runs models, and on
//! the desktop in a thread. Both use the crate `rustscape-web`, so a request
//! has the same form and the same answer.

#[cfg(not(target_family = "wasm"))]
mod packages;
#[cfg(not(target_family = "wasm"))]
mod thread;
#[cfg(target_family = "wasm")]
mod worker;

use futures::channel::mpsc::UnboundedReceiver;
use serde::{Deserialize, Serialize};

/// What to run.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plan {
    /// The text of the model.
    pub text: String,
    /// When the run ends, such as `20 ms`, or in seconds.
    pub stop: String,
}

/// Something that runs models beside the window. Without it nothing runs any
/// more: dropping an engine ends it.
pub trait Engine {
    /// Begins a run. What it gives arrives as events.
    fn run(&mut self, plan: Plan);

    /// Asks the run to end. It ends after the present step and has results.
    fn stop(&mut self);

    /// Asks for the values of a column of the last results. Column 0 has the times.
    fn column(&mut self, index: usize);
}

/// What an engine says.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    /// The engine is loaded and begins with the model.
    Begun,
    /// The run is at `time` and ends at `stop`, both in seconds.
    Progress { time: f64, stop: f64 },
    /// The model could not be run.
    Failed { messages: Vec<Message> },
    /// The run ended.
    Results(Results),
    /// The values of a column of the results.
    #[serde(skip)]
    Column { index: usize, values: Vec<f64> },
    /// The engine gave up.
    Broken(Trouble),
}

/// Why an engine gave up.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Trouble {
    /// Whether it needs to be started again.
    pub ended: bool,
    /// Whether its memory was used up. Then there is no text.
    pub full: bool,
    /// Whether the model has more levels than a browser can follow.
    pub deep: bool,
    /// What the engine or the browser said.
    pub text: String,
}

impl Trouble {
    /// The reason in words.
    pub fn said(self) -> String {
        if self.full {
            "The run needed more memory than it may have".to_owned()
        } else if self.deep {
            "The model is nested too deeply for a browser. The command line can run it.".to_owned()
        } else {
            self.text
        }
    }
}

/// Reads an answer of the worker. Those that the window does not use are left
/// out. One that it needs and cannot read ends the engine, since the window
/// would wait for it without an end.
#[cfg(any(test, target_family = "wasm"))]
fn read(answer: &str) -> Option<Event> {
    #[derive(Deserialize)]
    struct Kind {
        kind: String,
    }
    let kind = serde_json::from_str::<Kind>(answer).ok()?.kind;
    if !["begun", "progress", "failed", "results", "broken"].contains(&&*kind) {
        return None;
    }
    Some(serde_json::from_str(answer).unwrap_or_else(|problem| {
        let text = format!("The answer of the engine could not be read: {problem}");
        Event::Broken(Trouble { ended: true, text, ..Trouble::default() })
    }))
}

/// What a run gave.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Results {
    /// Count of recorded times.
    pub rows: usize,
    /// Where the run ended, in seconds.
    pub time: f64,
    /// The recorded variables, without the times.
    pub columns: Vec<Column>,
    pub messages: Vec<Message>,
    /// Whether the solver gave up.
    #[serde(default)]
    pub failed: bool,
    /// Why the run ended early, if it did: `asked` or `memory`.
    #[serde(default)]
    pub why: Option<String>,
    /// How long the run took, in seconds.
    #[serde(default)]
    pub took: f64,
    /// Bytes of memory that the engine has now, if it keeps them until it ends.
    #[serde(default)]
    pub memory: f64,
}

impl Results {
    /// Whether the next run needs a new engine. The memory of one in a browser
    /// never shrinks, and would stop that run too early.
    pub fn is_heavy(&self) -> bool {
        self.memory > f64::from(64 << 20)
    }
}

/// A recorded variable.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Column {
    pub name: String,
    pub unit: String,
    /// The last value, unless it is not finite.
    pub last: Option<f64>,
}

/// A message of the compiler or the solver.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Message {
    pub severity: String,
    pub text: String,
    #[serde(default)]
    pub help: Option<String>,
    #[serde(default)]
    pub places: Vec<Place>,
}

/// A place in a text. Lines and columns are counted from one, and columns in
/// characters.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Place {
    pub file: String,
    pub line: u32,
    pub column: u32,
}

impl Message {
    /// Whether this is more than a warning.
    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }

    /// What kind of message this is, for a title.
    pub fn title(&self) -> &'static str {
        match &*self.severity {
            "error" => "Error",
            "warning" => "Warning",
            _ => "Note",
        }
    }

    /// Where the message belongs in the text of the window. Files of the
    /// library and of packages have directories in their names.
    pub fn place(&self) -> Option<&Place> {
        self.places.first().filter(|place| !place.file.contains('/'))
    }
}

/// Starts an engine. Events arrive as long as the engine is there.
pub fn start() -> (Box<dyn Engine>, UnboundedReceiver<Event>) {
    let (sender, receiver) = futures::channel::mpsc::unbounded();
    #[cfg(target_family = "wasm")]
    let engine = worker::Worker::start(sender);
    #[cfg(not(target_family = "wasm"))]
    let engine = thread::Thread::start(sender);
    (Box::new(engine), receiver)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_the_worker_are_read() {
        let read = |text| read(text).unwrap();
        assert_eq!(read(r#"{"kind":"begun"}"#), Event::Begun);
        let progress = read(r#"{"kind":"progress","time":1,"stop":2.5}"#);
        assert_eq!(progress, Event::Progress { time: 1.0, stop: 2.5 });
        let failed = read(
            r#"{"kind":"failed","id":1,"messages":[{"severity":"error","code":"a","text":"b",
            "help":null,"places":[{"file":"m.scape","line":3,"column":4,"text":""}],"full":"c"}]}"#,
        );
        let Event::Failed { messages } = failed else { panic!("{failed:?}") };
        assert!(messages[0].is_error());
        assert_eq!(messages[0].place().map(|own| (own.line, own.column)), Some((3, 4)));
        let results = read(
            r#"{"kind":"results","ok":true,"rows":3,"time":1,"why":null,"took":0.1,"failed":false,"memory":268435456,
            "columns":[{"name":"a.v","unit":"V","last":null}],"messages":[],"energy":null}"#,
        );
        assert!(
            matches!(results, Event::Results(own) if own.rows == 3 && own.columns.len() == 1 && own.is_heavy())
        );
    }

    #[test]
    fn the_window_does_not_wait_for_an_answer_that_it_cannot_read() {
        assert_eq!(read(r#"{"kind":"checking"}"#), None);
        let Some(Event::Broken(own)) = read(r#"{"kind":"results","rows":3,"time":null}"#) else {
            panic!()
        };
        assert!(own.ended && own.said().contains("could not be read"));
    }

    #[test]
    fn trouble_is_said_in_words_of_the_editor() {
        let said = |text| match read(text) {
            Some(Event::Broken(own)) => own.said(),
            other => panic!("{other:?}"),
        };
        let deep = r#"{"kind":"broken","ended":true,"deep":true,"full":false,"text":"too much recursion"}"#;
        assert!(said(deep).starts_with("The model is nested too deeply"));
        let full =
            r#"{"kind":"broken","ended":true,"deep":false,"full":true,"text":"unreachable"}"#;
        assert!(said(full).contains("memory"));
        assert_eq!(
            said(r#"{"kind":"broken","text":"a.json could not be loaded"}"#),
            "a.json could not be loaded"
        );
    }
}
