//! Faults of parts and connections, and studies that compare them.

use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::results::ExportUnits;
use rustscape::session;

use crate::data::{channels, make};
use crate::error::raise;
use crate::notebook;
use crate::results::{Results, export_units};

/// The faults that parts state as a list of `Fault`.
pub fn stated(py: Python<'_>, faults: Vec<session::Fault>) -> PyResult<Vec<Bound<'_, PyAny>>> {
    let parameter = |(name, value, text)| make(py, "FaultParameter", (name, value, text));
    let fault = |own: session::Fault| {
        let parameters = own.parameters.into_iter().map(parameter).collect::<PyResult<Vec<_>>>()?;
        make(py, "Fault", (own.name, own.description, own.grows, parameters))
    };
    faults.into_iter().map(fault).collect()
}

/// When faults began and ended as a list of `FaultChange`.
pub fn changes<'py>(
    py: Python<'py>,
    changes: &[session::FaultChange],
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    changes.iter().map(|own| make(py, "FaultChange", (&own.fault, own.time, own.began))).collect()
}

/// The healthy run of a model and those with faults, from
/// `Project.fault_study`. As a text, it is a table for people.
#[pyclass(module = "rustscape", frozen)]
pub struct FaultTable(pub session::FaultTable);

#[pymethods]
impl FaultTable {
    /// What the table shows of each run, as a list of `Channel`.
    #[getter]
    fn outputs<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.outputs)
    }

    /// The runs as a list of `FaultCase`, the healthy one first and the others in
    /// the order in which they were given.
    #[getter]
    fn cases<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.0.cases.iter().map(|own| self.case(py, own)).collect()
    }

    /// The text of a file in CSV. `units` is `declared` for the units of the
    /// model, or `si`.
    #[pyo3(signature = (units="declared"))]
    fn to_csv(&self, py: Python<'_>, units: &str) -> PyResult<String> {
        Ok(self.0.to_csv(export_units(py, units)?))
    }

    /// The text of a file in JSON, with units as for `to_csv`.
    #[pyo3(signature = (units="declared"))]
    fn to_json(&self, py: Python<'_>, units: &str) -> PyResult<String> {
        Ok(self.0.to_json(export_units(py, units)?))
    }

    /// A table for people with short numbers, with units as for `to_csv`.
    #[pyo3(signature = (units="declared"))]
    fn to_text(&self, py: Python<'_>, units: &str) -> PyResult<String> {
        Ok(self.0.to_text(export_units(py, units)?))
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        notebook::call(slf.py(), "show_faults", (slf,))
    }

    fn __len__(&self) -> usize {
        self.0.cases.len()
    }

    fn __str__(&self) -> String {
        self.0.to_text(ExportUnits::Declared)
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.FaultTable with {} runs>", self.0.cases.len())
    }
}

impl FaultTable {
    fn case<'py>(&self, py: Python<'py>, own: &session::FaultCase) -> PyResult<Bound<'py, PyAny>> {
        let values = own.values().map(|values| {
            let ends = PyDict::new(py);
            let mut pairs = self.0.outputs.iter().zip(values);
            pairs.try_for_each(|(own, value)| ends.set_item(&own.name, value)).map(|()| ends)
        });
        let happened = changes(py, &own.changes)?;
        let error = own.error().map(|error| raise(py, error).into_value(py));
        let fields = (
            &own.faults,
            own.status(),
            values.transpose()?,
            own.began(),
            own.ended(),
            happened,
            own.results.clone().map(Results),
            error,
        );
        make(py, "FaultCase", fields)
    }
}
