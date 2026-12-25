//! Designs in digital Verilog, and what models write.

use std::path::PathBuf;

use pyo3::prelude::*;
use pyo3::types::PyDict;
use rustscape::Origin;
use rustscape::session;
use rustscape::session::{ModelMessage, Outcome};
use rustscape::solver::{Cancel, Progress};

use crate::data::{array, make};
use crate::error::{messages, raise, unusable};
use crate::exclusive::Exclusive;
use crate::running::{computed, detached};
use crate::simulation::{Canceller, ending};

/// A list of `ModelMessage`.
pub fn written<'py>(py: Python<'py>, list: &[ModelMessage]) -> PyResult<Vec<Bound<'py, PyAny>>> {
    let convert = |own: &ModelMessage| {
        let (file, line) = match &own.origin {
            Origin::Source { file, line, .. } => (Some(&**file), Some(*line)),
            Origin::Generated { .. } => (None, None),
        };
        let fields = (own.time, session::level(own.level), &own.text, file, line);
        make(py, "ModelMessage", fields)
    };
    list.iter().map(convert).collect()
}

/// A list of `DigitalSignal`.
pub fn signals(
    py: Python<'_>,
    list: Vec<session::DigitalSignal>,
) -> PyResult<Vec<Bound<'_, PyAny>>> {
    let convert = |own: session::DigitalSignal| {
        let fields = (own.name, own.kind, own.width, own.signed, own.range, own.elements);
        make(py, "DigitalSignal", fields)
    };
    list.into_iter().map(convert).collect()
}

/// A design in digital Verilog with everything it contains.
///
/// It comes from `Project.digital`, never changes, and any number of threads can
/// use it.
#[pyclass(module = "rustscape", frozen)]
pub struct DigitalModel(pub session::DigitalModel);

#[pymethods]
impl DigitalModel {
    /// What is probably wrong but does not prevent using the design.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, self.0.warnings())
    }

    /// Prepares a run at the time zero.
    ///
    /// Args:
    ///     stop: Where a complete run ends, in seconds. Without it, a run goes on
    ///         until `$finish` or until nothing happens any more; many designs do
    ///         neither.
    ///     record: Patterns of nets and variables to record, such as `top.**`. If
    ///         this and `without` are empty, the design decides with `$dumpvars`.
    ///     without: Patterns of those not to record. On its own, it leaves out
    ///         some of everything.
    #[pyo3(signature = (*, stop=None, record=Vec::new(), without=Vec::new()))]
    #[pyo3(text_signature = "($self, *, stop=None, record=(), without=())")]
    fn simulate(
        &self,
        py: Python<'_>,
        stop: Option<f64>,
        record: Vec<String>,
        without: Vec<String>,
    ) -> PyResult<DigitalSimulation> {
        let options = session::DigitalOptions { stop, record, without };
        let run = computed(py, || self.0.simulate(&options))?.map_err(|error| raise(py, &error))?;
        let cancel = run.canceller();
        Ok(DigitalSimulation { run: Exclusive::new(run), options, cancel, model: self.0.clone() })
    }

    fn __repr__(&self) -> &'static str {
        "<rustscape.DigitalModel>"
    }
}

/// A run of a design in digital Verilog.
///
/// Times are in seconds and rounded to the precision of the design. Names are
/// paths from the uppermost module on, such as `top.counter.q`, and
/// `top.memory[3]` for an element of an array. Only one thread at a time can use
/// a run; a second one gets an error.
#[pyclass(module = "rustscape", frozen)]
pub struct DigitalSimulation {
    run: Exclusive<session::DigitalSimulation>,
    model: session::DigitalModel,
    options: session::DigitalOptions,
    cancel: Cancel,
}

impl DigitalSimulation {
    /// Does something with the run without the lock of the interpreter.
    fn with<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::DigitalSimulation) -> Outcome<T> + Send,
    ) -> PyResult<T> {
        let done = self.run.with(|run| detached(py, || work(run)));
        let done = done.map_err(|refusal| unusable(py, "digital run", refusal))??;
        done.map_err(|error| raise(py, &error))
    }

    fn advance(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::DigitalSimulation) -> Outcome<Progress> + Send,
    ) -> PyResult<&'static str> {
        self.with(py, work).map(ending)
    }
}

#[pymethods]
impl DigitalSimulation {
    /// The design.
    #[getter]
    fn model(&self) -> DigitalModel {
        DigitalModel(self.model.clone())
    }

    /// The options that the run was made with.
    #[getter]
    fn options<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let options = PyDict::new(py);
        options.set_item("stop", self.options.stop)?;
        options.set_item("record", &self.options.record)?;
        options.set_item("without", &self.options.without)?;
        Ok(options)
    }

    /// Every net, variable and named event, as a list of `DigitalSignal`.
    #[getter]
    fn signals<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        signals(py, self.with(py, |run| Ok(run.signals()))?)
    }

    /// The shortest step of the design in seconds.
    #[getter]
    fn precision(&self, py: Python<'_>) -> PyResult<f64> {
        self.with(py, |run| Ok(run.precision()))
    }

    /// The present time in seconds.
    #[getter]
    fn time(&self, py: Python<'_>) -> PyResult<f64> {
        self.with(py, |run| Ok(run.time()))
    }

    /// When something happens next, in seconds, or `None` if only a change from
    /// outside can cause anything.
    #[getter]
    fn next_time(&self, py: Python<'_>) -> PyResult<Option<f64>> {
        self.with(py, |run| Ok(run.next_time()))
    }

    /// Does everything up to a time in seconds, and at this time.
    ///
    /// Returns `reached`, `finished` after `$finish`, `paused` after `$stop`, or
    /// `cancelled` if a `Canceller` stopped the run; the last two can go on. If
    /// the design fails, only `restore` helps, but what was recorded can still be
    /// read.
    fn advance_to(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_to(time))
    }

    /// Advances by a time in seconds, like `advance_to`. A time of 0 does what
    /// follows from values that were set.
    fn advance_by(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_by(time))
    }

    /// Advances to the `stop` time of the options, or without one until
    /// `$finish` or until nothing happens any more.
    fn run(&self, py: Python<'_>) -> PyResult<&'static str> {
        self.advance(py, session::DigitalSimulation::run)
    }

    /// The present value of a net, a variable or an element of an array. It is
    /// exact up to 53 bits. Raises an `Error` with the code `unknown-value` if
    /// some bits are `x` or `z`.
    fn value(&self, py: Python<'_>, name: &str) -> PyResult<f64> {
        self.with(py, |run| run.value(name))
    }

    /// The present bits as a text, the highest bit first, with the letters `0`,
    /// `1`, `x` and `z`.
    fn bits(&self, py: Python<'_>, name: &str) -> PyResult<String> {
        self.with(py, |run| run.bits(name))
    }

    /// Gives a net or variable a value from outside. What follows from it happens
    /// with the next advance.
    ///
    /// A net gets one more driver, which stays until the next call or `undrive`.
    /// A variable keeps the value until the design assigns another one.
    fn set(&self, py: Python<'_>, name: &str, value: f64) -> PyResult<()> {
        self.with(py, |run| run.set(name, value))
    }

    /// Like `set` with one letter for each bit, the highest one first: `0`, `1`,
    /// `x` or `z`. A `z` does not drive a net.
    fn set_bits(&self, py: Python<'_>, name: &str, bits: &str) -> PyResult<()> {
        self.with(py, |run| run.set_bits(name, bits))
    }

    /// Ends what `set` drives a net with.
    fn undrive(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.with(py, |run| run.undrive(name))
    }

    /// Takes what the design has written since the start or the last call, for
    /// example with `$display`, as a list of `ModelMessage`.
    fn take_messages<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        written(py, &self.with(py, |run| Ok(run.take_messages()))?)
    }

    /// A handle that stops the run from another thread.
    fn canceller(&self) -> Canceller {
        Canceller(self.cancel.clone())
    }

    /// Saves the present state, with what was recorded until now.
    fn snapshot(&self, py: Python<'_>) -> PyResult<DigitalSnapshot> {
        self.with(py, |run| Ok(DigitalSnapshot { time: run.time(), state: run.snapshot() }))
    }

    /// Returns to a saved state, any number of times, also to that of another run
    /// of the same design.
    fn restore(&self, py: Python<'_>, snapshot: &Bound<'_, DigitalSnapshot>) -> PyResult<()> {
        let snapshot = snapshot.get();
        self.with(py, |run| run.restore(&snapshot.state))
    }

    /// What was recorded of a net, a variable or an event so far, as a `Trace`.
    fn trace<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let own = self.with(py, |run| run.trace(name))?;
        make(py, "Trace", (array(py, own.times)?, array(py, own.values)?, own.bits))
    }

    /// Writes what was recorded so far to a file for viewers of waveforms, whose
    /// name ends in `.vcd` or `.fst`.
    fn save(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.with(py, |run| run.save(path))
    }

    fn __repr__(&self) -> String {
        let state = self.run.with(|run| format!("at {} s", run.time()));
        format!("<rustscape.DigitalSimulation {}>", state.unwrap_or_else(|_| "in use".to_owned()))
    }
}

/// The state of a digital run at one moment. It can be restored any number of
/// times, also into another run of the same design.
#[pyclass(module = "rustscape", frozen)]
pub struct DigitalSnapshot {
    state: session::DigitalSnapshot,
    time: f64,
}

#[pymethods]
impl DigitalSnapshot {
    /// The time of the snapshot in seconds.
    #[getter]
    fn time(&self) -> f64 {
        self.time
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.DigitalSnapshot at {} s>", self.time)
    }
}
