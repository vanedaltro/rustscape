//! Models with a digital and an analog part.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use pyo3::PyTraverseError;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::PyTuple;
use rustscape::session::{self, Link, Options, Outcome, ViewOptions};
use rustscape::solver::{Cancel, Progress};
use rustscape::verilog::{Flow, InsertedConverter};

use crate::compiled::{Choices, CompiledModel};
use crate::data::{array, make};
use crate::digital::{DigitalModel, signals};
use crate::error::{check_callable, messages, raise, refuse, unusable};
use crate::exclusive::Exclusive;
use crate::functions::{Input, Manner, Owned, equation};
use crate::notebook;
use crate::report::{energy, summary};
use crate::results::Results;
use crate::running::{computed, detached};
use crate::simulation::{Canceller, ending};

/// One end of a link, from the class `End` in Python.
#[derive(FromPyObject)]
pub struct End {
    kind: String,
    name: String,
    low: f64,
    high: f64,
}

/// Links as pairs of ends.
pub fn links(py: Python<'_>, list: Vec<(End, End)>) -> PyResult<Vec<Link>> {
    let end = |own: End| {
        let end = session::End::of_kind(&own.kind, &own.name, own.low, own.high);
        end.map_err(|error| raise(py, &error))
    };
    list.into_iter().map(|(from, to)| Ok(Link::new(end(from)?, end(to)?))).collect()
}

/// A change of a pin, from the class `Edge` in Python.
#[derive(FromPyObject)]
struct Edge {
    time: u64,
    pin: usize,
    level: bool,
}

fn converter<'py>(py: Python<'py>, own: &InsertedConverter) -> PyResult<Bound<'py, PyAny>> {
    let flow = match own.flow {
        Flow::ToDigital => "to-digital",
        Flow::ToAnalog => "to-analog",
        Flow::Both => "both",
    };
    let parameters = pyo3::types::PyDict::new(py);
    own.parameters.iter().try_for_each(|(name, value)| parameters.set_item(name, value))?;
    let below = pyo3::types::PyTuple::new(py, &own.below)?;
    let (analog, digital) = &own.disciplines;
    let (path, module, rule, above) = (&own.path, &own.module, &own.rule, &own.above);
    make(py, "Converter", (path, module, rule, flow, analog, digital, above, below, parameters))
}

/// A compiled model with a digital and an analog part.
///
/// It comes from `Project.mixed` or `Model.coupled`, never changes, and any number
/// of threads can use it.
#[pyclass(module = "rustscape", frozen)]
pub struct MixedModel(pub session::MixedModel);

#[pymethods]
impl MixedModel {
    /// The analog part, which shows inputs, parameters, variables and functions.
    #[getter]
    fn analog(&self) -> CompiledModel {
        CompiledModel(self.0.analog().clone())
    }

    /// The digital part, or `None`.
    #[getter]
    fn digital(&self) -> Option<DigitalModel> {
        self.0.digital().cloned().map(DigitalModel)
    }

    /// The names of the pins, in the order that edges use.
    #[getter]
    fn pins(&self) -> Vec<String> {
        self.0.pins().to_vec()
    }

    /// The converters that were inserted between nets of both parts, as a list of
    /// `Converter`.
    #[getter]
    fn converters<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        self.0.converters().iter().map(|own| converter(py, own)).collect()
    }

    /// What is probably wrong but does not prevent using the model.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, self.0.warnings())
    }

    /// Prepares a run. The options are those of `CompiledModel.simulate` and
    /// concern the analog part.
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
    ) -> PyResult<MixedSimulation> {
        let choices = Choices { method, record };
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
            ..choices.read(py)?
        };
        let run = computed(py, || self.0.simulate(&options))?;
        let run = run.map_err(|error| raise(py, &error))?;
        let cancel = run.canceller();
        let (run, owned) = (Exclusive::new(run), Mutex::default());
        Ok(MixedSimulation { run, owned, cancel, model: self.0.clone() })
    }

    /// What a notebook shows: the analog part.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        self.analog().shown(py)
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.MixedModel {}>", self.0.analog().name())
    }
}

/// A run of a model with a digital and an analog part.
///
/// Times are in seconds, except those of edges. Methods with `digital` in their
/// name concern the digital part, and the others the analog one or both. Only one
/// thread at a time can use a run; a second one gets an error.
#[pyclass(module = "rustscape", frozen)]
pub struct MixedSimulation {
    run: Exclusive<session::MixedSimulation>,
    /// The functions in it, which Python must know of to find cycles.
    owned: Mutex<Owned>,
    model: session::MixedModel,
    cancel: Cancel,
}

impl MixedSimulation {
    fn owned(&self) -> MutexGuard<'_, Owned> {
        self.owned.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Does something short with the run, which can call back into Python only if
    /// functions of the program are released.
    fn with<T>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::MixedSimulation) -> Outcome<T>,
    ) -> PyResult<T> {
        let done = self.run.with(work).map_err(|refusal| unusable(py, "mixed run", refusal))?;
        done.map_err(|error| raise(py, &error))
    }

    /// Does something with the run without the lock of the interpreter.
    fn work<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::MixedSimulation) -> Outcome<T> + Send,
    ) -> PyResult<T> {
        let done = self.run.with(|run| detached(py, || work(run)));
        let done = done.map_err(|refusal| unusable(py, "mixed run", refusal))??;
        done.map_err(|error| raise(py, &error))
    }

    fn advance(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::MixedSimulation) -> Outcome<Progress> + Send,
    ) -> PyResult<&'static str> {
        self.work(py, work).map(ending)
    }
}

#[pymethods]
impl MixedSimulation {
    /// The model.
    #[getter]
    fn model(&self) -> MixedModel {
        MixedModel(self.model.clone())
    }

    /// The present time in seconds.
    #[getter]
    fn time(&self, py: Python<'_>) -> PyResult<f64> {
        self.with(py, |run| Ok(run.time()))
    }

    /// Finds the values at the start. Advancing does this too.
    fn start(&self, py: Python<'_>) -> PyResult<()> {
        self.work(py, session::MixedSimulation::start)
    }

    /// Advances both parts to a time in seconds. Returns `reached`, `finished`,
    /// `paused` or `cancelled`.
    fn advance_to(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_to(time))
    }

    /// Advances by a time in seconds. A time of 0 does what follows from values
    /// that were set.
    fn advance_by(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_by(time))
    }

    /// Advances to the `stop` time of the options.
    fn run(&self, py: Python<'_>) -> PyResult<&'static str> {
        self.advance(py, session::MixedSimulation::run)
    }

    /// Lets everything happen that the analog part does at the end.
    fn finish(&self, py: Python<'_>) -> PyResult<()> {
        self.work(py, session::MixedSimulation::finish)
    }

    /// Advances to a time in picoseconds while the program changes pins at exact
    /// times.
    ///
    /// Args:
    ///     edges: Changes as a list of `Edge`, between the present time and
    ///         `until`. Those of pins that the model drives are ignored.
    ///     until: The time in picoseconds since the beginning of the run.
    ///
    /// Returns how the other pins have changed since the last call, as a list of
    /// `Edge`. If the run pauses, finishes or is cancelled, `time` is earlier than
    /// `until` afterwards, and edges that are still to come wait for the next call.
    fn exchange<'py>(
        &self,
        py: Python<'py>,
        edges: Vec<Edge>,
        until: u64,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let edge = |own: Edge| session::Edge { time: own.time, pin: own.pin, level: own.level };
        let edges: Vec<_> = edges.into_iter().map(edge).collect();
        let changed = self.work(py, |run| run.exchange(&edges, until))?;
        changed.iter().map(|own| make(py, "Edge", (own.time, own.pin, own.level))).collect()
    }

    /// The present level of a pin by its position.
    fn level(&self, py: Python<'_>, pin: usize) -> PyResult<bool> {
        let level = self.with(py, |run| Ok(run.level(pin)))?;
        let text = || format!("there is no pin {pin}; there are {}", self.model.pins().len());
        level.ok_or_else(|| refuse(py, "invalid-argument", text()))
    }

    /// Sets an input or an adjustable parameter of the analog part from now on.
    #[pyo3(signature = (name, value, unit=None))]
    fn set(&self, py: Python<'_>, name: &str, value: f64, unit: Option<&str>) -> PyResult<()> {
        self.with(py, |run| {
            run.analog_mut().set(name, value, unit)?;
            let before = self.owned().release_input(name);
            drop(before);
            Ok(())
        })
    }

    /// Lets an input of the analog part grow at a constant rate for each second.
    #[pyo3(signature = (name, value, rate, unit=None))]
    fn set_ramp(
        &self,
        py: Python<'_>,
        name: &str,
        value: f64,
        rate: f64,
        unit: Option<&str>,
    ) -> PyResult<()> {
        self.with(py, |run| {
            run.analog_mut().set_ramp(name, value, rate, unit)?;
            let before = self.owned().release_input(name);
            drop(before);
            Ok(())
        })
    }

    /// Lets a function supply an input of the analog part, like
    /// `Simulation.set_input_function`.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (name, function, *, every=None, continuous=false, rate=None, unit=None))]
    fn set_input_function(
        &self,
        py: Python<'_>,
        name: &str,
        function: Bound<'_, PyAny>,
        every: Option<f64>,
        continuous: bool,
        rate: Option<Bound<'_, PyAny>>,
        unit: Option<String>,
    ) -> PyResult<()> {
        let input = Input::checked(py, function, rate, Manner { every, continuous, unit })?;
        self.with(py, |run| {
            run.analog_mut().set_input_function(name, input.function.clone())?;
            let before = self.owned().set_input(name, input);
            drop(before);
            Ok(())
        })
    }

    /// Supplies a function that equations of the analog part call, like
    /// `Simulation.set_function`.
    fn set_function(&self, py: Python<'_>, name: &str, function: Bound<'_, PyAny>) -> PyResult<()> {
        check_callable("function", &function)?;
        let (function, owned) = equation(py, function.unbind())?;
        self.with(py, |run| {
            run.analog_mut().set_function(name, function)?;
            let before = self.owned().set_function(name, owned);
            drop(before);
            Ok(())
        })
    }

    /// The present value of a variable, input or adjustable parameter of the
    /// analog part.
    #[pyo3(signature = (name, unit=None))]
    fn value(&self, py: Python<'_>, name: &str, unit: Option<&str>) -> PyResult<f64> {
        self.work(py, |run| run.analog().value(name, unit))
    }

    /// Every net, variable and named event of the digital part, as a list of
    /// `DigitalSignal`.
    #[getter]
    fn signals<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        signals(py, self.with(py, |run| Ok(run.signals()))?)
    }

    /// The present value of a net or variable of the digital part. Raises an
    /// `Error` with the code `unknown-value` if some bits are `x` or `z`.
    fn digital_value(&self, py: Python<'_>, name: &str) -> PyResult<f64> {
        self.with(py, |run| run.digital_value(name))
    }

    /// The present bits of a net or variable of the digital part, the highest bit
    /// first, with the letters `0`, `1`, `x` and `z`.
    fn digital_bits(&self, py: Python<'_>, name: &str) -> PyResult<String> {
        self.with(py, |run| run.digital_bits(name))
    }

    /// Gives a net or variable of the digital part a value from outside. The run
    /// starts with this, if it has not yet.
    fn set_digital(&self, py: Python<'_>, name: &str, value: f64) -> PyResult<()> {
        self.work(py, |run| run.set_digital_value(name, value))
    }

    /// Like `set_digital` with one letter for each bit, the highest one first:
    /// `0`, `1`, `x` or `z`. A `z` does not drive a net.
    fn set_digital_bits(&self, py: Python<'_>, name: &str, bits: &str) -> PyResult<()> {
        self.work(py, |run| run.set_digital_bits(name, bits))
    }

    /// Ends what `set_digital` drives a net with.
    fn undrive_digital(&self, py: Python<'_>, name: &str) -> PyResult<()> {
        self.work(py, |run| run.undrive_digital(name))
    }

    /// Records nets and variables of the digital part from now on, by patterns
    /// such as `top.**`. What was recorded before is lost.
    #[pyo3(signature = (record, without=Vec::new()))]
    #[pyo3(text_signature = "($self, record, without=())")]
    fn record_digital(
        &self,
        py: Python<'_>,
        record: Vec<String>,
        without: Vec<String>,
    ) -> PyResult<()> {
        self.with(py, |run| run.record_digital(&record, &without))
    }

    /// What was recorded of a net, a variable or an event of the digital part, as
    /// a `Trace`.
    fn trace<'py>(&self, py: Python<'py>, name: &str) -> PyResult<Bound<'py, PyAny>> {
        let own = self.with(py, |run| run.trace(name))?;
        make(py, "Trace", (array(py, own.times)?, array(py, own.values)?, own.bits))
    }

    /// Writes what was recorded of the digital part to a file for viewers of
    /// waveforms, whose name ends in `.vcd` or `.fst`.
    fn save_digital(&self, py: Python<'_>, path: PathBuf) -> PyResult<()> {
        self.work(py, |run| run.save_digital(path))
    }

    /// Writes a page in HTML that shows the mechanisms of the analog part in motion.
    /// All is in this one file, which works without a network.
    ///
    /// Args:
    ///     path: The file, which usually ends in `.html`.
    ///     plots: Patterns of recorded variables to be plotted beside the motion.
    ///     title: The title. Without it, this is the name of the model.
    #[pyo3(signature = (path, plots=Vec::new(), title=None))]
    #[pyo3(text_signature = "($self, path, plots=(), title=None)")]
    fn save_view(
        &self,
        py: Python<'_>,
        path: PathBuf,
        plots: Vec<String>,
        title: Option<String>,
    ) -> PyResult<()> {
        let mut options = ViewOptions::default();
        (options.plots, options.title) = (plots, title);
        self.work(py, |run| run.analog().save_view(path, &options))
    }

    /// The mechanisms of the analog part in motion, as a `Motion` that a notebook shows.
    ///
    /// Args:
    ///     plots: Patterns of recorded variables to be plotted beside the motion.
    ///     title: The title. Without it, this is the name of the model.
    ///     limit: The most bytes that it may add to a notebook. Moments are left out
    ///         and large shapes become boxes until it fits; `notes` says so.
    ///     height: The height of the frame in pixels.
    #[pyo3(signature = (plots=Vec::new(), title=None, *, limit=notebook::LIMIT, height=480))]
    #[pyo3(text_signature = "($self, plots=(), title=None, *, limit=2000000, height=480)")]
    fn view<'py>(
        &self,
        py: Python<'py>,
        plots: Vec<String>,
        title: Option<String>,
        limit: usize,
        height: u32,
    ) -> PyResult<Bound<'py, PyAny>> {
        let mut options = ViewOptions::default();
        (options.plots, options.title) = (plots, title);
        let (page, notes) = self.work(py, |run| notebook::page(run.analog(), &options, limit))?;
        let name = options.title.unwrap_or_else(|| self.model.analog().name().to_owned());
        notebook::call(py, "Motion", (name, page, PyTuple::new(py, notes)?, height))
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        let model = slf.getattr("model")?.getattr("analog")?.getattr("_repr_html_")?;
        notebook::call(slf.py(), "show_simulation", (slf, model))
    }

    /// The results of the analog part so far.
    #[getter]
    fn results(&self, py: Python<'_>) -> PyResult<Results> {
        self.with(py, |run| Ok(Results(run.results())))
    }

    /// Problems that did not prevent the run, with those of the model.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.with(py, |run| Ok(run.analog().warnings()))?)
    }

    /// What the solver of the analog part did, as a `Summary`.
    fn summary<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        summary(py, &self.with(py, |run| Ok(run.analog().summary()))?)
    }

    /// The energy accounts of the analog part, for a run with the option `energy`.
    fn energy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        energy(py, &self.with(py, |run| run.analog().energy())?)
    }

    /// Takes what both parts have written since the start or the last call, as a
    /// list of `ModelMessage`.
    fn take_messages<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let none = (None::<String>, None::<u32>);
        let convert = |own: session::Written| {
            let fields = (own.time, session::level(own.level), own.text, &none.0, none.1);
            make(py, "ModelMessage", fields)
        };
        self.with(py, |run| Ok(run.take_messages()))?.into_iter().map(convert).collect()
    }

    /// A handle that stops the run from another thread.
    fn canceller(&self) -> Canceller {
        Canceller(self.cancel.clone())
    }

    /// Saves the present state, with what was recorded until now.
    fn snapshot(&self, py: Python<'_>) -> PyResult<MixedSnapshot> {
        self.with(py, |run| {
            let (state, time) = (run.snapshot(), run.time());
            Ok(MixedSnapshot { state, time, owned: Mutex::new(self.owned().clone_ref(py)) })
        })
    }

    /// Returns to a saved state of a run of the same model, any number of times.
    /// Edges and messages that were taken since then stay taken.
    fn restore(&self, py: Python<'_>, snapshot: &Bound<'_, MixedSnapshot>) -> PyResult<()> {
        let snapshot = snapshot.get();
        self.work(py, |run| run.restore(&snapshot.state))?;
        let inputs = snapshot.owned.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.owned().restore(py, &inputs);
        drop(inputs);
        drop(before);
        Ok(())
    }

    fn __repr__(&self) -> String {
        let state = self.run.with(|run| format!("at {} s", run.time()));
        let state = state.unwrap_or_else(|_| "in use".to_owned());
        format!("<rustscape.MixedSimulation of {} {state}>", self.model.analog().name())
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.owned.try_lock().map_or(Ok(()), |owned| owned.traverse(&visit))
    }

    fn __clear__(&self) {
        let before = std::mem::take(&mut *self.owned());
        drop(before);
        // Its functions are gone.
        drop(self.run.take());
    }
}

/// The state of a mixed run at one moment. It can be restored any number of times.
#[pyclass(module = "rustscape", frozen)]
pub struct MixedSnapshot {
    state: session::MixedSnapshot,
    time: f64,
    owned: Mutex<Owned>,
}

#[pymethods]
impl MixedSnapshot {
    /// The time of the snapshot in seconds.
    #[getter]
    fn time(&self) -> f64 {
        self.time
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.MixedSnapshot at {} s>", self.time)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.owned.try_lock().map_or(Ok(()), |owned| owned.traverse(&visit))
    }

    fn __clear__(&self) {
        let own = std::mem::take(&mut *self.owned.lock().unwrap_or_else(PoisonError::into_inner));
        drop(own);
    }
}
