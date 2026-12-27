//! Recorded values.

use std::os::raw::c_int;
use std::path::PathBuf;

use pyo3::ffi;
use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::results::ExportUnits;
use rustscape::session;
use rustscape::session::Outcome;

use crate::data::{Floats, array, channels, make, view};
use crate::error::{raise, refuse};
use crate::notebook;
use crate::running::computed;

/// Where the numbers of an array are.
pub enum Source {
    Times(session::Results),
    Column(session::Results, usize),
    Own(Vec<f64>),
}

/// Numbers that NumPy reads where they are. Its arrays keep this object alive,
/// and with it the results.
#[pyclass(module = "rustscape._native", frozen)]
pub struct Numbers(Source);

impl Numbers {
    pub fn new(source: Source) -> Self {
        Self(source)
    }

    /// The numbers. They stay at one place because results never change.
    fn values(&self) -> &[f64] {
        match &self.0 {
            Source::Times(own) => own.times().unwrap_or_default(),
            Source::Column(own, index) => own.column_at(*index).unwrap_or_default(),
            Source::Own(values) => values,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.values().is_empty()
    }
}

#[pymethods]
impl Numbers {
    /// The buffer protocol of Python: read-only bytes.
    ///
    /// # Safety
    ///
    /// Python calls this with a valid `view`.
    #[allow(unsafe_code)]
    unsafe fn __getbuffer__(
        slf: Bound<'_, Self>,
        view: *mut ffi::Py_buffer,
        flags: c_int,
    ) -> PyResult<()> {
        let values = slf.get().values();
        // A list in memory is never larger than `isize::MAX` bytes.
        let bytes = isize::try_from(size_of_val(values)).unwrap_or(0);
        let start = values.as_ptr().cast_mut().cast();
        // SAFETY: `view` comes from Python. The memory belongs to `slf`, to
        // which this function adds a reference that ends with the buffer. It
        // neither moves nor changes, because `slf` is frozen and so are results.
        // The buffer is marked as read-only, and Python refuses writing.
        let status = unsafe { ffi::PyBuffer_FillInfo(view, slf.as_ptr(), start, bytes, 1, flags) };
        if status == 0 { Ok(()) } else { Err(PyErr::fetch(slf.py())) }
    }

    fn __len__(&self) -> usize {
        self.values().len()
    }
}

/// The recorded values of a run, with an array for each variable.
///
/// They never change. `results["motor.i"]` is an array in SI units, `times` the
/// array that belongs to it, and `len(results)` its length.
#[pyclass(module = "rustscape", frozen)]
pub struct Results(pub session::Results);

/// Finds the units for exports by name.
/// Units in files by their name.
pub fn export_units(py: Python<'_>, name: &str) -> PyResult<ExportUnits> {
    match name {
        "declared" => Ok(ExportUnits::Declared),
        "si" => Ok(ExportUnits::Si),
        _ => {
            let text = format!("`units` is `declared` or `si`, not `{name}`");
            Err(refuse(py, "invalid-argument", text))
        }
    }
}

impl Results {
    fn done<T>(py: Python<'_>, result: Outcome<T>) -> PyResult<T> {
        result.map_err(|error| raise(py, &error))
    }

    fn is_in_memory(&self) -> bool {
        self.0.times().is_ok()
    }
}

#[pymethods]
impl Results {
    /// The name of the model.
    #[getter]
    fn model(&self) -> &str {
        self.0.model()
    }

    /// The recorded times in seconds, without a copy. At an event, a time occurs
    /// twice or more: the values just before it come first.
    #[getter]
    fn times<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        Self::done(py, self.0.times().map(|_| ()))?;
        view(py, Source::Times(self.0.clone()))
    }

    /// The names and units of the recorded variables as a list of `Channel`.
    #[getter]
    fn columns<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        channels(py, &self.0.columns())
    }

    /// The values of a variable in SI units, without a copy. The array cannot
    /// be written to.
    fn column<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let index = Self::done(py, self.0.index(name))?;
        Self::done(py, self.0.column_at(index).map(|_| ()))?;
        view(py, Source::Column(self.0.clone(), index))
    }

    /// A copy of the values of a variable in a unit, or in SI units without
    /// one. `time` stands for the recorded times.
    #[pyo3(signature = (name, unit=None))]
    fn values<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        unit: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let values = computed(py, || self.0.values(name, unit))?;
        array(py, Self::done(py, values)?)
    }

    /// The nominal frequency in hertz, or `None` if the model was compiled without
    /// `phasor`.
    #[getter]
    fn phasor_frequency(&self) -> Option<f64> {
        self.0.phasor_frequency()
    }

    /// The peak amplitude of a variable that alternates, such as `load.i`, at each
    /// recorded time, in a unit, or in SI units without one.
    #[pyo3(signature = (name, unit=None))]
    fn amplitude<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        unit: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let values = computed(py, || self.0.amplitude(name, unit))?;
        array(py, Self::done(py, values)?)
    }

    /// The phase of a variable that alternates in radians: zero for
    /// `sin(2*pi*f*time)`, and positive for what is ahead of it.
    fn phase<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let values = computed(py, || self.0.phase(name))?;
        array(py, Self::done(py, values)?)
    }

    /// The values of a variable of the model without phasors at some times in
    /// seconds, in a unit, or in SI units without one.
    ///
    /// Between recorded moments, amplitudes are interpolated linearly.
    #[pyo3(signature = (name, times, unit=None))]
    #[allow(clippy::needless_pass_by_value)]
    fn waveform<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        times: Floats,
        unit: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let values = computed(py, || self.0.waveform(name, &times.0, unit))?;
        array(py, Self::done(py, values)?)
    }

    /// The names of the modes that the values of a variable stand for, if it
    /// is the active mode of a chart: value 0 is the first of them.
    fn modes(&self, py: Python<'_>, name: &str) -> PyResult<Option<Vec<String>>> {
        Ok(Self::done(py, self.0.modes(name))?.map(<[String]>::to_vec))
    }

    /// Every change of the mode of a recorded chart as a list of `ModeChange`.
    #[getter]
    fn mode_changes<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let change = |own: &rustscape::solver::ModeChange| {
            make(py, "ModeChange", (own.time, &own.chart, &own.from, &own.to))
        };
        self.0.mode_changes().iter().map(change).collect()
    }

    /// The rows just before and just after each recorded event.
    #[getter]
    fn events(&self) -> Vec<(usize, usize)> {
        self.0.events()
    }

    /// Curves of recorded variables over the time, as a `Figure`, in the units of
    /// the model.
    ///
    /// Args:
    ///     variables: Patterns such as `motor.*`, for at most 40 variables. Without
    ///         any, a few that change are chosen.
    ///     title: The title. Without it, this is the name of the model.
    #[pyo3(signature = (variables=None, title=None))]
    fn plot<'py>(
        slf: &Bound<'py, Self>,
        variables: Option<Vec<String>>,
        title: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let columns = slf.get().0.columns();
        let names: Vec<&str> = columns.iter().map(|own| &*own.name).collect();
        let chosen = notebook::chosen(slf.py(), variables.as_deref(), &names)?;
        notebook::call(slf.py(), "plot", (slf, chosen, title))
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        Self::plot(slf, None, None)?.call_method0("_repr_html_")
    }

    /// Writes the results to a file that ends in `.csv`, `.parquet` or
    /// `.arrow`.
    ///
    /// Args:
    ///     path: The file.
    ///     units: `declared` for the units of the model, or `si`.
    #[pyo3(signature = (path, units="declared"))]
    fn save(&self, py: Python<'_>, path: PathBuf, units: &str) -> PyResult<()> {
        let units = export_units(py, units)?;
        let saved = computed(py, || self.0.save(path, units))?;
        Self::done(py, saved)
    }

    /// A `pandas.DataFrame` with a column for each variable and the time in
    /// seconds as its index. `frame.attrs["units"]` has the units.
    ///
    /// Args:
    ///     units: `si`, which copies nothing, or `declared`.
    #[pyo3(signature = (units="si"))]
    fn to_pandas<'py>(&self, py: Python<'py>, units: &str) -> PyResult<Bound<'py, PyAny>> {
        let is_si = matches!(export_units(py, units)?, ExportUnits::Si);
        let (names, own_units) = (PyDict::new(py), PyDict::new(py));
        for own in self.0.columns() {
            let values = match is_si {
                true if self.is_in_memory() => self.column(py, &own.name)?,
                true => self.values(py, &own.name, None)?,
                false => self.values(py, &own.name, Some(&own.unit))?,
            };
            names.set_item(&own.name, values)?;
            own_units.set_item(own.name, if is_si { own.si_unit } else { own.unit })?;
        }
        let times =
            if self.is_in_memory() { self.times(py)? } else { self.values(py, "time", None)? };
        let pandas = py.import("pandas")?;
        let label = PyDict::new(py);
        label.set_item("name", "time")?;
        label.set_item("copy", false)?;
        let options = PyDict::new(py);
        options.set_item("index", pandas.call_method("Index", (times,), Some(&label))?)?;
        options.set_item("copy", false)?;
        let frame = pandas.call_method("DataFrame", (names,), Some(&options))?;
        frame.getattr("attrs")?.set_item("units", own_units)?;
        Ok(frame)
    }

    fn __len__(&self) -> usize {
        self.0.len()
    }

    fn __contains__(&self, name: &str) -> bool {
        self.0.index(name).is_ok()
    }

    fn __getitem__<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        self.column(py, name)
    }

    /// The names of the recorded variables.
    fn __iter__<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let names: Vec<String> = self.0.columns().into_iter().map(|own| own.name).collect();
        names.into_pyobject(py)?.call_method0("__iter__")
    }

    fn __repr__(&self) -> String {
        let (rows, columns) = (self.0.len(), self.0.columns().len());
        format!("<rustscape.Results of {}: {columns} variables, {rows} rows>", self.0.model())
    }
}
