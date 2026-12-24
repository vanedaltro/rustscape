//! Failures as error objects of Lua.

use std::any::Any;

use mlua::{Lua, Table};
use rustscape::session::{Error, readable, severity};
use rustscape::{Diagnostic, HostError, Origin};

use super::call::{original, prelude, raised};

/// Why a function of the module failed.
#[derive(Debug)]
pub struct Failure {
    error: Error,
    /// The number of what a function of the program raised.
    raised: Option<u64>,
}

/// What a function of the module gives.
pub type Answer<T> = Result<T, Failure>;

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let raised = error.cause().and_then(raised);
        Self { error, raised }
    }
}

impl From<Diagnostic> for Failure {
    fn from(message: Diagnostic) -> Self {
        Error::from(message).into()
    }
}

/// Lua itself fails only if it has no memory left.
impl From<mlua::Error> for Failure {
    fn from(error: mlua::Error) -> Self {
        Diagnostic::error("internal", error.to_string()).into()
    }
}

/// A wrong argument or option.
pub fn wrong(message: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-argument", message)
}

impl Failure {
    /// A mistake in rustscape.
    pub fn panic(panic: &(dyn Any + Send)) -> Self {
        let text = panic.downcast_ref::<&str>().copied();
        let text = text.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
        let text = format!("rustscape made a mistake: {}", text.unwrap_or("no reason is known"));
        Diagnostic::error("internal", text).help("please report it").into()
    }

    /// A function that is not part of a run failed.
    pub fn of_function(what: &str, error: &HostError) -> Self {
        let text = format!("the {what} function failed: {}", error.message());
        let message = Diagnostic::error("host-function-failed", text);
        Self { error: message.into(), raised: raised(error) }
    }

    /// The error object, still without its metatable.
    pub fn table(&self, lua: &Lua) -> mlua::Result<Table> {
        let error = &self.error;
        let table = lua.create_table()?;
        table.raw_set("text", error.to_string())?;
        table.raw_set("code", error.code())?;
        table.raw_set("message", error.message())?;
        table.raw_set("file", error.file())?;
        table.raw_set("line", error.line())?;
        table.raw_set("column", error.column())?;
        table.raw_set("help", error.help())?;
        table.raw_set("time", error.time())?;
        table.raw_set("original", self.raised.and_then(original))?;
        table.raw_set("messages", messages(lua, error.messages())?)?;
        Ok(table)
    }

    /// The error object, when it is given to the program and not raised.
    pub fn object(&self, lua: &Lua) -> mlua::Result<Table> {
        let table = self.table(lua)?;
        table.set_metatable(Some(prelude(lua, "error")?))?;
        Ok(table)
    }
}

/// `create` fails like Lua itself.
impl From<Failure> for mlua::Error {
    fn from(failure: Failure) -> Self {
        Self::runtime(failure.error)
    }
}

/// A list of messages.
pub fn messages(lua: &Lua, list: &[Diagnostic]) -> mlua::Result<Table> {
    let tables = list.iter().map(|own| message(lua, own));
    lua.create_sequence_from(tables.collect::<mlua::Result<Vec<_>>>()?)
}

fn message(lua: &Lua, own: &Diagnostic) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.raw_set("severity", severity(own))?;
    table.raw_set("code", own.code.as_deref())?;
    table.raw_set("message", own.message.as_str())?;
    table.raw_set("help", own.help.as_deref())?;
    table.raw_set("excerpt", own.excerpt.as_deref())?;
    table.raw_set("text", readable(own))?;
    let places = lua.create_table()?;
    for (origin, text) in &own.labels {
        let place = lua.create_table()?;
        set_place(&place, origin)?;
        place.raw_set("text", text.as_str())?;
        places.raw_push(place)?;
    }
    table.raw_set("places", places)?;
    Ok(table)
}

/// Adds file, line and column, or what a generated part expresses.
pub fn set_place(table: &Table, origin: &Origin) -> mlua::Result<()> {
    match origin {
        Origin::Source { file, line, column } => {
            table.raw_set("file", &**file)?;
            table.raw_set("line", *line)?;
            table.raw_set("column", *column)
        }
        Origin::Generated { .. } => table.raw_set("generated", origin.to_string()),
    }
}
