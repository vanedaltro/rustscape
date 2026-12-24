//! Building models in Python.
//!
//! These objects do the same as the builders of `rustscape-ir`. Every part of a
//! model remembers the line of the program that made it, so messages about the
//! model point there.

mod component;
mod expr;
mod library;

use std::sync::atomic::{AtomicU64, Ordering};

pub use component::{Child, Component, Definition, Node};
pub use expr::{Expr, array, quantity, time};
pub use library::{Domain, Function, Library, Table};
use pyo3::prelude::*;
use rustscape::{Diagnostic, Origin, Shape};

use crate::error::refuse;

/// Tells libraries and components apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity(u64);

impl Identity {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    /// Fails if something belongs elsewhere. The engine has only numbers for
    /// it, which would mean something else here.
    fn check(self, py: Python<'_>, other: Self, what: &str, place: &str) -> PyResult<()> {
        if self == other {
            return Ok(());
        }
        Err(refuse(py, "foreign-name", format!("this {what} belongs to another {place}")))
    }
}

/// The line of the program outside this package that is being executed.
fn here(py: Python<'_>) -> PyResult<Origin> {
    let mut frame = py.import("sys")?.call_method0("_getframe")?;
    loop {
        let module = frame.getattr("f_globals")?.call_method1("get", ("__name__",))?;
        let is_own = module.extract::<String>().is_ok_and(|name| name.starts_with("rustscape."));
        let outer = frame.getattr("f_back")?;
        if !is_own || outer.is_none() {
            break;
        }
        frame = outer;
    }
    let file: String = frame.getattr("f_code")?.getattr("co_filename")?.extract()?;
    let line = frame.getattr("f_lineno")?.extract().unwrap_or(1);
    Ok(Origin::Source { file: file.into(), line, column: 1 })
}

fn built<T>(py: Python<'_>, result: Result<T, Diagnostic>) -> PyResult<T> {
    result.map_err(|error| crate::error::raise(py, &error.into()))
}

/// A unit with a size: `"V"` or `("V", 3)` or `("V", (3, 2))`.
struct Sized {
    unit: String,
    shape: Shape,
}

/// A size: a number of rows, or rows and columns.
struct Size(Shape);

impl<'py> FromPyObject<'_, 'py> for Size {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(rows) = object.extract::<u32>() {
            return Ok(Self(Shape::vector(rows)));
        }
        let (rows, columns) = object.extract()?;
        Ok(Self(Shape { rows, columns }))
    }
}

impl<'py> FromPyObject<'_, 'py> for Sized {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(unit) = object.extract::<String>() {
            return Ok(Self { unit, shape: Shape::SCALAR });
        }
        let (unit, Size(shape)) = object.extract()?;
        Ok(Self { unit, shape })
    }
}

/// Finds a choice by its name.
fn choose<T: Copy>(py: Python<'_>, what: &str, name: &str, list: &[(&str, T)]) -> PyResult<T> {
    list.iter().find(|(own, _)| *own == name).map(|(_, value)| *value).ok_or_else(|| {
        let known: Vec<String> = list.iter().map(|(own, _)| format!("`{own}`")).collect();
        let text = format!("there is no {what} `{name}`; there are {}", known.join(", "));
        refuse(py, "invalid-argument", text)
    })
}
