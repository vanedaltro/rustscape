//! Models that are ready to run.

use pyo3::prelude::*;
use pyo3::types::PyTuple;
use rustscape::session;
use rustscape::session::{Options, method};

use crate::data::{channels, make};
use crate::error::{messages, raise};
use crate::functions::Owned;
use crate::notebook;
use crate::running::computed;
use crate::simulation::Simulation;

/// The options of a run that need more than a copy.
pub struct Choices<'a> {
    pub method: &'a str,
    pub record: Option<Vec<String>>,
}

impl Choices<'_> {
    /// The usual options with these.
    pub fn read(self, py: Python<'_>) -> PyResult<Options> {
        let mut options = Options::default();
        options.method = method(self.method).map_err(|error| raise(py, &error))?;
        options.record = self.record.unwrap_or(options.record);
        Ok(options)
    }
}

/// A model prepared for running. It never changes, and any number of threads
/// can use it at once.
#[pyclass(module = "rustscape", frozen)]
pub struct CompiledModel(pub session::CompiledModel);

#[pymethods]
impl CompiledModel {
    /// The name of the component.
    #[getter]
    fn name(&self) -> &str {
        self.0.name()
    }

    /// The inputs as a list of `Channel`.
    #[getter]
    fn inputs<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.inputs())
    }

    /// The parameters that can change without compiling again.
    #[getter]
    fn parameters<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.parameters())
    }

    /// Everything that a run computes, with derivatives such as `der(x)`.
    #[getter]
    fn variables<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.variables())
    }

    /// The functions that the program must supply, as a list of `Signature`.
    #[getter]
    fn functions<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let signature = |own: &session::Signature| {
            make(py, "Signature", (&own.name, PyTuple::new(py, &own.arguments)?, &own.result))
        };
        self.0.functions().iter().map(signature).collect()
    }

    /// The parts of the model and the connections between them, as a `Figure`.
    /// Chosen faults are not in it.
    ///
    /// Args:
    ///     levels: How many levels of parts within parts to show.
    #[pyo3(signature = (levels=1))]
    fn diagram<'py>(&self, py: Python<'py>, levels: usize) -> PyResult<Bound<'py, PyAny>> {
        let diagram = computed(py, || self.0.diagram(levels))?;
        notebook::figure(py, self.0.name(), diagram)
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    pub fn shown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let diagram = computed(py, || self.0.diagram(1))?;
        let groups = [
            ("input", self.0.inputs()),
            ("adjustable parameter", self.0.parameters()),
            ("variable", self.0.variables()),
        ];
        notebook::model(py, self.0.name(), diagram, &groups, &[])
    }

    /// Solves for the start of a run, which finds missing equations. Returns
    /// warnings.
    fn check<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let found = computed(py, || self.0.check())?;
        messages(py, &found.map_err(|error| raise(py, &error))?)
    }

    /// Converts a value of something in the model from a unit to SI units.
    fn to_si(&self, py: Python<'_>, name: &str, value: f64, unit: &str) -> PyResult<f64> {
        self.0.to_si(name, value, unit).map_err(|error| raise(py, &error))
    }

    /// Converts a value of something in the model from SI units to a unit.
    #[allow(clippy::wrong_self_convention, reason = "the name is that of all languages")]
    fn from_si(&self, py: Python<'_>, name: &str, value: f64, unit: &str) -> PyResult<f64> {
        self.0.from_si(name, value, unit).map_err(|error| raise(py, &error))
    }

    /// Prepares a run. Nothing is computed until it starts. All times are in
    /// seconds.
    ///
    /// Args:
    ///     stop: How long a complete run is.
    ///     rtol: Error allowed relative to the value of a variable.
    ///     atol: Error allowed relative to the typical size of a variable.
    ///     method: `bdf`, `bdf1` to `bdf5`, `trapezoidal` or `backward-euler`.
    ///     max_step: Longest step of the solver; `stop`/50 if it is not given.
    ///     record: Patterns of variables to record; `**`, which means all, if not
    ///         given.
    ///     without: Patterns of variables not to record.
    ///     interval: Record at multiples of this time instead of after each step.
    ///     events: With `interval`, also record just before and after events.
    ///     conserve_impulses: Keep momentum and charge when states jump.
    ///     energy: Keep energy accounts.
    ///     memory_limit: Bytes that recorded values may use before older ones
    ///         move to a file and can only be copied.
    ///     threads: How many threads compute the steps of a large network, 0 for one
    ///         on each processor. The results are the same for every number.
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        *, stop=10.0, rtol=1e-6, atol=1e-9, method="bdf", max_step=None, record=None,
        without=Vec::new(), interval=None, events=false, conserve_impulses=false, energy=false,
        memory_limit=None, threads=1
    ))]
    #[pyo3(text_signature = "($self, *, stop=10.0, rtol=1e-06, atol=1e-09, method='bdf', \
        max_step=None, record=None, without=(), interval=None, events=False, \
        conserve_impulses=False, energy=False, memory_limit=None, threads=1)")]
    fn simulate(
        &self,
        py: Python<'_>,
        stop: f64,
        rtol: f64,
        atol: f64,
        method: &str,
        max_step: Option<f64>,
        record: Option<Vec<String>>,
        without: Vec<String>,
        interval: Option<f64>,
        events: bool,
        conserve_impulses: bool,
        energy: bool,
        memory_limit: Option<usize>,
        threads: usize,
    ) -> PyResult<Simulation> {
        let options = Options {
            stop,
            rtol,
            atol,
            max_step,
            without,
            interval,
            events,
            conserve_impulses,
            energy,
            memory_limit,
            threads,
            ..Choices { method, record }.read(py)?
        };
        let run = computed(py, || self.0.simulate(&options))?;
        Ok(Simulation::new(run.map_err(|error| raise(py, &error))?, Owned::default()))
    }

    fn __repr__(&self) -> String {
        let count = self.0.variables().len();
        format!("<rustscape.CompiledModel {} with {count} variables>", self.0.name())
    }
}
