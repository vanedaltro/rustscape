//! Analyses of SPICE netlists.

use std::path::PathBuf;

use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::session::{self, Computed, NetlistAnalysis, NetlistOptions, Options, dialect};

use crate::compiled::Choices;
use crate::data::array;
use crate::error::{messages, raise, refuse};
use crate::functions::Owned;
use crate::notebook;
use crate::project::{Model, pairs};
use crate::results::Results;
use crate::running::computed;
use crate::simulation::Simulation;

/// A circuit from a SPICE netlist, which says itself what to compute.
///
/// The voltage of the node `out` has the name `out.v`, and the current through
/// `r1` is `r1.i`. To use subcircuits as parts of models, add the file to a
/// `Project` instead.
///
/// Args:
///     path: The file.
///     dialect: The program that it was written for: `ngspice`, `ltspice` or
///         `pspice`.
///     libraries: Directories from which files may be included, besides that of
///         the netlist.
///     parameters: Other values for parameters of the circuit, such as
///         `{"r": "4.7k"}`. `temp` is the temperature in degrees Celsius.
#[pyclass(module = "rustscape", frozen)]
pub struct Netlist(session::Netlist);

fn reading(
    py: Python<'_>,
    dialect: &str,
    libraries: Vec<PathBuf>,
    parameters: Option<&Bound<'_, PyAny>>,
) -> PyResult<NetlistOptions> {
    let dialect = self::dialect(dialect).map_err(|error| raise(py, &error))?;
    Ok(NetlistOptions { dialect, libraries, parameters: pairs(parameters)? })
}

impl Netlist {
    fn analysis(&self, py: Python<'_>, index: usize) -> PyResult<&NetlistAnalysis> {
        let all = self.0.analyses();
        let count = all.len();
        let text = || format!("there is no analysis {index}; there are {count}");
        all.get(index).ok_or_else(|| refuse(py, "invalid-argument", text()))
    }
}

#[pymethods]
impl Netlist {
    #[new]
    #[pyo3(signature = (path, *, dialect="ngspice", libraries=Vec::new(), parameters=None))]
    #[pyo3(text_signature = "(path, *, dialect='ngspice', libraries=(), parameters=None)")]
    fn new(
        py: Python<'_>,
        path: PathBuf,
        dialect: &str,
        libraries: Vec<PathBuf>,
        parameters: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let options = reading(py, dialect, libraries, parameters)?;
        let own = computed(py, || session::Netlist::open(path, &options))?;
        own.map(Self).map_err(|error| raise(py, &error))
    }

    /// Reads a netlist from a text. `name` stands for its path in messages.
    #[staticmethod]
    #[pyo3(signature = (name, text, *, dialect="ngspice", libraries=Vec::new(), parameters=None))]
    #[pyo3(text_signature = "(name, text, *, dialect='ngspice', libraries=(), parameters=None)")]
    fn from_text(
        py: Python<'_>,
        name: &str,
        text: &str,
        dialect: &str,
        libraries: Vec<PathBuf>,
        parameters: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let options = reading(py, dialect, libraries, parameters)?;
        let own = computed(py, || session::Netlist::from_text(name, text, &options))?;
        own.map(Self).map_err(|error| raise(py, &error))
    }

    /// The first line.
    #[getter]
    fn title(&self) -> &str {
        self.0.title()
    }

    /// What was ignored or is probably wrong.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.0.warnings())
    }

    /// What the netlist asks to compute, in its order: `op`, `dc`, `ac` or `tran`
    /// for each analysis. Methods take the position in this list.
    #[getter]
    fn analyses(&self) -> Vec<&'static str> {
        self.0.analyses().iter().map(NetlistAnalysis::name).collect()
    }

    /// The circuit as a model for other uses. The waveforms of its sources count
    /// if the analysis is `tran`, otherwise their constant values.
    fn model(&self, py: Python<'_>, analysis: usize) -> PyResult<Model> {
        let analysis = self.analysis(py, analysis)?;
        let model = computed(py, || self.0.model(analysis))?;
        model.map(Model::new).map_err(|error| raise(py, &error))
    }

    /// Computes the analysis with this position.
    ///
    /// Args:
    ///     analysis: The position in `analyses`.
    ///     rtol: Error allowed relative to the value of a variable. Without it, the
    ///         netlist decides.
    ///     atol: Error allowed relative to the typical size of a variable.
    ///     record: Patterns of variables; `**`, which means all, if not given.
    ///     without: Patterns of variables that are not wanted.
    ///
    /// Returns a `NetlistTable` for `op`, `dc` and `ac`, and `Results` for `tran`.
    /// `simulate` gives more control over the latter.
    #[pyo3(signature = (analysis, *, rtol=None, atol=None, record=None, without=Vec::new()))]
    #[pyo3(text_signature = "($self, analysis, *, rtol=None, atol=None, record=None, without=())")]
    fn run<'py>(
        &self,
        py: Python<'py>,
        analysis: usize,
        rtol: Option<f64>,
        atol: Option<f64>,
        record: Option<Vec<String>>,
        without: Vec<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let analysis = self.analysis(py, analysis)?;
        let mut options = self.0.completed(analysis, Options { without, ..Options::default() });
        options.rtol = rtol.unwrap_or(options.rtol);
        options.atol = atol.unwrap_or(options.atol);
        options.record = record.unwrap_or(options.record);
        let found = computed(py, || self.0.run(analysis, &options))?;
        match found.map_err(|error| raise(py, &error))? {
            Computed::Table(own) => Ok(Bound::new(py, NetlistTable(own))?.into_any()),
            Computed::Run(own) => Ok(Bound::new(py, Results(own))?.into_any()),
            _ => Err(refuse(py, "invalid-request", "this analysis has an unknown result")),
        }
    }

    /// Prepares the run of an analysis `tran`, which `Simulation.run` completes. It
    /// stands where its results begin, and ends where the netlist says. The options
    /// are those of `CompiledModel.simulate`; what is not given is as the netlist
    /// asks for.
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    #[pyo3(signature = (
        analysis, *, rtol=None, atol=None, method="bdf", max_step=None, record=None,
        without=Vec::new(), interval=None, events=false, conserve_impulses=false, energy=false,
        memory_limit=None, threads=1
    ))]
    #[pyo3(text_signature = "($self, analysis, *, rtol=None, atol=None, method='bdf', \
        max_step=None, record=None, without=(), interval=None, events=False, \
        conserve_impulses=False, energy=False, memory_limit=None, threads=1)")]
    fn simulate(
        &self,
        py: Python<'_>,
        analysis: usize,
        rtol: Option<f64>,
        atol: Option<f64>,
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
        let analysis = self.analysis(py, analysis)?;
        let given = Options {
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
        let mut options = self.0.completed(analysis, given);
        options.rtol = rtol.unwrap_or(options.rtol);
        options.atol = atol.unwrap_or(options.atol);
        let run = computed(py, || self.0.simulate(analysis, &options))?;
        Ok(Simulation::new(run.map_err(|error| raise(py, &error))?, Owned::default()))
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Netlist {:?} with {}>", self.0.title(), self.analyses().join(", "))
    }
}

/// The result of an analysis `op`, `dc` or `ac`, in columns of the same length.
///
/// `table["out.v"]` is a column. The first ones have what was swept: the name of a
/// source, or `frequency`. A complex value has the columns `out.v.re` and
/// `out.v.im`.
#[pyclass(module = "rustscape", frozen)]
pub struct NetlistTable(session::Table);

#[pymethods]
impl NetlistTable {
    /// The names of the columns.
    #[getter]
    fn names(&self) -> Vec<&str> {
        self.0.columns.iter().map(|own| &*own.name).collect()
    }

    /// The unit of each column by its name.
    #[getter]
    fn units<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let units = PyDict::new(py);
        self.0.columns.iter().try_for_each(|own| units.set_item(&own.name, &own.unit))?;
        Ok(units)
    }

    /// What looked suspicious during the analysis.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.0.warnings)
    }

    /// Curves over the first column, as a `Figure`. A complex value is shown with its
    /// size and its angle.
    ///
    /// Args:
    ///     variables: Patterns such as `out.*`, for at most 40 curves. Without any, a few
    ///         that change are chosen.
    ///     title: The title.
    #[pyo3(signature = (variables=None, title=None))]
    fn plot<'py>(
        slf: &Bound<'py, Self>,
        variables: Option<Vec<String>>,
        title: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let columns = &slf.get().0.columns;
        let names: Vec<&str> = columns.iter().map(|own| &*own.name).collect();
        let chosen = notebook::chosen(slf.py(), variables.as_deref(), &names)?;
        notebook::call(slf.py(), "plot_table", (slf, chosen, title))
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        notebook::call(slf.py(), "show_table", (slf,))
    }

    /// Writes the table to a file, whose name ends in `.csv`.
    fn save(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        computed(py, || self.0.save(path))?.map_err(|error| raise(py, &error))
    }

    /// The number of values in each column.
    fn __len__(&self) -> usize {
        self.0.len()
    }

    fn __getitem__<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let values = self.0.column(name).map_err(|error| raise(py, &error))?;
        array(py, values.to_vec())
    }

    fn __repr__(&self) -> String {
        let (columns, rows) = (self.0.columns.len(), self.0.len());
        format!("<rustscape.NetlistTable with {columns} columns and {rows} rows>")
    }
}
