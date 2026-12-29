//! Runs.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use pyo3::PyTraverseError;
use pyo3::gc::PyVisit;
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyTuple};
use rustscape::analysis::{Free, Trim};
use rustscape::session;
use rustscape::session::{
    OptimiseOptions, Outcome, RunEnd, SampleOutcome, SteadyRequest, ViewOptions,
};
use rustscape::solver::{Cancel, Progress};

use crate::analysis::{
    Design, Linear, Measurement, Stop, Study, Wanted, borrowed, fit, items, noise_total, point,
    response, sample, spectrum,
};
use crate::compiled::CompiledModel;
use crate::data::{Floats, OneOrMore, array, channels, make, matrix};
use crate::digital::written;
use crate::error::{check_callable, messages, raise, unusable};
use crate::exclusive::Exclusive;
use crate::faults;
use crate::functions::{Input, Manner, Owned, equation, failure};
use crate::network::{self, Network};
use crate::notebook;
use crate::optimise::{Question, Search, answer};
use crate::periodic::{self, PeriodicState};
use crate::report::{energy, explanation, method_name, summary};
use crate::results::Results;
use crate::running::detached;
use crate::watch::{self, Watch};

/// One run of a compiled model, which can pause, change its inputs, go back and
/// be analysed.
///
/// Numbers are in SI units unless a unit is named, and times are in seconds.
/// Only one thread at a time can use a simulation; a second one gets an error.
/// Analyses make runs of their own and leave the simulation as it is.
#[pyclass(module = "rustscape", frozen)]
pub struct Simulation {
    run: Exclusive<session::Simulation>,
    /// The functions of the program, which the garbage collector must see.
    owned: Mutex<Owned>,
    model: session::CompiledModel,
    options: session::Options,
    cancel: Cancel,
}

impl Simulation {
    pub fn new(run: session::Simulation, owned: Owned) -> Self {
        Self {
            model: run.model().clone(),
            options: run.options().clone(),
            cancel: run.canceller(),
            run: Exclusive::new(run),
            owned: Mutex::new(owned),
        }
    }

    /// The functions that it owns, to be changed by who uses the run.
    fn owned(&self) -> MutexGuard<'_, Owned> {
        self.owned.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The functions for a copy of the simulation.
    pub fn functions(&self, py: Python<'_>) -> Owned {
        self.owned().clone_ref(py)
    }

    /// Does something short with the run.
    fn with<T>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::Simulation) -> Outcome<T>,
    ) -> PyResult<T> {
        let done = self.run.with(work).map_err(|refusal| unusable(py, "simulation", refusal))?;
        done.map_err(|error| raise(py, &error))
    }

    /// Does something with the run that takes time or calls functions, without
    /// the lock of the interpreter.
    pub fn work<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::Simulation) -> Outcome<T> + Send,
    ) -> PyResult<T> {
        let done = self.run.with(|run| detached(py, || work(run)));
        let done = done.map_err(|refusal| unusable(py, "simulation", refusal))??;
        done.map_err(|error| raise(py, &error))
    }

    /// Uses the run without the lock of the interpreter, together with others.
    pub fn exclusive(&self) -> &Exclusive<session::Simulation> {
        &self.run
    }

    fn advance(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&mut session::Simulation) -> Outcome<Progress> + Send,
    ) -> PyResult<&'static str> {
        self.work(py, work).map(ending)
    }
}

/// How an advance ended.
pub fn ending(progress: Progress) -> &'static str {
    match progress {
        Progress::Reached => "reached",
        Progress::Cancelled => "cancelled",
        Progress::Paused => "paused",
        Progress::Finished => "finished",
    }
}

#[pymethods]
impl Simulation {
    /// The model.
    #[getter]
    fn model(&self) -> CompiledModel {
        CompiledModel(self.model.clone())
    }

    /// The options that the simulation was made with.
    #[getter]
    fn options<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let (own, options) = (&self.options, PyDict::new(py));
        options.set_item("stop", own.stop)?;
        options.set_item("rtol", own.rtol)?;
        options.set_item("atol", own.atol)?;
        options.set_item("method", method_name(own.method))?;
        options.set_item("max_step", own.max_step)?;
        options.set_item("record", &own.record)?;
        options.set_item("without", &own.without)?;
        options.set_item("interval", own.interval)?;
        options.set_item("events", own.events)?;
        options.set_item("conserve_impulses", own.conserve_impulses)?;
        options.set_item("energy", own.energy)?;
        options.set_item("memory_limit", own.memory_limit)?;
        options.set_item("threads", own.threads)?;
        Ok(options)
    }

    /// Sets an input or an adjustable parameter from now on, in a unit or in SI
    /// units. It takes the place of an input function.
    #[pyo3(signature = (name, value, unit=None))]
    fn set(&self, py: Python<'_>, name: &str, value: f64, unit: Option<&str>) -> PyResult<()> {
        self.with(py, |run| {
            run.set(name, value, unit)?;
            let before = self.owned().release_input(name);
            drop(before);
            Ok(())
        })
    }

    /// Lets an input grow from a value at a constant rate for each second.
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
            run.set_ramp(name, value, rate, unit)?;
            let before = self.owned().release_input(name);
            drop(before);
            Ok(())
        })
    }

    /// Lets a fault begin now that was chosen with `from = call`. Its name is
    /// without values, such as `lamp.burnt`.
    fn start_fault(&self, py: Python<'_>, fault: &str) -> PyResult<()> {
        self.with(py, |run| run.start_fault(fault))
    }

    /// Ends a fault that was chosen with `from = call`.
    fn end_fault(&self, py: Python<'_>, fault: &str) -> PyResult<()> {
        self.with(py, |run| run.end_fault(fault))
    }

    /// When faults began and ended until now, as a list of `FaultChange`. For a
    /// condition, it is the time when it became true.
    #[getter]
    fn fault_changes<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        faults::changes(py, &self.with(py, |run| Ok(run.fault_changes()))?)
    }

    /// Lets a function of the time in seconds supply an input from now on.
    ///
    /// The function must depend on nothing but the time. If it raises an
    /// exception, the run stops at its last good step with an `Error` that has
    /// the exception as `original` and `__cause__`.
    ///
    /// Args:
    ///     name: The input.
    ///     function: Takes the time and returns the value.
    ///     every: Seconds between samples, `stop`/100 if not given. The input
    ///         keeps each value until the next.
    ///     continuous: Declares that the function is smooth, so that the solver
    ///         asks for its value at any time.
    ///     rate: A function for the rate of change for each second, where the
    ///         model needs it.
    ///     unit: The unit of the values, if not the SI unit.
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
            run.set_input_function(name, input.function.clone())?;
            let before = self.owned().set_input(name, input);
            drop(before);
            Ok(())
        })
    }

    /// Supplies a function that the equations of the model call. Arguments and
    /// result are in SI units, and the result must depend on nothing else.
    fn set_function(&self, py: Python<'_>, name: &str, function: Bound<'_, PyAny>) -> PyResult<()> {
        check_callable("function", &function)?;
        let (function, owned) = equation(py, function.unbind())?;
        self.with(py, |run| {
            run.set_function(name, function)?;
            let before = self.owned().set_function(name, owned);
            drop(before);
            Ok(())
        })
    }

    /// Finds the values that the run starts from. Advancing does this too.
    fn start(&self, py: Python<'_>) -> PyResult<()> {
        self.work(py, session::Simulation::start)
    }

    /// Advances to a time in seconds. Returns `reached`, or `cancelled` if a
    /// `Canceller` stopped the run, which can then go on. A program in Verilog-A
    /// can also cause `paused`, after which the run can go on, and `finished`.
    fn advance_to(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_to(time))
    }

    /// Advances by a time in seconds, like `advance_to`.
    fn advance_by(&self, py: Python<'_>, time: f64) -> PyResult<&'static str> {
        self.advance(py, |run| run.advance_by(time))
    }

    /// Advances to the `stop` time of the options, like `advance_to`.
    fn run(&self, py: Python<'_>) -> PyResult<&'static str> {
        self.advance(py, session::Simulation::run)
    }

    /// Advances to a time like `advance_to`, but returns after about so many
    /// seconds of the clock, for a program that has something else to do in
    /// between. None means that there is more to do: call it again with the same
    /// time. The results do not depend on how often it returns.
    fn advance_for(
        &self,
        py: Python<'_>,
        time: f64,
        seconds: f64,
    ) -> PyResult<Option<&'static str>> {
        Ok(self.work(py, |run| run.advance_for(time, seconds))?.map(ending))
    }

    /// Lets somebody look at the run while it goes on, with a `Watch`. This
    /// never changes the results. An earlier watch gets no more pictures.
    ///
    /// Args:
    ///     variables: Patterns of variables whose values are in each picture.
    ///         They need not be recorded.
    ///     rate: The most pictures in a second of the clock.
    ///     pace: Seconds of the model in a second of the clock. Without it, the
    ///         run is as fast as it can be.
    ///     paused: Whether the run waits at its start until `Watch.resume`.
    #[pyo3(signature = (variables=Vec::new(), *, rate=60.0, pace=None, paused=false))]
    #[pyo3(text_signature = "($self, variables=(), *, rate=60.0, pace=None, paused=False)")]
    fn watch(
        &self,
        py: Python<'_>,
        variables: Vec<String>,
        rate: f64,
        pace: Option<f64>,
        paused: bool,
    ) -> PyResult<Watch> {
        let options = session::WatchOptions { variables, rate, pace, paused };
        self.with(py, |run| run.watch(&options)).map(Watch::new)
    }

    /// Starts the run to the `stop` time in a thread of its own and shows it in a
    /// notebook while it goes on, as a `LiveRun`. Whoever looks can let it wait,
    /// choose its pace, end it, and change inputs. This needs
    /// `rustscape[notebook]`.
    ///
    /// The results are those of `run` if nobody changes an input.
    ///
    /// Args:
    ///     variables: Patterns of variables whose curves are shown, some of the
    ///         outermost parts if not given.
    ///     inputs: Inputs and adjustable parameters that get a slider, with their
    ///         limits as `(0, 10)` in SI units or `(0, 10, "kW")`.
    ///     pace: Seconds of the model in a second of the clock. Without it, the
    ///         run is as fast as it can be.
    ///     paused: Whether the run waits at its start until somebody lets it go on.
    ///     title: The title. Without it, this is the name of the model.
    #[pyo3(signature = (variables=None, *, inputs=None, pace=None, paused=false, title=None))]
    fn live<'py>(
        slf: &Bound<'py, Self>,
        variables: Option<Vec<String>>,
        inputs: Option<Bound<'py, PyAny>>,
        pace: Option<f64>,
        paused: bool,
        title: Option<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        notebook::live(slf.py(), "start", (slf, variables, inputs, pace, paused, title))
    }

    /// For the live view: a page of at most `limit` bytes that draws the bodies, and
    /// what was made simpler for it.
    #[pyo3(name = "_stage")]
    fn stage(&self, py: Python<'_>, limit: usize) -> PyResult<(String, Vec<String>)> {
        let own = self.work(py, |run| run.stage_within(limit))?;
        Ok((own.page, own.left_out))
    }

    /// The changes of inputs and adjustable parameters since the start, as a list
    /// of `InputChange`, as far as they took place while somebody watched or came
    /// from `repeat`.
    #[getter]
    fn changes<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        watch::changes(py, &self.with(py, |run| Ok(run.changes().to_vec()))?)
    }

    /// Lets changes happen that `changes` of another run returned. With the same
    /// compiled model, options, inputs and advances, all results are the same to
    /// the last bit.
    fn repeat(&self, py: Python<'_>, changes: Vec<watch::Given>) -> PyResult<()> {
        let changes = watch::given(changes);
        self.with(py, |run| run.repeat(&changes))
    }

    /// Lets everything happen that the model does at the end, such as
    /// `@(final_step)` in Verilog-A. The run is over then and advances no
    /// further. Models without such events need no end.
    fn finish(&self, py: Python<'_>) -> PyResult<()> {
        self.work(py, session::Simulation::finish)
    }

    /// Takes what the model has written since the start or the last call, for
    /// example with `$display` in Verilog-A, as a list of `ModelMessage`.
    fn take_messages<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        written(py, &self.with(py, |run| Ok(run.take_messages()))?)
    }

    /// The present time in seconds.
    #[getter]
    fn time(&self, py: Python<'_>) -> PyResult<f64> {
        self.with(py, |run| Ok(run.time()))
    }

    /// Whether the start of the run has been computed.
    #[getter]
    fn is_started(&self, py: Python<'_>) -> PyResult<bool> {
        self.with(py, |run| Ok(run.is_started()))
    }

    /// The present value of a variable, input or adjustable parameter, in a
    /// unit or in SI units.
    #[pyo3(signature = (name, unit=None))]
    fn value(&self, py: Python<'_>, name: &str, unit: Option<&str>) -> PyResult<f64> {
        self.work(py, |run| run.value(name, unit))
    }

    /// Saves the present state. This is cheap; results are not copied.
    fn snapshot(&self, py: Python<'_>) -> PyResult<Snapshot> {
        self.with(py, |run| {
            let (state, time) = (run.snapshot(), run.time());
            Ok(Snapshot { state, time, owned: Mutex::new(self.functions(py)) })
        })
    }

    /// Returns to a saved state, with the inputs, parameters, input functions
    /// and results of that time.
    fn restore(&self, py: Python<'_>, snapshot: &Bound<'_, Snapshot>) -> PyResult<()> {
        let snapshot = snapshot.get();
        self.work(py, |run| run.restore(&snapshot.state))?;
        let inputs = snapshot.owned.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.owned().restore(py, &inputs);
        drop(inputs);
        drop(before);
        Ok(())
    }

    /// A handle that stops the run from another thread.
    fn canceller(&self) -> Canceller {
        Canceller(self.cancel.clone())
    }

    /// The results so far. They stay as they are if the simulation goes on.
    #[getter]
    fn results(&self, py: Python<'_>) -> PyResult<Results> {
        self.with(py, |run| Ok(Results(run.results())))
    }

    /// Writes a page in HTML that shows the mechanisms of the model in motion.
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
        self.work(py, |run| run.save_view(path, &options))
    }

    /// The mechanisms of the model in motion, as a `Motion` that a notebook shows.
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
        let (page, notes) = self.work(py, |run| notebook::page(run, &options, limit))?;
        let name = options.title.unwrap_or_else(|| self.model.name().to_owned());
        notebook::call(py, "Motion", (name, page, PyTuple::new(py, notes)?, height))
    }

    /// What a notebook shows.
    #[pyo3(name = "_repr_html_")]
    fn shown<'py>(slf: &Bound<'py, Self>) -> PyResult<Bound<'py, PyAny>> {
        let model = slf.getattr("model")?.getattr("_repr_html_")?;
        notebook::call(slf.py(), "show_simulation", (slf, model))
    }

    /// Problems that did not prevent the run, as a list of `Message`.
    #[getter]
    fn warnings<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyAny>>> {
        messages(py, &self.with(py, |run| Ok(run.warnings()))?)
    }

    /// Steps, iterations, events and elapsed time so far, as a `Summary`.
    fn summary<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        summary(py, &self.with(py, |run| Ok(run.summary()))?)
    }

    /// Which components supplied, stored and lost energy so far, as an
    /// `EnergyReport`. This needs the option `energy`.
    fn energy<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        energy(py, &self.with(py, |run| run.energy())?)
    }

    /// Why a variable has its value at a time in seconds, as an `Explanation`:
    /// the equation that determines it, with its terms. The run is made again up
    /// to this time, so functions of the program must give the same results
    /// again; the simulation itself stays as it is.
    fn explain_value<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        time: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = self.work(py, |run| Ok((&run.explain_value(name, time)?).into()))?;
        explanation(py, &found)
    }

    /// What a change of a variable over a span in seconds comes from, as an
    /// `Explanation`: states that were changing already, inputs, the time and
    /// events. The contributions and the remainder add up to the change.
    #[pyo3(signature = (name, start, end))]
    fn explain_change<'py>(
        &self,
        py: Python<'py>,
        name: &str,
        start: f64,
        end: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = self.work(py, |run| Ok((&run.explain_change(name, start, end)?).into()))?;
        explanation(py, &found)
    }

    /// What made a span of the run slow, as an `Explanation`: which variables
    /// limited the steps, which events came again and again, and which equations
    /// could not be solved at once.
    fn explain_slow<'py>(
        &self,
        py: Python<'py>,
        start: f64,
        end: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found = self.work(py, |run| Ok((&run.explain_slow(start, end)?).into()))?;
        explanation(py, &found)
    }

    /// Finds values at which every state of the model rests, as an
    /// `OperatingPoint`.
    fn operating_point<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let found = self.work(py, |run| run.operating_point())?;
        point(py, found, self.functions(py))
    }

    /// The same for an analysis around the point: `operating-point`,
    /// `transient`, `frequency` or `noise`. This makes a difference only for
    /// programs in Verilog-A that ask for the kind of analysis.
    fn operating_point_for<'py>(
        &self,
        py: Python<'py>,
        analysis: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        let found =
            self.work(py, |run| run.operating_point_for(session::analysis_kind(analysis)?))?;
        point(py, found, self.functions(py))
    }

    /// Finds inputs and parameters that hold the model at rest in a wanted
    /// condition, as an `OperatingPoint`. All numbers are in SI units.
    ///
    /// Args:
    ///     fixed: Variables, or derivatives such as `der(x)`, with the values
    ///         that they must have.
    ///     free: As many inputs and adjustable parameters to solve for, as
    ///         names or as `Unknown`.
    ///     moving: States that need not rest.
    #[pyo3(signature = (fixed, free, moving=Vec::new()))]
    #[pyo3(text_signature = "($self, fixed, free, moving=())")]
    fn trim<'py>(
        &self,
        py: Python<'py>,
        fixed: &Bound<'py, PyAny>,
        free: Vec<Wanted>,
        moving: Vec<String>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let free =
            free.into_iter().map(|Wanted { name, guess, bounds }| Free { name, guess, bounds });
        let request = Trim { fixed: items(fixed)?, free: free.collect(), moving };
        let found = self.work(py, |run| run.trim(&request))?;
        point(py, found, self.functions(py))
    }

    /// The linear model of small changes around the present values, from inputs
    /// or adjustable parameters to variables.
    fn linearise(
        &self,
        py: Python<'_>,
        inputs: Vec<String>,
        outputs: Vec<String>,
    ) -> PyResult<Linear> {
        let (inputs, outputs) = (borrowed(&inputs), borrowed(&outputs));
        self.work(py, |run| run.linearise(&inputs, &outputs)).map(Linear)
    }

    /// The density of the noise at an output around the present values, at
    /// frequencies in Hz, as a `NoiseSpectrum`. With an `input`, noise is also
    /// referred to that. `operating_point_for("noise")` gives a point at rest.
    #[pyo3(signature = (output, frequencies, *, input=None))]
    fn noise<'py>(
        &self,
        py: Python<'py>,
        output: &str,
        frequencies: Floats,
        input: Option<&str>,
    ) -> PyResult<Bound<'py, PyAny>> {
        spectrum(py, self.work(py, |run| run.noise(output, input, &frequencies.0))?)
    }

    /// The noise at an output between two frequencies in Hz, as a `NoiseTotal`.
    /// The lower one can be zero.
    fn noise_total<'py>(
        &self,
        py: Python<'py>,
        output: &str,
        lowest: f64,
        highest: f64,
    ) -> PyResult<Bound<'py, PyAny>> {
        noise_total(py, self.work(py, |run| run.noise_total(output, lowest, highest))?)
    }

    /// The network between the ports of the model for small changes around the present
    /// values, as a `Network`. `operating_point()` gives a point at rest.
    ///
    /// A port is a component `rf.port` of the package `rf`, or another one with the
    /// parameters `port_number` and `R`.
    ///
    /// Args:
    ///     frequencies: Frequencies in Hz that rise.
    ///     files: What parts such as `rf.two_port` do, by their names: a `Network`, or a
    ///         `NetworkFile` to say more.
    ///     noise: Computes noise too.
    ///     group_delay: Computes exact group delays too.
    ///     temperature: The temperature of parts with losses in K.
    ///     temperatures: Temperatures of single parts by their names.
    #[pyo3(signature = (
        frequencies, *, files=None, noise=false, group_delay=false, temperature=290.0,
        temperatures=None
    ))]
    #[expect(clippy::too_many_arguments, reason = "they are named in Python")]
    fn s_parameters(
        &self,
        py: Python<'_>,
        frequencies: Floats,
        files: Option<&Bound<'_, PyAny>>,
        noise: bool,
        group_delay: bool,
        temperature: f64,
        temperatures: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Network> {
        let options = network::options(files, noise, group_delay, temperature, temperatures)?;
        self.work(py, |run| run.radio_network(&frequencies.0, &options)).map(Network)
    }

    /// A state that repeats, found by harmonic balance with the present inputs and
    /// parameters, as a `PeriodicState`.
    ///
    /// Args:
    ///     tones: One frequency in Hz or two with which the sources repeat, or for an
    ///         oscillator a guess.
    ///     harmonics: The highest harmonic to keep, for all tones or for each; without
    ///         it, 20 with one tone and 7 with two.
    ///     order: Of the products of two tones, keeps those with `|a| + |b|` up to this.
    ///     oscillation: The variable that shows the oscillation of a model that
    ///         oscillates by itself.
    ///     drives: Waves for inputs, as a list of `Drive`.
    ///     tolerance: How exact the equations are solved.
    ///     iterations: The most iterations of one attempt.
    ///     points: Least number of moments in each period at which the equations are
    ///         evaluated.
    #[pyo3(signature = (
        tones, *, harmonics=None, order=None, oscillation=None, drives=None, tolerance=1e-9,
        iterations=100, points=None
    ))]
    #[expect(clippy::too_many_arguments, reason = "they are named in Python")]
    fn periodic_state(
        &self,
        py: Python<'_>,
        tones: OneOrMore,
        harmonics: Option<Bound<'_, PyAny>>,
        order: Option<u32>,
        oscillation: Option<String>,
        drives: Option<Vec<Bound<'_, PyAny>>>,
        tolerance: f64,
        iterations: u32,
        points: Option<u32>,
    ) -> PyResult<PeriodicState> {
        let request = SteadyRequest {
            order,
            oscillation,
            tolerance,
            iterations,
            points,
            ..periodic::request(tones, harmonics, drives)?
        };
        self.work(py, |run| run.steady_state(&request)).map(PeriodicState)
    }

    /// Runs the model over time from a state for some periods and tells how far it moves
    /// away, as a `Followed`. If the difference grows, a real system would leave the state.
    fn follow_periodic<'py>(
        &self,
        py: Python<'py>,
        state: &PeriodicState,
        periods: u32,
    ) -> PyResult<Bound<'py, PyAny>> {
        periodic::followed(py, self.work(py, |run| run.follow_steady(&state.0, periods))?)
    }

    /// The oscillation of an output that the sources of a program in Verilog-A
    /// cause together, at frequencies in Hz, as a `FrequencyResponse` with
    /// amplitudes in the SI unit of the output. Only those sources count that act
    /// in the named analysis, as in `ac_stim("ac", 1)`.
    #[pyo3(signature = (output, frequencies, *, analysis="ac"))]
    fn stimulated<'py>(
        &self,
        py: Python<'py>,
        output: &str,
        frequencies: Floats,
        analysis: &str,
    ) -> PyResult<Bound<'py, PyAny>> {
        response(py, self.work(py, |run| run.stimulated(output, analysis, &frequencies.0))?)
    }

    /// Computes a run to the `stop` time for each sample of a design. Returns a
    /// list of `Sample` in the order of the design, which does not depend on the
    /// number of threads. A sample that fails has its own error.
    ///
    /// Args:
    ///     design: The samples.
    ///     outputs: Names of what to keep at the end of each run.
    ///     threads: Number of threads, 0 for one on each processor.
    ///     keep: Whether to keep the whole results of each run.
    ///     stop: Stops the sweep early.
    ///     progress: Is called with the number of finished samples and that of
    ///         all samples, from any thread but only one at a time.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (design, outputs, *, threads=0, keep=false, stop=None, progress=None))]
    fn sweep<'py>(
        &self,
        py: Python<'py>,
        design: &Bound<'py, Design>,
        outputs: Vec<String>,
        threads: usize,
        keep: bool,
        stop: Option<&Bound<'py, Stop>>,
        progress: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        let study = Study::new(threads, keep, stop, progress)?;
        let (design, names) = (&design.get().0, borrowed(&outputs));
        let samples = self.work(py, |run| run.sweep(design, &names, &study.options))?;
        study.check()?;
        let convert = |own: session::Sample<RunEnd>| {
            let head = (own.index, own.values);
            match own.outcome {
                SampleOutcome::Done(end) => {
                    let ends = PyDict::new(py);
                    let mut pairs = outputs.iter().zip(end.outputs);
                    pairs.try_for_each(|(name, value)| ends.set_item(name, value))?;
                    let end = (Some(ends), end.results.map(Results), None);
                    sample(py, head, "done", end, None)
                }
                SampleOutcome::Failed(error) => {
                    sample(py, head, "failed", (None, None, None), Some(raise(py, &error)))
                }
                SampleOutcome::Cancelled => sample(py, head, "cancelled", (None, None, None), None),
            }
        };
        samples.into_iter().map(convert).collect()
    }

    /// Like `sweep`, but calls `compute` with a new simulation for each sample,
    /// which has not started yet, and keeps what it returns as `value`. This is
    /// the way to study operating points or linear models.
    #[pyo3(signature = (design, compute, *, threads=0, stop=None, progress=None))]
    fn sweep_with<'py>(
        &self,
        py: Python<'py>,
        design: &Bound<'py, Design>,
        compute: &Bound<'py, PyAny>,
        threads: usize,
        stop: Option<&Bound<'py, Stop>>,
        progress: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Vec<Bound<'py, PyAny>>> {
        check_callable("compute", compute)?;
        let study = Study::new(threads, false, stop, progress)?;
        let (compute, owned) = (compute.clone().unbind(), self.functions(py));
        let work = |run: &mut session::Simulation| {
            // The function gets the run itself, and leaves one that is not used.
            let other = run.model().simulate(run.options())?;
            let run = std::mem::replace(run, other);
            let result = Python::attach(|py| {
                let own = Simulation::new(run, owned.clone_ref(py));
                let result = compute.call1(py, (own,));
                // Notes those that must end everything.
                result.inspect_err(|error| drop(failure(py, error.clone_ref(py))))
            });
            Ok(result)
        };
        let design = &design.get().0;
        let samples = self.work(py, |run| run.sweep_with(design, &study.options, work))?;
        study.check()?;
        let convert = |own: session::Sample<PyResult<Py<PyAny>>>| {
            let (head, nothing) = ((own.index, own.values), (None, None, None));
            match own.outcome {
                SampleOutcome::Done(Ok(value)) => {
                    sample(py, head, "done", (None, None, Some(value)), None)
                }
                SampleOutcome::Done(Err(error)) => sample(py, head, "failed", nothing, Some(error)),
                SampleOutcome::Failed(error) => {
                    sample(py, head, "failed", nothing, Some(raise(py, &error)))
                }
                SampleOutcome::Cancelled => sample(py, head, "cancelled", nothing, None),
            }
        };
        samples.into_iter().map(convert).collect()
    }

    /// Outputs at times in seconds and their derivatives by inputs and
    /// adjustable parameters, as `Sensitivities`.
    fn sensitivities<'py>(
        &self,
        py: Python<'py>,
        outputs: Vec<String>,
        parameters: Vec<String>,
        times: Floats,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (names, by) = (borrowed(&outputs), borrowed(&parameters));
        let found = self.work(py, |run| run.sensitivities(&names, &by, &times.0))?;
        let shape = (found.times.len(), outputs.len(), parameters.len());
        let slopes = found.slopes.iter().flat_map(|own| own.values.iter().copied()).collect();
        let fields = (
            array(py, found.times)?,
            channels(py, &found.outputs)?,
            channels(py, &found.parameters)?,
            matrix(py, &found.values)?,
            array(py, slopes)?.call_method1("reshape", (shape,))?,
            messages(py, &found.warnings)?,
        );
        make(py, "Sensitivities", fields)
    }

    /// Finds the parameters with which this simulation agrees best with
    /// measurements, as a `Fit`; see the function `fit`.
    #[pyo3(signature = (
        measurements, unknowns, *, evaluations=100, tolerance=1e-8, confidence=0.95, progress=None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn fit<'py>(
        slf: Bound<'py, Self>,
        measurements: Vec<Measurement>,
        unknowns: Vec<Wanted>,
        evaluations: usize,
        tolerance: f64,
        confidence: f64,
        progress: Option<Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let (py, trials) = (slf.py(), vec![(slf, measurements)]);
        fit(py, trials, unknowns, evaluations, tolerance, confidence, progress)
    }

    /// Finds the values of adjustable parameters and inputs that make a measure of
    /// a run as small or as large as possible while limits hold, as an `Optimum`.
    /// All numbers are in SI units.
    ///
    /// The runs begin like this one, with its options, functions and present
    /// values. If no design keeps all limits, the answer says so.
    ///
    /// Args:
    ///     parameters: What can be chosen, a list of `DesignParameter`.
    ///     goals: One `Goal`, or a list of two.
    ///     limits: What must hold, a list of `Limit`.
    ///     cases: Values of parameters and inputs with which the design has to work,
    ///         such as `{"light": {"load": 1}, "heavy": {"load": 1.5}}`.
    ///     starts: From how many places the search with derivatives starts.
    ///     seed: Chooses the random numbers.
    ///     runs: About how many runs the search may take.
    ///     combinations: Up to so many combinations of whole numbers, lists and
    ///         parts are all computed.
    ///     points: How many designs a curve for two goals has.
    ///     tolerance: The search ends when parameters change by less than this part
    ///         of their range.
    ///     threads: Number of threads, 0 for one on each processor.
    ///     stop: Stops the search early. The best design so far is the answer.
    ///     progress: Is called with a `SearchProgress` now and then, from the thread
    ///         that called this method. If it raises, the search ends.
    #[allow(clippy::too_many_arguments)]
    #[pyo3(signature = (
        parameters, goals, limits=None, *, cases=None, starts=8, seed=1, runs=20000,
        combinations=10000, points=11, tolerance=1e-6, threads=0, stop=None, progress=None
    ))]
    #[pyo3(text_signature = "($self, parameters, goals, limits=(), *, cases=None, starts=8, \
        seed=1, runs=20000, combinations=10000, points=11, tolerance=1e-06, threads=0, \
        stop=None, progress=None)")]
    fn optimise<'py>(
        &self,
        py: Python<'py>,
        parameters: &Bound<'py, PyAny>,
        goals: &Bound<'py, PyAny>,
        limits: Option<&Bound<'py, PyAny>>,
        cases: Option<&Bound<'py, PyAny>>,
        starts: usize,
        seed: u64,
        runs: usize,
        combinations: usize,
        points: usize,
        tolerance: f64,
        threads: usize,
        stop: Option<&Bound<'py, Stop>>,
        progress: Option<&Bound<'py, PyAny>>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let question = Question::new(parameters, goals, limits, cases)?;
        let options = OptimiseOptions {
            starts,
            seed,
            runs,
            combinations,
            points,
            tolerance,
            threads,
            ..OptimiseOptions::default()
        };
        let search = Search::new(options, stop, progress)?;
        let functions = search.functions(py, &question, &self.functions(py));
        let (problem, functions) = (&question.problem, &functions);
        let found = self.run.with(|run| {
            search.run(py, &question, move |options| run.optimise_with(problem, options, functions))
        });
        let found = found.map_err(|refusal| unusable(py, "simulation", refusal))??;
        answer(py, &question, found)
    }

    fn __repr__(&self) -> String {
        let state = self.run.with(|run| format!("at {} s", run.time()));
        let state = state.unwrap_or_else(|_| "in use".to_owned());
        format!(
            "<rustscape.Simulation of {} {state} of {} s>",
            self.model.name(),
            self.options.stop
        )
    }

    /// Never waits. What it does not show counts as used.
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

/// The state of a simulation at one moment. It can be restored any number of
/// times, also into another simulation of the same compiled model.
#[pyclass(module = "rustscape", frozen)]
pub struct Snapshot {
    state: session::Snapshot,
    time: f64,
    owned: Mutex<Owned>,
}

#[pymethods]
impl Snapshot {
    /// The time of the snapshot in seconds.
    #[getter]
    fn time(&self) -> f64 {
        self.time
    }

    fn __repr__(&self) -> String {
        format!("<rustscape.Snapshot at {} s>", self.time)
    }

    fn __traverse__(&self, visit: PyVisit<'_>) -> Result<(), PyTraverseError> {
        self.owned.try_lock().map_or(Ok(()), |owned| owned.traverse(&visit))
    }

    fn __clear__(&self) {
        let own = std::mem::take(&mut *self.owned.lock().unwrap_or_else(PoisonError::into_inner));
        drop(own);
    }
}

/// Stops a simulation or a digital run from any thread at any time.
#[pyclass(module = "rustscape", frozen)]
pub struct Canceller(pub Cancel);

#[pymethods]
impl Canceller {
    /// Asks the run to end after its current step. If nothing is running, the
    /// next advance stops at once.
    fn cancel(&self) {
        self.0.cancel();
    }
}
