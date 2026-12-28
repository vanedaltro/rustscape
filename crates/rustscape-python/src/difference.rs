//! Differences between two versions of a model.

use pyo3::prelude::*;
use rustscape::session;

/// What differs between two versions of a model, from `Project.difference`. As a
/// text, it is what the command `rustscape diff` shows, and in a notebook the
/// picture.
#[pyclass(module = "rustscape", frozen)]
pub struct Comparison(pub session::Comparison);

#[pymethods]
impl Comparison {
    /// Whether both versions are the same model. Parts can still stand at other
    /// places in the picture.
    #[getter]
    fn same(&self) -> bool {
        self.0.is_same()
    }

    /// The differences in words.
    fn to_text(&self) -> String {
        self.0.to_text()
    }

    /// What `rustscape diff --format json` writes. `json.loads` makes plain values
    /// of it.
    fn to_json(&self) -> String {
        self.0.to_json()
    }

    /// Both versions in one picture, as SVG.
    ///
    /// Args:
    ///     adaptive: Whether it also has colours for dark pages.
    #[pyo3(signature = (*, adaptive=true))]
    fn svg(&self, adaptive: bool) -> String {
        if adaptive { self.0.adaptive_svg() } else { self.0.svg() }
    }

    #[pyo3(name = "_repr_svg_")]
    fn shown(&self) -> String {
        self.0.svg()
    }

    fn __str__(&self) -> String {
        self.0.to_text()
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Comparison with {} differences>", self.0.count())
    }
}
