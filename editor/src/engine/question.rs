//! Questions about a text, and their answers.
//!
//! A question has the form of a request of `rustscape-web`, so that the worker
//! and the thread pass it on as it is. Every question has the whole text. All
//! places are bytes of UTF-8 in that text.

use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use gpui_component::input::Position;
use lsp_types::CompletionItem;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::document::Shapes;

/// What the window can ask about a text.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Question {
    /// Everything that is wrong with the text. The answer is a [`Check`].
    Messages(Subject),
    /// What can be written at a place. The answer is [`Proposals`].
    Complete {
        #[serde(flatten)]
        subject: Subject,
        at: usize,
    },
    /// What the name at a place is. The answer is an [`About`].
    Describe {
        #[serde(flatten)]
        subject: Subject,
        at: usize,
    },
    /// The diagram of the text, or of a component that the text can use. The
    /// answer is a [`Drawing`].
    Sheet {
        #[serde(flatten)]
        subject: Subject,
        #[serde(skip_serializing_if = "Option::is_none")]
        component: Option<String>,
    },
    /// Does something to the diagram of the text. `action` is an action of the
    /// crate `rustscape-diagram` in JSON. The answer is a [`Changed`].
    Change {
        #[serde(flatten)]
        subject: Subject,
        action: serde_json::Value,
    },
    /// Which faults the parts of the model can have. The answer is [`Faults`].
    Faults(Model),
    /// Makes own copies of the components on the way to a part: the name of a part
    /// of the text, of one in that, and so on. The answer is an [`Own`].
    Own {
        #[serde(flatten)]
        subject: Subject,
        way: Vec<String>,
    },
    /// Describes some of the components that there are, from the one with a
    /// number on. The answer is a [`Page`].
    Catalogue { from: usize, count: usize },
    /// Does something with a CAD file. `action` is one of `rustscape-web`, and
    /// the module [`cad`](crate::cad) reads the answers. It needs no packages.
    Cad {
        path: String,
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
    /// Works on the search for the best design. `action` is one of
    /// `rustscape-web`, and the module [`design`](crate::design) reads the answers.
    /// Only an engine with analyses can do that.
    Design {
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
    /// Asks about a radio circuit. `action` is one of `rustscape-web`, and the module
    /// [`radio`](crate::radio) reads the answers. Only an engine for that can do it.
    Radio {
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
    /// Works on a fit to measurements. `action` is one of `rustscape-web`, and the module
    /// [`fit`](crate::fit) reads the answers. The engine gets the tables like CAD files.
    /// Only an engine of its own can do it.
    Fit {
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
    /// Asks why a run did what it did. `action` is one of `rustscape-web`, and the
    /// module [`why`](crate::why) reads the answers. Only an engine of its own can do
    /// it.
    Why {
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
    /// Runs tests that stand beside models. `action` is one of `rustscape-web`, and the
    /// module [`model_tests`](crate::model_tests) reads the answers. Only an engine that
    /// has them can do it.
    Tests {
        action: serde_json::Value,
        #[serde(skip)]
        shapes: Shapes,
    },
}

impl Question {
    /// The question for the engine, in JSON.
    pub fn request(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Which of several questions comes first: the least. Somebody waits for
    /// the first ones with the mouse or a key.
    pub fn rank(&self) -> u8 {
        match self {
            Self::Change { .. }
            | Self::Own { .. }
            | Self::Cad { .. }
            | Self::Design { .. }
            | Self::Radio { .. }
            | Self::Fit { .. }
            | Self::Why { .. }
            | Self::Tests { .. } => 0,
            Self::Complete { .. } => 1,
            Self::Describe { .. } => 2,
            Self::Sheet { .. } => 3,
            Self::Messages(_) => 4,
            Self::Faults(_) => 5,
            Self::Catalogue { .. } => 6,
        }
    }

    /// The CAD files that the engine needs for the answer. A question about the
    /// library needs none, and those that the engine has can stay there.
    pub fn shapes(&self) -> Option<&Shapes> {
        match self {
            Self::Messages(own) => Some(&own.shapes),
            Self::Complete { subject, .. }
            | Self::Describe { subject, .. }
            | Self::Sheet { subject, .. }
            | Self::Change { subject, .. }
            | Self::Own { subject, .. } => Some(&subject.shapes),
            Self::Faults(own) => Some(&own.shapes),
            Self::Catalogue { .. } => None,
            Self::Cad { shapes, .. }
            | Self::Design { shapes, .. }
            | Self::Radio { shapes, .. }
            | Self::Fit { shapes, .. }
            | Self::Why { shapes, .. }
            | Self::Tests { shapes, .. } => Some(shapes),
        }
    }

    /// Whether the engine needs all packages for the answer.
    pub fn needs_packages(&self) -> bool {
        !matches!(self, Self::Cad { .. })
    }
}

/// A text with its path below the root of all names. The path has the name of
/// what the text defines, and the engine reads less again if it stays the same.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Subject {
    pub text: String,
    pub path: String,
    /// The other own files of the model, by their paths.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
    /// The CAD files of the model. The engine gets them apart from requests.
    #[serde(skip)]
    pub shapes: Shapes,
}

/// The text of the model that runs, with its other files by their paths.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Model {
    pub text: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub files: BTreeMap<String, String>,
    /// The CAD files of the model. The engine gets them apart from requests.
    #[serde(skip)]
    pub shapes: Shapes,
}

/// Reads an answer. The error is what somebody can be told about it.
pub fn read<A: DeserializeOwned>(answer: &str) -> Result<A, String> {
    serde_json::from_str(answer)
        .map_err(|problem| format!("The answer of the engine could not be read: {problem}"))
}

/// The answer to [`Question::Messages`]. Without `ok`, the messages say why the
/// question could not be answered.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Check {
    pub messages: Vec<Message>,
}

/// The answer to [`Question::Complete`].
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Proposals {
    /// The word that they replace, from its beginning to the place.
    pub span: (usize, usize),
    /// Everything that fits to what stands before the word.
    pub items: Vec<CompletionItem>,
}

/// The answer to [`Question::Describe`], which is empty where nothing is known.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct About {
    pub span: Option<(usize, usize)>,
    /// In Markdown.
    pub text: Option<String>,
}

/// The answer to [`Question::Sheet`]: a diagram, or messages that say why there
/// is none.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Drawing {
    pub sheet: Option<Sheet>,
    pub messages: Vec<Message>,
}

/// The answer to [`Question::Change`]: a new diagram with the edits that lead
/// to it, or messages that say why the change cannot be made.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Changed {
    /// In the order of the text, and all in places of the old text.
    pub edits: Vec<Edit>,
    /// The names of new parts, or the new one of a renamed part.
    pub names: Vec<String>,
    pub sheet: Option<Sheet>,
    pub messages: Vec<Message>,
}

/// The answer to [`Question::Own`]: the paths and texts of all files that are
/// new or different, or messages that say why there are none. The last one is the
/// copy that was asked for.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Own {
    pub files: Vec<(String, String)>,
    pub messages: Vec<Message>,
}

/// The answer to [`Question::Catalogue`].
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Page {
    /// How many components there are.
    pub total: usize,
    pub components: Vec<Entry>,
}

/// The answer to [`Question::Faults`]. Without `ok`, the messages say why the
/// model has none.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Faults {
    pub ok: bool,
    #[serde(rename = "faults")]
    pub all: Vec<Fault>,
    pub messages: Vec<Message>,
}

/// A fault that a part of the model can have.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Fault {
    /// The full name with that of the part, such as `drive.lamp.open`.
    pub name: String,
    /// What it is.
    pub text: String,
    /// Whether it can grow slowly.
    pub grows: bool,
    pub parameters: Vec<Field>,
}

/// A component as the palette and the sheet of parameters show it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Entry {
    /// Its full name.
    pub name: String,
    pub title: String,
    pub description: String,
    /// Its folder: the full name without the last part.
    pub area: String,
    pub ports: Vec<Field>,
    pub parameters: Vec<Field>,
}

/// A port or a parameter of an [`Entry`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Field {
    pub name: String,
    /// What it is for.
    pub text: String,
    /// The default value as it is written, without its unit.
    pub value: String,
    /// The unit, `true or false`, the full name of an enumeration or of a
    /// domain, or `any`. An array has its size before the unit.
    pub kind: String,
    /// The values to choose from.
    pub choices: Vec<String>,
    /// Of a port: `node`, `input` or `output`.
    pub role: String,
}

/// A piece of a text with what comes in its place.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Edit {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// A diagram with the places of everything in its text.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Sheet {
    /// The full name of the component.
    pub name: String,
    /// Whether this is the diagram of the text itself, which can be changed.
    pub editable: bool,
    pub blocks: Vec<SheetBlock>,
    pub wires: Vec<SheetWire>,
    /// What is known about the own components in it.
    #[serde(default)]
    pub own: Vec<Rc<Entry>>,
}

/// What a block stands for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BlockKind {
    /// A part of the component.
    #[default]
    Part,
    /// A port of the component itself.
    Port,
    /// The reference that `*` stands for.
    Reference,
}

/// A block of a [`Sheet`].
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SheetBlock {
    pub name: String,
    pub kind: BlockKind,
    /// The full name of the component of a part, or empty.
    pub component: String,
    pub ports: Vec<SheetPort>,
    pub cell: Cell,
    /// Its declaration, if the text has one.
    #[serde(default)]
    pub span: Option<(usize, usize)>,
    /// Degrees that the text asks for, or 0 if it says nothing.
    #[serde(default)]
    pub turn: u16,
    /// The values that the text gives to parameters.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Why it cannot be renamed, removed or copied, if this is so.
    #[serde(default)]
    pub locked: Option<String>,
    /// Why its values cannot be set, if this is so.
    #[serde(default)]
    pub fixed: Option<String>,
    /// Whether it has parts, which can be shown.
    #[serde(default)]
    pub composite: bool,
    /// What it can be given, if it belongs to a mechanism.
    #[serde(default)]
    pub fields: Option<Vec<Field>>,
}

/// A value that a part has in the text.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Setting {
    pub name: String,
    /// As it is written, with its unit.
    pub value: String,
    pub value_span: (usize, usize),
}

/// Where a block stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Cell {
    pub column: usize,
    pub row: usize,
    /// Degrees by which it is turned clockwise: 0, 90, 180 or 270.
    pub turn: u16,
}

/// A port of a [`SheetBlock`].
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SheetPort {
    pub name: String,
    /// What is written beside it.
    pub label: String,
    /// `left` or `right`, before the block is turned.
    pub side: String,
    /// The full name of its domain, or nothing for a signal.
    pub domain: Option<String>,
    /// `node`, `input`, `output`, or `inner` for a value inside of the part.
    #[serde(default)]
    pub role: String,
}

/// Everything that is joined: pairs of a block and its port, by their numbers.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct SheetWire {
    pub domain: Option<String>,
    pub ends: Vec<(usize, usize)>,
}

/// A message of the compiler or the solver.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Message {
    pub severity: String,
    pub text: String,
    pub help: Option<String>,
    pub places: Vec<Place>,
    /// Whether it is from a run with faults.
    #[serde(skip)]
    pub faulty: bool,
    /// The bytes that it is about, in the text of the window. Messages of a run
    /// get them there from their places.
    pub span: Option<(usize, usize)>,
    /// Its place if that is in another own file of the model.
    #[serde(skip)]
    pub elsewhere: Option<Place>,
}

/// A place in a text. Lines and columns are counted from one, and columns in
/// characters.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Place {
    pub file: String,
    pub line: u32,
    pub column: u32,
    /// What is said about the place.
    #[serde(default)]
    pub text: String,
}

impl Place {
    /// The same place for the text editor, which counts from zero.
    pub fn position(&self) -> Position {
        Position::new(self.line.saturating_sub(1), self.column.saturating_sub(1))
    }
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

    /// The bytes that it is about.
    pub fn range(&self) -> Option<Range<usize>> {
        self.span.map(|(start, end)| start..end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn questions_have_the_form_of_requests() {
        let subject =
            Subject { text: "a\n".to_owned(), path: "a.scape".to_owned(), ..Subject::default() };
        let json =
            |own: &Question| serde_json::from_str::<serde_json::Value>(&own.request()).unwrap();
        let complete = Question::Complete { subject: subject.clone(), at: 2 };
        assert_eq!(
            json(&complete),
            serde_json::json!({"at":2,"do":"complete","path":"a.scape","text":"a\n"})
        );
        let check = Question::Messages(subject.clone());
        assert_eq!(
            json(&check),
            serde_json::json!({"do":"messages","path":"a.scape","text":"a\n"})
        );
        let sheet = Question::Sheet { subject, component: None };
        assert_eq!(json(&sheet), serde_json::json!({"do":"sheet","path":"a.scape","text":"a\n"}));
        let files = BTreeMap::from([("b.scape".to_owned(), "b".to_owned())]);
        let faults = Question::Faults(Model { text: "a".to_owned(), files, ..Model::default() });
        assert_eq!(
            json(&faults),
            serde_json::json!({"do":"faults","text":"a","files":{"b.scape":"b"}})
        );
        assert!(complete.rank() < sheet.rank() && sheet.rank() < check.rank());
    }

    #[test]
    fn refusals_are_answers_too() {
        let refused = r#"{"ok":false,"messages":[{"severity":"error","code":"x","text":"No",
            "help":null,"places":[],"full":"","span":[3,5]}]}"#;
        let drawing: Drawing = read(refused).unwrap();
        assert_eq!((drawing.sheet, drawing.messages[0].range()), (None, Some(3..5)));
        assert_eq!(read::<About>(r#"{"ok":true,"span":null,"text":null}"#), Ok(About::default()));
        assert!(read::<Check>("{}").unwrap_err().contains("could not be read"));
    }
}
