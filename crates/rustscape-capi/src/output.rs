//! What a model writes.
//!
//! Programs in Verilog-A and digital Verilog show texts, for example with
//! `$display` and `$warning`.

use std::ffi::CString;

use rustscape::session::{self, ModelMessage};
use rustscape::{Level, Origin};

use crate::foreign::{Give, In, Made, Out, RecordOut, Text, Use};
use crate::list::entry;
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{c_text, call, rustscape_status};

/// What a model has written.
pub struct rustscape_model_messages {
    _private: [u8; 0],
}

/// A message with its texts for C.
#[derive(Debug)]
pub struct Written {
    time: f64,
    level: rustscape_level,
    line: u32,
    file: Option<CString>,
    text: CString,
}

impl Opaque for rustscape_model_messages {
    type Value = Vec<Written>;
    const NAME: &'static str = "list of messages of a model";
}

/// How serious something is that a model wrote.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_level {
    /// Ordinary output, as with `$display`.
    Output = 0,
    /// Information about the run.
    Info = 1,
    /// A warning.
    Warning = 2,
    /// An error, after which the run went on.
    Error = 3,
    /// An error that ended the run.
    Fatal = 4,
}

/// Something that a model wrote. Set `size` before asking for it. The texts
/// belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_model_message {
    /// The size of this struct.
    pub size: usize,
    /// The time in seconds.
    pub time: f64,
    /// One of `rustscape_level`.
    pub level: i32,
    /// The line of the task in the file, from one, or 0 if it is not known.
    pub line: u32,
    /// The file, or null if it is not known.
    pub file: Text,
    /// What it says. Ordinary output has its own line breaks, others have none at
    /// the end.
    pub text: Text,
}

/// Prepares messages for C.
pub fn written(list: Vec<ModelMessage>) -> Vec<Written> {
    let convert = |own: ModelMessage| {
        let (file, line) = match &own.origin {
            Origin::Source { file, line, .. } => (Some(c_text(file)), *line),
            Origin::Generated { .. } => (None, 0),
        };
        let level = level(own.level);
        Written { time: own.time, level, line, file, text: c_text(&own.text) }
    };
    list.into_iter().map(convert).collect()
}

fn level(own: Level) -> rustscape_level {
    match own {
        Level::Output => rustscape_level::Output,
        Level::Info => rustscape_level::Info,
        Level::Warning => rustscape_level::Warning,
        Level::Error => rustscape_level::Error,
        Level::Fatal => rustscape_level::Fatal,
    }
}

/// Converts what both parts of a program wrote, which has no places.
pub fn written_by_both(list: Vec<session::Written>) -> Vec<Written> {
    let convert = |own: session::Written| Written {
        time: own.time,
        level: level(own.level),
        line: 0,
        file: None,
        text: c_text(&own.text),
    };
    list.into_iter().map(convert).collect()
}

/// Takes what the model has written since the start or the last call.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_take_messages(
    simulation: Use<rustscape_simulation>,
    messages: Made<rustscape_model_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(written(with_simulation(simulation, |run| Ok(run.take_messages()))?));
        Ok(())
    })
}

/// Gives the number of messages.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_messages_count(
    messages: In<rustscape_model_messages>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(messages.get()?.len(), "count"))
}

/// Gives a message. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_messages_get(
    messages: In<rustscape_model_messages>,
    index: usize,
    message: RecordOut<rustscape_model_message>,
) -> rustscape_status {
    call(|| {
        let list = messages.get()?;
        let own = entry(&list, index, "message")?;
        let parts = rustscape_model_message {
            size: 0,
            time: own.time,
            level: own.level as i32,
            line: own.line,
            file: Text::of_optional(own.file.as_ref()),
            text: Text::of(&own.text),
        };
        message.put(&parts, "message")
    })
}

/// Releases a list of messages.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_model_messages_release(
    messages: Give<rustscape_model_messages>,
) -> rustscape_status {
    call(|| messages.release())
}
