//! Errors and messages as Python objects.

use pyo3::exceptions::{PyException, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{IntoPyDict, PyTuple};
use rustscape::session::{Error, readable, severity};
use rustscape::{Diagnostic, Origin};

use crate::data::make;
use crate::exclusive::Refusal;

/// The line of a program in which a part of a model was built, if there is one.
fn line_of(py: Python<'_>, file: &str, line: u32) -> Option<String> {
    let cache = py.import("linecache").ok()?;
    let text: String = cache.call_method1("getline", (file, line)).ok()?.extract().ok()?;
    let text = text.trim_end();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Adds the source line and the column of its first word to a message about a
/// model that was built in Python, which knows only lines.
fn with_line(py: Python<'_>, mut message: Diagnostic) -> Diagnostic {
    if message.excerpt.is_some() {
        return message;
    }
    for (position, (origin, _)) in message.labels.iter_mut().enumerate() {
        let Origin::Source { file, line, column } = origin else { continue };
        if !file.ends_with(".py") && !file.starts_with('<') {
            continue;
        }
        let Some(text) = line_of(py, file, *line) else { continue };
        let margin = text.chars().take_while(|own| own.is_whitespace()).count();
        *column = u32::try_from(margin + 1).unwrap_or(1);
        if position == 0 {
            message.excerpt = Some(text.into());
        }
    }
    message
}

/// A `Message`.
pub fn message<'py>(py: Python<'py>, own: &Diagnostic) -> PyResult<Bound<'py, PyAny>> {
    let own = with_line(py, own.clone());
    let place = |(origin, text): &(Origin, String)| match origin {
        Origin::Source { file, line, column } => make(py, "Place", (text, &**file, *line, *column)),
        Origin::Generated { .. } => {
            make(py, "Place", (format!("{origin}: {text}"), py.None(), py.None(), py.None()))
        }
    };
    let places = own.labels.iter().map(place).collect::<PyResult<Vec<_>>>()?;
    let fields = (
        severity(&own),
        own.code.as_deref(),
        &own.message,
        PyTuple::new(py, places)?,
        own.excerpt.as_deref(),
        own.help.as_deref(),
        readable(&own),
    );
    make(py, "Message", fields)
}

/// A list of `Message`.
pub fn messages<'py>(py: Python<'py>, list: &[Diagnostic]) -> PyResult<Vec<Bound<'py, PyAny>>> {
    list.iter().map(|own| message(py, own)).collect()
}

/// The exception of a function of the program, if one is behind an error.
fn original(py: Python<'_>, error: &Error) -> Option<PyErr> {
    error.original::<PyErr>().map(|own| own.clone_ref(py))
}

fn build(py: Python<'_>, error: &Error) -> PyResult<PyErr> {
    let original = original(py, error);
    if let Some(own) = &original
        && !own.is_instance_of::<PyException>(py)
    {
        // `KeyboardInterrupt` and `SystemExit` are not for `except Exception`.
        return Ok(own.clone_ref(py));
    }
    let list = error.messages().iter().map(|own| with_line(py, own.clone())).collect();
    let (explained, time): (Vec<Diagnostic>, _) = (list, error.time());
    let error = Error::from(explained);
    let original = original.map(|own| own.into_value(py));
    let fields = [
        ("code", error.code().into_pyobject(py)?.into_any()),
        ("message", error.message().into_pyobject(py)?.into_any()),
        ("file", error.file().into_pyobject(py)?.into_any()),
        ("line", error.line().into_pyobject(py)?.into_any()),
        ("column", error.column().into_pyobject(py)?.into_any()),
        ("help", error.help().into_pyobject(py)?.into_any()),
        ("time", time.into_pyobject(py)?.into_any()),
        ("original", original.as_ref().into_pyobject(py)?.into_any()),
        ("messages", PyTuple::new(py, messages(py, error.messages())?)?.into_any()),
    ];
    let class = py.import("rustscape._error")?.getattr("Error")?;
    let made = class.call((error.to_string(),), Some(&fields.into_py_dict(py)?))?;
    if let Some(original) = original {
        made.setattr("__cause__", original)?;
    }
    Ok(PyErr::from_value(made))
}

/// The exception for an error.
pub fn raise(py: Python<'_>, error: &Error) -> PyErr {
    build(py, error).unwrap_or_else(|problem| problem)
}

/// The exception for something that the engine does not know about.
pub fn refuse(py: Python<'_>, code: &'static str, text: impl Into<String>) -> PyErr {
    raise(py, &Error::from(Diagnostic::error(code, text)))
}

/// The exception for a panic.
pub fn panicked(py: Python<'_>) -> PyErr {
    let message = Diagnostic::error("internal", "a mistake in rustscape stopped this operation")
        .help("please report it with the model and the program");
    raise(py, &Error::from(message))
}

/// The exception for an object that cannot be used.
pub fn unusable(py: Python<'_>, what: &str, refusal: Refusal) -> PyErr {
    match refusal {
        Refusal::Busy => {
            let text = format!(
                "this {what} is in use by another thread, or by the call that asked this function"
            );
            refuse(py, "invalid-request", text)
        }
        Refusal::Broken => {
            let text = format!("this {what} cannot be used after an internal error");
            refuse(py, "internal", text)
        }
        Refusal::Panicked => panicked(py),
    }
}

/// Checks that something can be called.
pub fn check_callable(name: &str, function: &Bound<'_, PyAny>) -> PyResult<()> {
    if function.is_callable() {
        return Ok(());
    }
    let kind = function.get_type().name()?.to_string();
    Err(PyTypeError::new_err(format!("`{name}` must be a function, not {kind}")))
}
