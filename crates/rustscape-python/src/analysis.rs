//! Analyses that begin from a simulation.

use std::ops::ControlFlow;
use std::sync::{Arc, Mutex, PoisonError};

use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::analysis;
use rustscape::analysis::{FitOptions, FitProgress, Unknown};
use rustscape::session;
use rustscape::session::{EquationCheck, Outcome, SweepOptions};

use crate::data::{Floats, array, channels, complex, make, matrix};
use crate::error::{check_callable, messages, raise, unusable};
use crate::exclusive::Refusal;
use crate::functions::Owned;
use crate::results::Results;
use crate::running::detached;
use crate::simulation::Simulation;

/// Names as the engine takes them.
pub fn borrowed(names: &[String]) -> Vec<&str> {
    names.iter().map(String::as_str).collect()
}

fn done<T>(py: Python<'_>, result: Outcome<T>) -> PyResult<T> {
    result.map_err(|error| raise(py, &error))
}

// --- What to compute

/// How a random parameter is distributed. Values are in SI units.
#[pyclass(module = "rustscape", frozen)]
pub struct Distribution(analysis::Distribution, String);

#[pymethods]
impl Distribution {
    /// Every value between two bounds is equally likely.
    #[staticmethod]
    fn uniform(lower: f64, upper: f64) -> Self {
        let text = format!("uniform({lower}, {upper})");
        Self(analysis::Distribution::uniform(lower, upper), text)
    }

    /// A normal distribution.
    #[staticmethod]
    fn normal(mean: f64, deviation: f64) -> Self {
        let text = format!("normal({mean}, {deviation})");
        Self(analysis::Distribution::normal(mean, deviation), text)
    }

    /// Positive values whose natural logarithm is normal. Half of them are below
    /// `median`, and `deviation` is the standard deviation of the logarithm.
    #[staticmethod]
    fn log_normal(median: f64, deviation: f64) -> Self {
        let text = format!("log_normal({median}, {deviation})");
        Self(analysis::Distribution::log_normal(median, deviation), text)
    }

    /// The same distribution without the values outside two bounds.
    fn within(&self, lower: f64, upper: f64) -> Self {
        Self(self.0.within(lower, upper), format!("{}.within({lower}, {upper})", self.1))
    }

    fn __repr__(&self) -> String {
        format!("Distribution.{}", self.1)
    }
}

/// The samples of a sweep: values for inputs and adjustable parameters in SI
/// units.
#[pyclass(module = "rustscape", frozen)]
pub struct Design(pub analysis::Design);

/// The items of a mapping in its order.
pub fn items<'py, T>(mapping: &Bound<'py, PyAny>) -> PyResult<Vec<(String, T)>>
where
    T: for<'a> FromPyObject<'a, 'py, Error = PyErr>,
{
    let pair = |pair: PyResult<Bound<'py, PyAny>>| {
        let pair = pair?;
        Ok((pair.get_item(0)?.extract()?, pair.get_item(1)?.extract()?))
    };
    mapping.call_method0("items")?.try_iter()?.map(pair).collect()
}

#[pymethods]
impl Design {
    /// Every combination of values, such as `{"R": [1, 2], "u": [0, 5]}`. The
    /// last name changes fastest.
    #[staticmethod]
    fn grid(axes: &Bound<'_, PyAny>) -> PyResult<Self> {
        let axes: Vec<(String, Floats)> = items(axes)?;
        let axes: Vec<_> = axes.iter().map(|(name, own)| (&**name, &*own.0)).collect();
        Ok(Self(analysis::Design::grid(&axes)))
    }

    /// The given combinations, each with one value for each name.
    #[staticmethod]
    fn list(names: Vec<String>, rows: &Bound<'_, PyAny>) -> PyResult<Self> {
        let rows = rows.try_iter()?.map(|row| Ok(row?.extract::<Floats>()?.0));
        Ok(Self(analysis::Design::list(&borrowed(&names), rows.collect::<PyResult<_>>()?)))
    }

    /// Independent random values from a `Distribution` for each name. The same
    /// seed always gives the same values.
    #[staticmethod]
    fn random(seed: u64, count: usize, parameters: &Bound<'_, PyAny>) -> PyResult<Self> {
        let pairs = parameters.call_method0("items")?.try_iter()?.map(|pair| {
            let (name, own): (String, Bound<'_, PyAny>) = pair?.extract()?;
            Ok((name, own.cast::<Distribution>()?.get().0))
        });
        let pairs = pairs.collect::<PyResult<Vec<_>>>()?;
        let pairs: Vec<_> = pairs.iter().map(|(name, own)| (&**name, *own)).collect();
        Ok(Self(analysis::Design::random(seed, count, &pairs)))
    }

    /// The names of the inputs and parameters.
    #[getter]
    fn names(&self) -> Vec<String> {
        self.0.names().to_vec()
    }

    /// The values of a sample in the order of the names, or `None` if there is
    /// no such sample.
    fn sample(&self, index: usize) -> Option<Vec<f64>> {
        self.0.sample(index)
    }

    fn __len__(&self) -> usize {
        // Python accepts no larger number.
        self.0.len().min(isize::MAX.unsigned_abs())
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Design of {}: {} samples>", self.0.names().join(", "), self.0.len())
    }
}

/// Stops a sweep or a search from any thread.
#[pyclass(module = "rustscape", frozen)]
pub struct Stop(pub analysis::Stop);

#[pymethods]
impl Stop {
    #[new]
    fn new() -> Self {
        Self(analysis::Stop::default())
    }

    /// Asks it to stop. Runs end after their current step.
    fn stop(&self) {
        self.0.stop();
    }

    /// Whether it was asked to stop.
    #[getter]
    fn is_stopped(&self) -> bool {
        self.0.is_stopped()
    }
}

/// Frequencies in Hz that grow by a constant factor, with about `per_decade` of
/// them for each factor of ten, but not more than ten million. Both ends are
/// included.
#[pyfunction]
pub fn logarithmic(
    py: Python<'_>,
    lowest: f64,
    highest: f64,
    per_decade: u32,
) -> PyResult<Bound<'_, PyAny>> {
    array(py, done(py, session::logarithmic(lowest, highest, per_decade))?)
}

/// Fails if an object is not of a class in `_data.py`.
pub fn check_class(object: &Bound<'_, PyAny>, class: &str, wanted: &str) -> PyResult<()> {
    let known = object.py().import("rustscape._data")?.getattr(class)?;
    if object.is_instance(&known)? {
        return Ok(());
    }
    let kind = object.get_type().name()?.to_string();
    Err(pyo3::exceptions::PyTypeError::new_err(format!("expected {wanted}, not {kind}")))
}

/// An `Unknown` of Python, or only its name.
pub struct Wanted {
    pub name: String,
    pub guess: Option<f64>,
    pub bounds: (f64, f64),
}

impl<'py> FromPyObject<'_, 'py> for Wanted {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(name) = object.extract::<String>() {
            let bounds = (f64::NEG_INFINITY, f64::INFINITY);
            return Ok(Self { name, guess: None, bounds });
        }
        check_class(&object, "Unknown", "a name or an `Unknown`")?;
        Ok(Self {
            name: object.getattr("name")?.extract()?,
            guess: object.getattr("guess")?.extract()?,
            bounds: object.getattr("bounds")?.extract()?,
        })
    }
}

/// A `Measurement` of Python.
#[derive(Clone)]
pub struct Measurement(pub analysis::Measurement);

impl<'py> FromPyObject<'_, 'py> for Measurement {
    type Error = PyErr;

    fn extract(object: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        check_class(&object, "Measurement", "a `Measurement`")?;
        let floats = |name: &str| Ok::<_, PyErr>(object.getattr(name)?.extract::<Floats>()?.0);
        let (times, values) = (floats("times")?, floats("values")?);
        if times.len() != values.len() {
            let text = format!("there are {} times but {} values", times.len(), values.len());
            return Err(pyo3::exceptions::PyValueError::new_err(text));
        }
        Ok(Self(analysis::Measurement {
            output: object.getattr("output")?.extract()?,
            points: times.into_iter().zip(values).collect(),
            deviation: object.getattr("deviation")?.extract()?,
        }))
    }
}

// --- Operating points

pub fn point(
    py: Python<'_>,
    own: session::OperatingPoint,
    owned: Owned,
) -> PyResult<Bound<'_, PyAny>> {
    let check = |own: &EquationCheck| {
        let fields = (&own.component, &own.text, own.error, own.relative_error, own.satisfied);
        make(py, "EquationCheck", fields)
    };
    let rate = |own: &session::Quantity| make(py, "Quantity", (&own.name, &own.unit, own.value));
    let equations = own.equations.iter().map(check).collect::<PyResult<Vec<_>>>()?;
    let rates = own.rates.iter().map(rate).collect::<PyResult<Vec<_>>>()?;
    let simulation = Simulation::new(own.simulation, owned);
    make(py, "OperatingPoint", (simulation, own.satisfied, equations, rates))
}

// --- Linear models

/// How small changes of outputs follow small changes of inputs.
#[pyclass(module = "rustscape", frozen)]
pub struct Linear(pub session::Linear);

#[pymethods]
impl Linear {
    /// What to know about the point, such as conditions on their threshold.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, self.0.warnings())
    }

    /// The matrices of the smallest form, as a `StateSpace`.
    fn state_space<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let own = done(py, self.0.state_space())?;
        let fields = (
            channels(py, &own.states)?,
            channels(py, &own.inputs)?,
            channels(py, &own.outputs)?,
            matrix(py, &own.a)?,
            matrix(py, &own.b)?,
            matrix(py, &own.c)?,
            matrix(py, &own.d)?,
        );
        make(py, "StateSpace", fields)
    }

    /// The poles in radians per second as complex numbers.
    fn poles<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        complex(py, &done(py, self.0.poles())?)
    }

    /// The zeros from an input to an output in radians per second.
    fn zeros<'py>(
        &self,
        py: Python<'py>,
        output: &str,
        input: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        complex(py, &done(py, self.0.zeros(output, input))?)
    }

    /// The response of an output to small oscillations of an input at
    /// frequencies in Hz, as a `FrequencyResponse`.
    fn frequency_response<'py>(
        &self,
        py: Python<'py>,
        output: &str,
        input: &str,
        frequencies: Floats,
    ) -> PyResult<Bound<'py, PyAny>> {
        response(py, done(py, self.0.frequency_response(output, input, &frequencies.0))?)
    }

    /// The matrices with all variables of the equations, as a `Descriptor`. They
    /// exist also where there is no state space, but not if a signal is delayed.
    fn descriptor<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let own = done(py, self.0.descriptor())?;
        let fields = (
            channels(py, &own.variables)?,
            channels(py, &own.inputs)?,
            channels(py, &own.outputs)?,
            matrix(py, &own.e)?,
            matrix(py, &own.a)?,
            matrix(py, &own.b)?,
            matrix(py, &own.c)?,
            matrix(py, &own.d)?,
        );
        make(py, "Descriptor", fields)
    }

    fn __repr__(&self) -> String {
        let names = |list: &[analysis::Channel]| {
            list.iter().map(|own| own.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        let own = self.0.inner();
        format!("<rustscape.Linear from {} to {}>", names(&own.inputs), names(&own.outputs))
    }
}

/// A `FrequencyResponse`.
pub fn response(py: Python<'_>, own: session::FrequencyResponse) -> PyResult<Bound<'_, PyAny>> {
    let fields = (
        array(py, own.frequencies)?,
        array(py, own.real)?,
        array(py, own.imaginary)?,
        array(py, own.gain_db)?,
        array(py, own.phase)?,
    );
    make(py, "FrequencyResponse", fields)
}

// --- Noise

/// A list of `NoiseSource`.
fn sources<'py>(
    py: Python<'py>,
    list: &[analysis::NoiseSource],
) -> PyResult<Vec<Bound<'py, PyAny>>> {
    list.iter().map(|own| make(py, "NoiseSource", (&own.component, &own.label))).collect()
}

/// The only one of some channels, as a `Channel`.
fn one<'py>(py: Python<'py>, own: &session::Channel) -> PyResult<Bound<'py, PyAny>> {
    make(py, "Channel", (&own.name, &own.unit, &own.si_unit))
}

/// A `NoiseSpectrum`.
pub fn spectrum(py: Python<'_>, own: session::NoiseSpectrum) -> PyResult<Bound<'_, PyAny>> {
    let fields = (
        array(py, own.frequencies)?,
        one(py, &own.output)?,
        own.input.as_ref().map(|own| one(py, own)).transpose()?,
        array(py, own.density)?,
        own.input_density.map(|own| array(py, own)).transpose()?,
        sources(py, &own.sources)?,
        matrix(py, &own.contributions)?,
    );
    make(py, "NoiseSpectrum", fields)
}

/// A `NoiseTotal`.
pub fn noise_total(py: Python<'_>, own: session::NoiseTotal) -> PyResult<Bound<'_, PyAny>> {
    let (output, sources) = (one(py, &own.output)?, sources(py, &own.sources)?);
    let fields = (own.band, output, own.rms, own.power, sources, array(py, own.powers)?);
    make(py, "NoiseTotal", fields)
}

// --- Sweeps

/// What a sweep is told besides its design.
pub struct Study {
    pub options: SweepOptions,
    /// What the function for progress raised.
    failed: Arc<Mutex<Option<PyErr>>>,
}

impl Study {
    pub fn new(
        threads: usize,
        keep: bool,
        stop: Option<&Bound<'_, Stop>>,
        progress: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let stop = stop.map_or_else(Default::default, |own| own.get().0.clone());
        let failed = Arc::new(Mutex::new(None));
        let mut options = SweepOptions { threads, keep, stop: stop.clone(), progress: None };
        if let Some(function) = progress {
            check_callable("progress", function)?;
            let (function, failed) = (function.clone().unbind(), Arc::clone(&failed));
            options.progress = Some(Arc::new(move |done, total| {
                Python::attach(|py| {
                    let mut failed = failed.lock().unwrap_or_else(PoisonError::into_inner);
                    if failed.is_none()
                        && let Err(error) = function.call1(py, (done, total))
                    {
                        *failed = Some(error);
                        stop.stop();
                    }
                });
            }));
        }
        Ok(Self { options, failed })
    }

    /// Raises what the function for progress raised.
    pub fn check(&self) -> PyResult<()> {
        let failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner).take();
        failed.map_or(Ok(()), Err)
    }
}

/// A `Sample`.
pub fn sample<'py>(
    py: Python<'py>,
    (index, values): (usize, Vec<(String, f64)>),
    status: &str,
    (outputs, results, value): (Option<Bound<'py, PyDict>>, Option<Results>, Option<Py<PyAny>>),
    error: Option<PyErr>,
) -> PyResult<Bound<'py, PyAny>> {
    let inputs = PyDict::new(py);
    values.into_iter().try_for_each(|(name, value)| inputs.set_item(name, value))?;
    if let Some(error) = &error
        && !error.is_instance_of::<pyo3::exceptions::PyException>(py)
    {
        // Such as `SystemExit` in a function on another thread.
        return Err(error.clone_ref(py));
    }
    let error = error.map(|own| own.into_value(py));
    make(py, "Sample", (index, inputs, status, outputs, results, value, error))
}

// --- Fitting

/// Finds the parameters with which several simulations agree best with what was
/// measured in each. A parameter has the same value in all of them.
///
/// Args:
///     trials: Pairs of a simulation and a list of `Measurement`.
///     unknowns: Parameters and inputs to find, as names or as `Unknown`.
///     evaluations: The most times that all runs are computed.
///     tolerance: The search ends when a step would improve the sum of squares,
///         or change every parameter, by less than this part.
///     confidence: The probability that an interval contains the true value.
///     progress: Is called with a `FitProgress` each time that all runs are
///         computed. An exception in it ends the fit and is raised here.
#[pyfunction]
#[pyo3(signature = (
    trials, unknowns, *, evaluations=100, tolerance=1e-8, confidence=0.95, progress=None
))]
pub fn fit<'py>(
    py: Python<'py>,
    trials: Vec<(Bound<'py, Simulation>, Vec<Measurement>)>,
    unknowns: Vec<Wanted>,
    evaluations: usize,
    tolerance: f64,
    confidence: f64,
    progress: Option<Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    if let Some(function) = &progress {
        check_callable("progress", function)?;
    }
    let progress = progress.map(Bound::unbind);
    let options = FitOptions { evaluations, tolerance, confidence };
    let unknown = |Wanted { name, guess, bounds }| Unknown { name, guess, bounds };
    let unknowns: Vec<Unknown> = unknowns.into_iter().map(unknown).collect();
    // A simulation can take part several times but be locked only once.
    let mut simulations: Vec<Bound<'py, Simulation>> = Vec::new();
    let mut lists = Vec::new();
    for (simulation, own) in trials {
        let known = simulations.iter().position(|other| other.is(&simulation));
        lists.push((known.unwrap_or(simulations.len()), own));
        if known.is_none() {
            simulations.push(simulation);
        }
    }
    let locks: Vec<_> = simulations.iter().map(Bound::get).collect();
    let (lists, unknowns, options) = (&lists, &unknowns, &options);
    // What the function for progress raised.
    let mut raised = None;
    let mut report = |own: &FitProgress| {
        let Some(function) = &progress else { return ControlFlow::Continue(()) };
        let told = Python::attach(|py| {
            let values = PyDict::new(py);
            let mut pairs = unknowns.iter().zip(&own.values);
            pairs.try_for_each(|(unknown, value)| values.set_item(&unknown.name, value))?;
            let state = make(py, "FitProgress", (own.evaluations, own.sum_of_squares, values))?;
            function.call1(py, (state,)).map(drop)
        });
        told.map_or_else(
            |error| {
                raised = Some(error);
                ControlFlow::Break(())
            },
            ControlFlow::Continue,
        )
    };
    let compute = |runs: Vec<&mut session::Simulation>| {
        detached(py, move || {
            let trial = |(k, own): &(usize, Vec<Measurement>)| {
                (&*runs[*k], own.iter().map(|own| own.0.clone()).collect())
            };
            let trials: Vec<_> = lists.iter().map(trial).collect();
            session::fit_with(&trials, unknowns, options, &mut report)
        })
    };
    let found = with_all(&locks, Vec::new(), compute);
    if let Some(error) = raised {
        return Err(error);
    }
    let found = found.map_err(|refusal| unusable(py, "simulation", refusal))??;
    fitted(py, &done(py, found)?)
}

/// Uses several simulations at once.
fn with_all<T, F>(
    simulations: &[&Simulation],
    runs: Vec<&mut session::Simulation>,
    work: F,
) -> Result<T, Refusal>
where
    F: FnOnce(Vec<&mut session::Simulation>) -> T,
{
    let Some((first, others)) = simulations.split_first() else { return Ok(work(runs)) };
    first.exclusive().with(move |run| {
        let mut all = runs;
        all.push(run);
        with_all(others, all, work)
    })?
}

/// A `Fit`.
fn fitted<'py>(py: Python<'py>, own: &session::Fit) -> PyResult<Bound<'py, PyAny>> {
    let estimate = |own: &session::Estimate| {
        let fields =
            (&own.name, &own.unit, own.value, own.deviation, own.interval, own.is_at_bound);
        make(py, "Estimate", fields)
    };
    let residual = |own: &analysis::Residual| {
        make(py, "Residual", (own.trial, own.measurement, own.time, own.measured, own.computed))
    };
    let fields = (
        own.parameters.iter().map(estimate).collect::<PyResult<Vec<_>>>()?,
        matrix(py, &own.covariance)?,
        own.residuals.iter().map(residual).collect::<PyResult<Vec<_>>>()?,
        own.sum_of_squares,
        own.evaluations,
        own.converged,
        messages(py, &own.warnings)?,
    );
    make(py, "Fit", fields)
}
