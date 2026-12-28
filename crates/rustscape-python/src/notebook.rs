//! What objects look like in a notebook. `python/rustscape/_notebook.py` draws it.

use pyo3::call::PyCallArgs;
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use rustscape::Diagnostic;
use rustscape::diagram::Diagram;
use rustscape::results::Selection;
use rustscape::session::{Channel, Error, Outcome, Simulation, ViewOptions};

use crate::data::channels;
use crate::error::raise;

/// The most bytes of a motion that nobody asked for in another size.
pub const LIMIT: usize = 2_000_000;
/// What a cell has around the page: the frame and the notes.
const FRAME: usize = 4000;

/// Calls a function of `_live.py`.
pub fn live<'py>(
    py: Python<'py>,
    function: &str,
    arguments: impl PyCallArgs<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    py.import("rustscape._live")?.getattr(function)?.call1(arguments)
}

/// Calls a function of `_notebook.py`.
pub fn call<'py>(
    py: Python<'py>,
    function: &str,
    arguments: impl PyCallArgs<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    static MODULE: PyOnceLock<Py<PyModule>> = PyOnceLock::new();
    let load = || py.import("rustscape._notebook").map(Bound::unbind);
    MODULE.get_or_try_init(py, load)?.bind(py).getattr(function)?.call1(arguments)
}

/// A diagram as a `Figure`.
pub fn figure<'py>(
    py: Python<'py>,
    name: &str,
    diagram: Outcome<Diagram>,
) -> PyResult<Bound<'py, PyAny>> {
    let diagram = diagram.map_err(|error| raise(py, &error))?;
    call(py, "Figure", (name, diagram.adaptive_svg()))
}

/// What a cell shows of a model: its diagram, or what is in it if there is none.
pub fn model<'py>(
    py: Python<'py>,
    name: &str,
    diagram: Outcome<Diagram>,
    groups: &[(&str, Vec<Channel>)],
    notes: &[String],
) -> PyResult<Bound<'py, PyAny>> {
    let svg = diagram.ok().filter(|own| !own.is_empty()).map(|own| own.adaptive_svg());
    let groups = groups.iter().map(|(kind, list)| Ok((*kind, channels(py, list)?)));
    call(py, "show_model", (name, svg, groups.collect::<PyResult<Vec<_>>>()?, notes))
}

/// The names that match patterns, or `None` without patterns.
pub fn chosen(
    py: Python<'_>,
    patterns: Option<&[String]>,
    names: &[&str],
) -> PyResult<Option<Vec<String>>> {
    let Some(patterns) = patterns else { return Ok(None) };
    let patterns: Vec<&str> = patterns.iter().map(String::as_str).collect();
    let chosen =
        Selection::new(&patterns).choose(names).map_err(|error| raise(py, &error.into()))?;
    Ok(Some(chosen.into_iter().map(str::to_owned).collect()))
}

/// How long a page is as an attribute.
fn quoted(page: &str) -> usize {
    let more = |byte| match byte {
        b'"' | b'\'' => 5,
        b'&' => 4,
        b'<' | b'>' => 3,
        _ => 0,
    };
    page.len() + page.bytes().map(more).sum::<usize>()
}

/// The error for a motion that needs more than `limit` bytes, with a limit that is
/// enough. `None` if no limit is, because something else is wrong.
fn too_large(run: &Simulation, options: &ViewOptions, limit: usize) -> Option<Error> {
    let mut enough = limit.max(1 << 14);
    loop {
        enough = enough.checked_mul(2)?;
        match fitting(run, options, enough) {
            Ok(_) => break,
            Err(error) if error.code() == "too-large" => {}
            Err(_) => return None,
        }
    }
    let text = format!("the motion does not fit into {limit} bytes, but into {enough}");
    let help = "allow more with `limit`, or plot fewer variables";
    Some(Diagnostic::error("too-large", text).help(help).into())
}

/// The page with a motion and what was left out of it, so that its cell has at
/// most `limit` bytes.
fn fitting(
    run: &Simulation,
    options: &ViewOptions,
    limit: usize,
) -> Outcome<(String, Vec<String>)> {
    let mut room = limit.saturating_sub(FRAME);
    loop {
        let own = run.view_within(options, room)?;
        let excess = (quoted(&own.page) + FRAME).saturating_sub(limit);
        if excess == 0 {
            return Ok((own.page, own.left_out));
        }
        // Smaller pages have fewer signs that need more room, and in the end there
        // is an error.
        room = room.min(own.page.len()).saturating_sub(excess);
    }
}

/// The page with a motion and what was left out of it, so that its cell has at
/// most `limit` bytes. An error says which limit is enough.
pub fn page(
    run: &Simulation,
    options: &ViewOptions,
    limit: usize,
) -> Outcome<(String, Vec<String>)> {
    fitting(run, options, limit).map_err(|error| {
        let advice =
            if error.code() == "too-large" { too_large(run, options, limit) } else { None };
        advice.unwrap_or(error)
    })
}
