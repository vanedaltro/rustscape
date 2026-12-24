//! Lists of names, variables and functions, and matrices.

use std::ffi::CString;

use rustscape::session::{Channel, Matrix, Outcome, Signature};

use crate::foreign::{Give, In, Numbers, Out, OutText, RecordOut, Text};
use crate::object::Opaque;
use crate::status::{c_text, call, invalid, rustscape_status};

/// An entry of a list, or an error that says how many there are.
pub fn entry<'a, T>(list: &'a [T], index: usize, what: &str) -> Outcome<&'a T> {
    list.get(index).ok_or_else(|| {
        let count = list.len();
        invalid(format!("there is no {what} with index {index}; there are {count}"))
    })
}

/// Texts for C from a list.
pub fn texts<'a>(list: impl IntoIterator<Item = &'a String>) -> Vec<CString> {
    list.into_iter().map(|text| c_text(text)).collect()
}

/// A list of names.
pub struct rustscape_names {
    _private: [u8; 0],
}

impl Opaque for rustscape_names {
    type Value = Vec<CString>;
    const NAME: &'static str = "list of names";
}

/// Gives the number of names.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_names_count(
    names: In<rustscape_names>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(names.get()?.len(), "count"))
}

/// Gives a name, which belongs to the list. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_names_get(
    names: In<rustscape_names>,
    index: usize,
    name: OutText,
) -> rustscape_status {
    call(|| name.put(entry(&names.get()?, index, "name")?, "name"))
}

/// Releases a list of names.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_names_release(names: Give<rustscape_names>) -> rustscape_status {
    call(|| names.release())
}

/// A list of variables, inputs or parameters.
pub struct rustscape_channels {
    _private: [u8; 0],
}

/// The texts of a variable for C.
#[derive(Debug)]
pub struct Named {
    name: CString,
    unit: CString,
    si_unit: CString,
}

impl Opaque for rustscape_channels {
    type Value = Vec<Named>;
    const NAME: &'static str = "list of variables";
}

/// Prepares variables for C.
pub fn channels(list: &[Channel]) -> Vec<Named> {
    let convert = |own: &Channel| Named {
        name: c_text(&own.name),
        unit: c_text(&own.unit),
        si_unit: c_text(&own.si_unit),
    };
    list.iter().map(convert).collect()
}

/// A variable, input or parameter. Set `size` before asking for it. The texts
/// belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_channel {
    /// The size of this struct.
    pub size: usize,
    /// Its full name, such as `motor.i`.
    pub name: Text,
    /// The unit that it was declared with.
    pub unit: Text,
    /// The SI unit, in which all numbers without a unit are.
    pub si_unit: Text,
}

/// Gives the number of variables.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_channels_count(
    channels: In<rustscape_channels>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(channels.get()?.len(), "count"))
}

/// Gives a variable. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_channels_get(
    channels: In<rustscape_channels>,
    index: usize,
    channel: RecordOut<rustscape_channel>,
) -> rustscape_status {
    call(|| {
        let list = channels.get()?;
        let own = entry(&list, index, "variable")?;
        let (name, unit) = (Text::of(&own.name), Text::of(&own.unit));
        let parts = rustscape_channel { size: 0, name, unit, si_unit: Text::of(&own.si_unit) };
        channel.put(&parts, "channel")
    })
}

/// Releases a list of variables.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_channels_release(
    channels: Give<rustscape_channels>,
) -> rustscape_status {
    call(|| channels.release())
}

/// A list of functions that the program must supply.
pub struct rustscape_signatures {
    _private: [u8; 0],
}

/// The texts of a function for C.
#[derive(Debug)]
pub struct Described {
    name: CString,
    arguments: Vec<CString>,
    result: CString,
}

impl Opaque for rustscape_signatures {
    type Value = Vec<Described>;
    const NAME: &'static str = "list of functions";
}

/// Prepares functions for C.
pub fn signatures(list: &[Signature]) -> Vec<Described> {
    let convert = |own: &Signature| Described {
        name: c_text(&own.name),
        arguments: texts(&own.arguments),
        result: c_text(&own.result),
    };
    list.iter().map(convert).collect()
}

/// A function that the equations of a model call. Set `size` before asking for
/// it. The texts belong to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_signature {
    /// The size of this struct.
    pub size: usize,
    /// Its name.
    pub name: Text,
    /// How many arguments it has.
    pub argument_count: usize,
    /// The SI unit of its result.
    pub result: Text,
}

/// Gives the number of functions.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_signatures_count(
    signatures: In<rustscape_signatures>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(signatures.get()?.len(), "count"))
}

/// Gives a function. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_signatures_get(
    signatures: In<rustscape_signatures>,
    index: usize,
    signature: RecordOut<rustscape_signature>,
) -> rustscape_status {
    call(|| {
        let list = signatures.get()?;
        let own = entry(&list, index, "function")?;
        let (name, argument_count) = (Text::of(&own.name), own.arguments.len());
        let result = Text::of(&own.result);
        let parts = rustscape_signature { size: 0, name, argument_count, result };
        signature.put(&parts, "signature")
    })
}

/// Gives the SI unit of an argument of a function.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_signatures_argument(
    signatures: In<rustscape_signatures>,
    index: usize,
    position: usize,
    unit: OutText,
) -> rustscape_status {
    call(|| {
        let list = signatures.get()?;
        let own = entry(&list, index, "function")?;
        unit.put(entry(&own.arguments, position, "argument")?, "unit")
    })
}

/// Releases a list of functions.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_signatures_release(
    signatures: Give<rustscape_signatures>,
) -> rustscape_status {
    call(|| signatures.release())
}

/// A matrix. Set `size` before asking for it. The numbers belong to the object
/// that was asked.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_matrix {
    /// The size of this struct.
    pub size: usize,
    /// Number of rows.
    pub rows: usize,
    /// Number of columns.
    pub columns: usize,
    /// All entries, one row after another.
    pub values: Numbers,
}

/// Prepares a matrix for C.
pub fn matrix(own: &Matrix) -> rustscape_matrix {
    let (rows, columns) = (own.rows, own.columns);
    rustscape_matrix { size: 0, rows, columns, values: Numbers::of(&own.values) }
}
