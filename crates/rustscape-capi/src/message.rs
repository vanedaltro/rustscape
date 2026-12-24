//! Lists of errors, warnings and notes.

use std::ffi::CString;

use rustscape::session::{Outcome, readable};
use rustscape::{Diagnostic, Origin, Severity};

use crate::foreign::{Give, In, Out, RecordOut, Text};
use crate::list::entry;
use crate::object::Opaque;
use crate::status::{c_text, call, rustscape_status};

/// How serious a message is.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_severity {
    /// Information about how a model is handled.
    Note = 0,
    /// The model can be used but is probably wrong.
    Warning = 1,
    /// The model cannot be used.
    Error = 2,
}

/// Messages about a model or a run.
pub struct rustscape_messages {
    _private: [u8; 0],
}

impl Opaque for rustscape_messages {
    type Value = Messages;
    const NAME: &'static str = "list of messages";
}

/// One message. Set `size` before asking for it. The texts belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_message {
    /// The size of this struct.
    pub size: usize,
    /// One of `rustscape_severity`.
    pub severity: i32,
    /// The kind of problem, or `general`.
    pub code: Text,
    /// What is wrong.
    pub message: Text,
    /// Advice, or null.
    pub help: Text,
    /// The source line of the first place, or null.
    pub excerpt: Text,
    /// Everything together, as the command line shows it.
    pub text: Text,
    /// How many places are involved.
    pub place_count: usize,
}

/// A place that a message is about. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_place {
    /// The size of this struct.
    pub size: usize,
    /// The file, or null for something that the compiler made.
    pub file: Text,
    /// The line from one, or 0.
    pub line: u32,
    /// The column in characters from one, or 0.
    pub column: u32,
    /// What is at this place.
    pub text: Text,
}

#[derive(Debug)]
struct Place {
    file: Option<CString>,
    line: u32,
    column: u32,
    text: CString,
}

#[derive(Debug)]
struct Message {
    severity: rustscape_severity,
    code: CString,
    sentence: CString,
    help: Option<CString>,
    excerpt: Option<CString>,
    text: CString,
    places: Vec<Place>,
}

/// Messages with their texts for C.
#[derive(Debug)]
pub struct Messages(Vec<Message>);

impl Messages {
    pub fn new(list: &[Diagnostic]) -> Self {
        Self(list.iter().map(convert).collect())
    }
}

fn convert(own: &Diagnostic) -> Message {
    let place = |(origin, text): &(Origin, String)| {
        let (file, line, column) = match origin {
            Origin::Source { file, line, column } => (Some(c_text(file)), *line, *column),
            Origin::Generated { .. } => (None, 0, 0),
        };
        Place { file, line, column, text: c_text(text) }
    };
    Message {
        severity: match own.severity {
            Severity::Error => rustscape_severity::Error,
            Severity::Warning => rustscape_severity::Warning,
            Severity::Note => rustscape_severity::Note,
        },
        code: c_text(own.code.as_deref().unwrap_or("general")),
        sentence: c_text(&own.message),
        help: own.help.as_deref().map(c_text),
        excerpt: own.excerpt.as_deref().map(c_text),
        text: c_text(&readable(own)),
        places: own.labels.iter().map(place).collect(),
    }
}

/// Gives the number of messages.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_messages_count(
    messages: In<rustscape_messages>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(messages.get()?.0.len(), "count"))
}

/// Gives a message. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_messages_get(
    messages: In<rustscape_messages>,
    index: usize,
    message: RecordOut<rustscape_message>,
) -> rustscape_status {
    call(|| {
        let list = messages.get()?;
        let own = entry(&list.0, index, "message")?;
        let parts = rustscape_message {
            size: 0,
            severity: own.severity as i32,
            code: Text::of(&own.code),
            message: Text::of(&own.sentence),
            help: Text::of_optional(own.help.as_ref()),
            excerpt: Text::of_optional(own.excerpt.as_ref()),
            text: Text::of(&own.text),
            place_count: own.places.len(),
        };
        message.put(&parts, "message")
    })
}

/// Gives a place of a message. The first is the most important.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_messages_place(
    messages: In<rustscape_messages>,
    index: usize,
    position: usize,
    place: RecordOut<rustscape_place>,
) -> rustscape_status {
    let find = || -> Outcome<()> {
        let list = messages.get()?;
        let own = entry(&entry(&list.0, index, "message")?.places, position, "place")?;
        let parts = rustscape_place {
            size: 0,
            file: Text::of_optional(own.file.as_ref()),
            line: own.line,
            column: own.column,
            text: Text::of(&own.text),
        };
        place.put(&parts, "place")
    };
    call(find)
}

/// Releases a list of messages.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_messages_release(
    messages: Give<rustscape_messages>,
) -> rustscape_status {
    call(|| messages.release())
}
