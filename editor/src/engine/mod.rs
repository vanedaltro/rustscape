//! How the window reaches the engine.
//!
//! The window sends requests to an [`Engine`] and hears [`Event`]s. In a
//! browser the engine runs in the worker of the page that runs models, and on
//! the desktop in a thread. Both use the crate `rustscape-web`, so a request
//! has the same form and the same answer.
//!
//! The window has two engines. One runs models, and the other one answers a
//! [`Question`] about the text, also during a long run. [`Helper`] keeps the
//! second one and the questions that wait for it. Analyses such as the search for
//! the best design have an engine of their own, which starts with the first one, and
//! so have questions about radio circuits and about why a run did what it did, fits to
//! measurements, and tests.

mod helper;
#[cfg(not(target_family = "wasm"))]
mod packages;
mod question;
#[cfg(not(target_family = "wasm"))]
mod thread;
#[cfg(target_family = "wasm")]
mod worker;

use std::sync::Arc;

use futures::channel::mpsc::UnboundedReceiver;
use serde::{Deserialize, Serialize};

pub use helper::Helper;
pub use question::{
    About, BlockKind, Changed, Check, Drawing, Edit, Entry, Fault, Faults, Field, Message, Model,
    Own, Page, Place, Proposals, Question, Sheet, SheetBlock, SheetPort, Subject,
    read as read_answer,
};
#[cfg(test)]
pub use question::{Cell, SheetWire};
#[cfg(all(test, not(target_family = "wasm")))]
pub use thread::end_all;

/// Which engine to start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Usual,
    /// One that can also do analyses. A browser loads another file for it, which
    /// the usual ones load too when a model has bodies in water.
    Analyses,
    /// One for questions about radio circuits, with a file of its own in a browser.
    Radio,
    /// One that says why a run did what it did, with a file of its own too.
    Why,
    /// One that fits parameters to measurements, in the same way.
    Fit,
    /// One that runs the tests beside models. A browser loads the file of `Why` for it, and
    /// both have a worker of their own, so that neither waits for the other.
    Tests,
}

/// What to run, in the form of a request of `rustscape-web`. What is not given
/// is as on the command line.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Plan {
    #[serde(flatten)]
    pub model: Model,
    /// When the run ends, such as `20 ms`, or in seconds.
    pub stop: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rtol: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub atol: Option<f64>,
    /// The method, by its name on the command line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_step: Option<String>,
    /// The length of all steps, whose errors are then not checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fixed_step: Option<String>,
    /// The time between two records, instead of one after each step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interval: Option<String>,
    /// Whether to keep accounts of energy.
    pub energy: bool,
    /// Faults of parts, such as `lamp.open(from = 2 ms)`.
    pub faults: Vec<String>,
    /// Values of parameters in place of those in the text, with their names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<(String, String)>,
    /// The same for inputs: names, numbers and units.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<(String, f64, Option<String>)>,
    /// Whether the run is shown while it goes on. This changes no results.
    pub watch: bool,
    /// Seconds of the model in a second of the clock. Without it, the run is as
    /// fast as it can be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pace: Option<f64>,
}

/// What somebody wants of a run that goes on, in the form for the worker.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Wish {
    /// Whether it waits.
    Paused(bool),
    /// Its pace, or 0 for none.
    Pace(f64),
    /// Another value of an input, in its declared unit.
    Input(String, f64),
    /// The numbers of the columns that have a curve.
    Curves(Vec<usize>),
    /// The window has the last picture. The next one comes only after this, and
    /// the run goes on without waiting for it.
    Seen(bool),
}

/// Something that runs models beside the window. Without it nothing runs any
/// more: dropping an engine ends it.
pub trait Engine {
    /// Gives the engine a CAD file that texts name by this path, or takes it
    /// away. The engine has it until it ends.
    fn file(&mut self, path: String, bytes: Option<Arc<[u8]>>);

    /// Begins a run. What it gives arrives as events.
    fn run(&mut self, plan: Plan);

    /// Asks the run to end. It ends after the present step and has results.
    fn stop(&mut self);

    /// Wants something of the run that goes on. Without one, nothing happens.
    fn wish(&mut self, wish: Wish);

    /// Asks for the values of a column of the last results. Column 0 has the times.
    fn column(&mut self, index: usize);

    /// Asks for all of the last results as a file of comma-separated values.
    fn table(&mut self);

    /// Asks how the mechanisms of the last results move.
    fn scene(&mut self);

    /// Asks something about a text, with the request of a [`Question`]. The
    /// answer comes as [`Event::Answer`] with the same number. The first
    /// question that needs them also loads all packages.
    fn ask(&mut self, number: u64, request: String, packages: bool);
}

/// What an engine says.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Event {
    /// The engine is loaded and begins with the model.
    Begun,
    /// The model needs a larger engine, which is loaded now. The text says so.
    Larger { text: String },
    /// The run is at `time` and ends at `stop`, both in seconds.
    Progress { time: f64, stop: f64 },
    /// The model could not be run.
    Failed { messages: Vec<Message> },
    /// The run takes long enough to be shown while it goes on.
    Opened(Opened),
    /// The run at a moment.
    #[serde(skip)]
    Picture(Shown),
    /// A wish that makes no sense.
    Refused { messages: Vec<Message> },
    /// The run ended.
    Results(Results),
    /// The values of a column of the results.
    #[serde(skip)]
    Column { index: usize, values: Vec<f64> },
    /// The results as a file, or nothing if the engine has none.
    #[serde(skip)]
    Table(Vec<u8>),
    /// How the mechanisms move, in JSON, or why this cannot be shown. See
    /// `Simulation::motion` of the crate `rustscape`.
    #[serde(skip)]
    Scene(Result<String, String>),
    /// The answer to a question, in JSON. See [`read_answer`].
    #[serde(skip)]
    Answer { number: u64, text: String },
    /// The engine gave up.
    Broken(Trouble),
}

/// What there is to see of a run before it ends.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Opened {
    /// The recorded variables, without the times.
    pub columns: Vec<Column>,
    /// Inputs of the model with their first values.
    pub inputs: Vec<Column>,
    /// The bodies of the mechanisms, in JSON. See `Simulation::shapes` of the
    /// crate `rustscape`.
    #[serde(default)]
    pub bodies: Option<String>,
    #[serde(default)]
    pub moves: bool,
}

/// What is new of a run that goes on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    /// Without one, there are only curves that somebody has asked for.
    pub picture: Option<Picture>,
    pub parts: Vec<Part>,
}

/// Where a run is.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Picture {
    /// The time in the model, in seconds.
    pub time: f64,
    /// How many seconds of the clock the run is behind its pace.
    pub behind: f64,
    /// `running` or `paused`.
    pub state: String,
    /// The places of the bodies as in [`Event::Scene`].
    pub places: String,
    /// The points of the mooring lines, in the same way.
    #[serde(default)]
    pub bends: String,
}

/// Values of a column from a row on.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The number of the column, where 0 has the times.
    pub index: usize,
    pub from: usize,
    pub values: Vec<f64>,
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
            "This needs more memory than the engine may have".to_owned()
        } else if self.deep {
            "The model is nested too deeply for a browser. The command line can run it.".to_owned()
        } else {
            self.text
        }
    }
}

/// Why something was not done, in the words of the engine.
pub fn reason(messages: Vec<Message>) -> String {
    let first = messages.into_iter().next().map(|own| own.text);
    first.unwrap_or_else(|| "The engine gave no reason".to_owned())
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
    if !["begun", "larger", "progress", "failed", "opened", "refused", "results", "broken"]
        .contains(&&*kind)
    {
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
    /// The accounts of energy, if there are any.
    #[serde(default)]
    pub energy: Option<Energy>,
    /// When faults began and ended.
    #[serde(default)]
    pub changes: Vec<FaultChange>,
    /// Whether the model has mechanisms whose motion can be shown.
    #[serde(default)]
    pub moves: bool,
    /// Whether the solver gave up.
    #[serde(default)]
    pub failed: bool,
    /// Why the run ended early, if it did: `asked` or `memory`.
    #[serde(default)]
    pub why: Option<String>,
    /// How somebody has changed inputs during the run, if so: a table that
    /// `rustscape run --changes` reads.
    #[serde(default)]
    pub steered: Option<String>,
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

/// What the parts of a model did with energy.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Energy {
    /// One for each part, and their sum as the last one.
    pub accounts: Vec<Account>,
    /// What is in none of them, in words.
    pub left_out: Vec<String>,
}

/// What a part did with energy during the run, in joules.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Account {
    pub name: String,
    pub supplied: f64,
    pub stored: f64,
    pub dissipated: f64,
    /// What it received if nobody knows how much of it is stored.
    pub unresolved: f64,
    /// What it gave away as heat, if it has a thermal port.
    pub heat: Option<f64>,
}

/// The begin or the end of a fault.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FaultChange {
    pub fault: String,
    /// In seconds.
    pub time: f64,
    /// Whether it began, or else ended.
    pub began: bool,
}

/// A recorded variable.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Column {
    pub name: String,
    pub unit: String,
    /// The last value, unless it is not finite.
    pub last: Option<f64>,
}

/// Starts an engine. Events arrive as long as the engine is there.
#[cfg_attr(
    not(target_family = "wasm"),
    expect(unused_variables, reason = "the program has only one engine, which can do all")
)]
pub fn start(kind: Kind) -> (Box<dyn Engine>, UnboundedReceiver<Event>) {
    let (sender, receiver) = futures::channel::mpsc::unbounded();
    #[cfg(target_family = "wasm")]
    let engine = worker::Worker::start(kind, sender);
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
        let larger = read(r#"{"kind":"larger","text":"Loading"}"#);
        assert_eq!(larger, Event::Larger { text: "Loading".into() });
        let progress = read(r#"{"kind":"progress","time":1,"stop":2.5}"#);
        assert_eq!(progress, Event::Progress { time: 1.0, stop: 2.5 });
        let opened = read(
            r#"{"kind":"opened","ok":true,"columns":[{"name":"x","unit":"m","last":null}],
            "inputs":[{"name":"u","unit":"V","last":2}],"bodies":null,"stop":1,"moves":true}"#,
        );
        let Event::Opened(own) = opened else { panic!("{opened:?}") };
        assert!(own.moves && own.columns.len() == 1 && own.inputs[0].last == Some(2.0));
        let failed = read(
            r#"{"kind":"failed","id":1,"messages":[{"severity":"error","code":"a","text":"b",
            "help":null,"places":[{"file":"m.scape","line":3,"column":4,"text":""}],"full":"c"}]}"#,
        );
        let Event::Failed { messages } = failed else { panic!("{failed:?}") };
        assert!(messages[0].is_error());
        assert_eq!(messages[0].places.first().map(|own| (own.line, own.column)), Some((3, 4)));
        let results = read(
            r#"{"kind":"results","ok":true,"rows":3,"time":1,"why":null,"took":0.1,"failed":false,"memory":268435456,
            "columns":[{"name":"a.v","unit":"V","last":null}],"messages":[],"moves":true,
            "changes":[{"fault":"a.open","time":0.5,"began":true}],"energy":{"accounts":[
            {"name":"a","supplied":0,"stored":1,"dissipated":2,"unresolved":0,"heat":null}],"left_out":[]}}"#,
        );
        let Event::Results(own) = results else { panic!("{results:?}") };
        assert!(own.rows == 3 && own.columns.len() == 1 && own.moves && own.is_heavy());
        assert_eq!(own.energy.unwrap().accounts[0].stored, 1.0);
        assert!(own.changes[0].began && own.changes[0].time == 0.5);
    }

    #[test]
    fn wishes_have_the_form_that_the_worker_reads() {
        let text = |own: &Wish| serde_json::to_string(own).unwrap();
        assert_eq!(text(&Wish::Paused(true)), r#"{"paused":true}"#);
        assert_eq!(text(&Wish::Pace(0.0)), r#"{"pace":0.0}"#);
        assert_eq!(text(&Wish::Input("u".into(), 2.5)), r#"{"input":["u",2.5]}"#);
        assert_eq!(text(&Wish::Curves(vec![3, 1])), r#"{"curves":[3,1]}"#);
        assert_eq!(text(&Wish::Seen(true)), r#"{"seen":true}"#);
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
