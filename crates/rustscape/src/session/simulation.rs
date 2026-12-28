//! Runs of a compiled model.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::functions::join;
use super::journal::Journal;
use super::live::{Live, Log};
use super::outside::Attached;
use super::quantity::{from_si, rate_to_si, to_si};
use super::{CompiledModel, Error, HostFunction, InputFunction, Options, Outcome, Results};
use crate::analysis::Experiment;
use crate::results::{EnergyReport, Mark, Recording, Results as Recorded, Summary, summary};
use crate::solver::{
    Cancel, ModelMessage, OperatingPoint, Progress, RunProfile, RunTimes, Settings, Simulator,
    Snapshot as State, Start,
};
use crate::units::Unit;
use crate::{Diagnostic, HostError};

type Messages<T> = Result<T, Vec<Diagnostic>>;

fn no_profile() -> Error {
    Diagnostic::error("invalid-request", "this simulation keeps no profile")
        .help("choose the option `profile`")
        .into()
}

fn one(message: Diagnostic) -> Vec<Diagnostic> {
    vec![message]
}

/// A run of a compiled model.
///
/// It can move to another thread. Numbers without a unit are in SI units.
///
/// A simulation is also the pattern for analyses such as
/// [`sweep`](Self::sweep): they make runs of their own from the beginning, with
/// the options, the functions and the present inputs and parameters of this
/// one, which stays as it is.
pub struct Simulation {
    model: CompiledModel,
    options: Options,
    /// On the heap, since simulations are often on the stack, which nested runs
    /// share.
    pub(super) run: Box<Simulator>,
    recording: Recording,
    pub(super) results: Arc<Recorded>,
    pub(super) supplied: Supplied,
    /// The simulation units and compiled models of this run.
    pub(super) units: Option<Attached>,
    lineage: Lineage,
    /// Somebody who watches this run. It is large, and simulations are often on
    /// the stack, which nested runs share.
    pub(super) live: Option<Box<Live>>,
    pub(super) log: Log,
}

/// What the program supplies, by name.
#[derive(Debug, Clone, Default)]
pub(super) struct Supplied {
    functions: BTreeMap<String, HostFunction>,
    inputs: BTreeMap<String, InputFunction>,
}

/// The state of a simulation at one moment, with its input functions.
///
/// It can be restored any number of times.
#[derive(Debug, Clone)]
pub struct Snapshot {
    model: CompiledModel,
    state: State,
    supplied: Supplied,
    branch: Arc<()>,
    mark: Mark,
    log: Log,
    /// How the run was solved, and until when.
    options: (Settings, f64),
}

impl Supplied {
    /// Forgets the functions of inputs that have a value instead.
    pub(super) fn release<'a>(&mut self, names: impl IntoIterator<Item = &'a str>) {
        for name in names {
            self.inputs.remove(name);
        }
    }

    fn has_functions_of(&self, other: &Self) -> bool {
        let same = |((name, own), (other, function)): ((&String, &HostFunction), _)| {
            name == other && HostFunction::is_same(own, function)
        };
        self.functions.len() == other.functions.len()
            && self.functions.iter().zip(&other.functions).all(same)
    }
}

/// Which snapshots the present results still begin with. Each time a snapshot
/// is restored, a new branch begins.
#[derive(Debug)]
struct Lineage {
    /// Earlier branches, and up to which mark the results are the same.
    earlier: Vec<(Arc<()>, Mark)>,
    present: Arc<()>,
}

impl Lineage {
    fn contains(&self, branch: &Arc<()>, mark: &Mark) -> bool {
        let known =
            |(own, limit): &(Arc<()>, Mark)| Arc::ptr_eq(own, branch) && mark.is_within(limit);
        Arc::ptr_eq(&self.present, branch) || self.earlier.iter().any(known)
    }

    /// Begins a branch at a mark.
    fn divide(&mut self, mark: &Mark) {
        let last = std::mem::replace(&mut self.present, Arc::new(()));
        for (_, limit) in &mut self.earlier {
            if !limit.is_within(mark) {
                limit.clone_from(mark);
            }
        }
        self.earlier.push((last, mark.clone()));
        // Nobody can ask for a branch that no snapshot belongs to.
        self.earlier.retain(|(branch, _)| Arc::strong_count(branch) > 1);
    }
}

impl std::fmt::Debug for Simulation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Simulation")
            .field("model", &self.model.name())
            .field("time", &self.time())
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl Simulation {
    pub(super) fn new(model: &CompiledModel, options: &Options) -> Outcome<Self> {
        options.check()?;
        let made = Simulator::new(Arc::clone(model.inner()), options.settings())
            .and_then(|run| Self::around(model.clone(), options.clone(), run));
        made.map_err(|errors| model.source().explain(errors))
    }

    /// Records and measures what a simulator does that has not started.
    pub(super) fn around(model: CompiledModel, options: Options, run: Simulator) -> Messages<Self> {
        let mut run = Box::new(run);
        let faults = model.source().faults().iter().map(|own| own.name.clone());
        let recording = options.recording(faults);
        let results = Arc::new(recording.attach(&mut run)?);
        if options.energy {
            model.meter().attach(&mut run).map_err(one)?;
        }
        if options.profile {
            run.enable_profile();
            run.enable_times();
        }
        if options.threads != 1 {
            run.set_threads(options.threads);
        }
        let units = model.source().units();
        let units = (!units.is_empty()).then(|| units.attach(&mut run, None));
        let mut log = Log::default();
        log.journal = Journal::of(&model, &run);
        Ok(Self {
            model,
            options,
            run,
            recording,
            results,
            supplied: Supplied::default(),
            units,
            lineage: Lineage { earlier: Vec::new(), present: Arc::new(()) },
            live: None,
            log,
        })
    }

    /// Notes the functions that the simulator has already.
    pub(super) fn with_functions(mut self, supplied: &Supplied) -> Self {
        self.supplied = supplied.clone();
        self.note_functions();
        for (name, function) in &supplied.inputs {
            self.log.journal.input_function(name, function);
        }
        if self.units.is_some() {
            self.connect();
        }
        self
    }

    /// Notes the functions of the equations in the journal.
    fn note_functions(&mut self) {
        for (name, function) in &self.supplied.functions {
            self.log.journal.function(name, function);
        }
    }

    /// An error of this simulation, with source lines and the present time.
    pub(super) fn explain(&self, errors: impl Into<Error>) -> Error {
        let error: Error = errors.into();
        let error = error.with_faults(self.state_of_faults());
        self.model.source().explain(error).at_time(self.time())
    }

    /// The model.
    #[must_use]
    pub fn model(&self) -> &CompiledModel {
        &self.model
    }

    /// The options that the simulation was made with.
    #[must_use]
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// The simulator, for functions of the engine that need it.
    #[must_use]
    pub fn inner(&self) -> &Simulator {
        &self.run
    }

    // --- Inputs, parameters and functions

    /// Sets an input or an adjustable parameter from the present time on. The
    /// value is in the given unit, or in SI units without one.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, the unit does not fit, or the value is
    /// not finite.
    pub fn set(&mut self, name: &str, value: f64, unit: Option<&str>) -> Outcome<()> {
        let value = self.change(name, value, unit)?;
        self.log.journal.set(self.is_input(name), name, value);
        self.note(name, value);
        Ok(())
    }

    /// Does the work of [`set`](Self::set) and returns the value in SI units.
    pub(super) fn change(&mut self, name: &str, value: f64, unit: Option<&str>) -> Outcome<f64> {
        // Asking for the present value would call the function of the input.
        if self.is_input(name) || self.run.parameter(name).is_none() {
            return Ok(self.change_ramp(name, value, 0.0, unit)?.0);
        }
        let own = self.model.known_unit(name)?;
        let value = to_si(name, &own, value, unit)?;
        self.run.set_parameter(name, value)?;
        self.touch();
        Ok(value)
    }

    /// The last step is not the last thing that happened.
    fn touch(&mut self) {
        if let Some(live) = &mut self.live {
            live.touch();
        }
    }

    /// Lets an input grow at a constant rate for each second from a value at
    /// the present time on.
    ///
    /// # Errors
    ///
    /// Fails like [`set`](Self::set), and if the name is not an input.
    pub fn set_ramp(
        &mut self,
        name: &str,
        value: f64,
        rate: f64,
        unit: Option<&str>,
    ) -> Outcome<()> {
        let (value, own) = self.change_ramp(name, value, rate, unit)?;
        self.log.journal.input(name, value, own);
        if rate == 0.0 {
            self.note(name, value);
        }
        Ok(())
    }

    fn change_ramp(
        &mut self,
        name: &str,
        value: f64,
        rate: f64,
        unit: Option<&str>,
    ) -> Outcome<(f64, f64)> {
        self.check_input(name)?;
        let own = self.unit(name)?;
        let value = to_si(name, &own, value, unit)?;
        let rate = rate_to_si(name, &own, rate, unit)?;
        self.run.set_input_ramp(name, value, rate)?;
        self.supplied.inputs.remove(name);
        if rate != 0.0 {
            // For analyses, whose runs begin at another time.
            let since = self.time();
            let line = move |time: f64| Ok::<_, HostError>(value + rate * (time - since));
            let line = InputFunction::new(line).continuous();
            self.supplied
                .inputs
                .insert(name.to_owned(), line.with_rate(move |_| Ok::<_, HostError>(rate)));
        }
        self.touch();
        Ok((value, rate))
    }

    fn is_input(&self, name: &str) -> bool {
        self.model.inner().runtime().inputs.contains_key(name)
    }

    fn check_input(&self, name: &str) -> Outcome<()> {
        if !self.is_input(name) {
            self.model.changeable(name)?;
            let text = format!("`{name}` is a parameter and not an input");
            return Err(Diagnostic::error("unknown-name", text).into());
        }
        Ok(())
    }

    /// Lets a function of time supply an input, until the input is set again.
    /// During a run it applies from the present time on.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input, or the unit or the interval of the
    /// function does not fit.
    pub fn set_input_function(&mut self, name: &str, function: InputFunction) -> Outcome<()> {
        self.check_input(name)?;
        let own = self.unit(name)?;
        let solver = function.for_solver(name, &own, self.options.stop)?;
        self.run.set_input_function(name, solver)?;
        self.log.journal.input_function(name, &function);
        self.supplied.inputs.insert(name.to_owned(), function);
        self.touch();
        Ok(())
    }

    /// Supplies a function that the equations of the model call. During a run
    /// it applies from the present time on.
    ///
    /// # Errors
    ///
    /// Fails if the model calls no such function.
    pub fn set_function(&mut self, name: &str, function: HostFunction) -> Outcome<()> {
        if !self.model.functions().iter().any(|own| own.name == name) {
            let text = format!("the model calls no function `{name}`");
            return Err(Diagnostic::error("unknown-name", text).into());
        }
        self.log.journal.function(name, &function);
        self.supplied.functions.insert(name.to_owned(), function);
        self.connect();
        self.touch();
        Ok(())
    }

    /// Gives the functions to the solver if none is missing.
    fn connect(&mut self) {
        if let Ok(Some(functions)) = self.host_functions() {
            self.run.set_host_functions(match &self.units {
                Some(units) => units.functions(functions),
                None => functions,
            });
        }
    }

    /// The functions in the order of the model, if it calls any.
    fn host_functions(&self) -> Result<Option<crate::solver::HostFunctions>, Diagnostic> {
        let hosts = &self.model.inner().model().hosts;
        if hosts.is_empty() {
            return Ok(None);
        }
        let units = self.model.source().units();
        let mut missing = Vec::new();
        let mut functions = Vec::new();
        for (k, host) in hosts.iter().enumerate() {
            match self.supplied.functions.get(&host.name) {
                Some(function) => functions.push(function.clone()),
                // Never called, because the unit has its own.
                None if units.supplies(k) => {
                    functions.push(HostFunction::new(|_| Ok::<_, HostError>(f64::NAN)));
                }
                None => missing.push(format!("`{}`", host.name)),
            }
        }
        if missing.is_empty() {
            return Ok(Some(join(functions)));
        }
        let text = format!("this model needs functions of the program: {}", missing.join(", "));
        Err(Diagnostic::error("missing-host-function", text))
    }

    // --- Running

    /// The present time in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.run.time()
    }

    /// Whether the start of the run has been computed.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.run.moment().is_some()
    }

    /// Finds the values that the run starts from. Advancing does this too if it
    /// was not done before.
    ///
    /// # Errors
    ///
    /// Fails if no consistent values can be found.
    pub fn start(&mut self) -> Outcome<()> {
        self.start_from(&self.model.start().clone())
    }

    pub(super) fn start_from(&mut self, start: &Start) -> Outcome<()> {
        if self.is_started() {
            return Ok(());
        }
        self.host_functions()?;
        let result = self.run.start(start).and_then(|()| self.keep_recorded());
        if result.is_ok() {
            self.log.journal.start(start);
        }
        result.map_err(|errors| self.explain(errors))
    }

    /// Starts from rest, which is searched near these values.
    pub(super) fn rest_near(&mut self, point: &OperatingPoint) -> Outcome<()> {
        self.host_functions()?;
        let result = self.run.rest_near(point).and_then(|()| self.keep_recorded());
        if result.is_ok() {
            self.log.journal.rest(point);
        }
        result.map_err(|errors| self.explain(errors))
    }

    /// Takes over what the simulator has recorded.
    pub(super) fn keep_recorded(&mut self) -> Messages<()> {
        let time = self.run.time();
        exclusive(&mut self.results)?.advance(&mut self.run, time)?;
        Ok(())
    }

    /// Advances to a time in seconds.
    ///
    /// # Errors
    ///
    /// Fails if the time is in the past, the equations cannot be solved, or a
    /// function of the program fails. The simulation then stays at the last good
    /// step, and its results up to there can be read. It can go on once the
    /// cause is removed.
    pub fn advance_to(&mut self, time: f64) -> Outcome<Progress> {
        self.start()?;
        if self.is_followed() {
            return self.advance_followed(time);
        }
        let run = &mut self.run;
        let result = exclusive(&mut self.results).and_then(|results| results.advance(run, time));
        let reached = self.time();
        self.log.journal.advance(time, reached);
        result.map_err(|errors| self.explain(errors))
    }

    /// Does one step of an advance.
    pub(super) fn proceed(&mut self, time: f64) -> Outcome<Option<Progress>> {
        let run = &mut self.run;
        let result = exclusive(&mut self.results).and_then(|results| results.proceed(run, time));
        result.map_err(|errors| self.explain(errors))
    }

    /// Advances by a time in seconds.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_by(&mut self, time: f64) -> Outcome<Progress> {
        self.advance_to(self.time() + time)
    }

    /// Advances to the `stop` time of the options.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn run(&mut self) -> Outcome<Progress> {
        self.advance_to(self.options.stop)
    }

    /// Lets everything happen that the model does at the end, such as
    /// `@(final_step)` in Verilog-A. The run is over then and advances no further.
    /// Models without such events need no end.
    ///
    /// # Errors
    ///
    /// Fails if the run has not started, or the values after these events cannot
    /// be found.
    pub fn finish(&mut self) -> Outcome<()> {
        self.run.finish().map_err(|errors| self.explain(errors))?;
        self.touch();
        self.show_rest();
        Ok(())
    }

    /// Takes what the model has written so far, as with `$display` in Verilog-A.
    pub fn take_messages(&mut self) -> Vec<ModelMessage> {
        self.run.take_messages()
    }

    /// The present value of a variable, input or adjustable parameter, in a unit
    /// or in SI units without one. Derivatives that the model uses are called
    /// `der(x)`. After an input, a parameter or a function was changed, variables
    /// keep their values until the run advances.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, the unit does not fit, or the name is a
    /// variable and the run has not started.
    pub fn value(&self, name: &str, unit: Option<&str>) -> Outcome<f64> {
        let given = || self.run.parameter(name).or_else(|| self.run.input(name));
        let computed = || self.run.value(name).filter(|_| self.is_started());
        // After a change, only inputs and parameters have new values yet.
        let value = if self.run.is_current() {
            computed().or_else(given)
        } else {
            given().or_else(computed)
        };
        self.run.check_host().map_err(|errors| self.explain(errors))?;
        if let (Some(value), None) = (value, unit) {
            return Ok(value);
        }
        let own = self.unit(name)?;
        let value = value.ok_or_else(|| {
            let text = format!("`{name}` has no value before the run starts");
            Diagnostic::error("not-started", text).help("start or advance the simulation first")
        })?;
        Ok(from_si(name, &own, value, unit)?)
    }

    /// Like [`CompiledModel::known_unit`], but finds variables at once.
    fn unit(&self, name: &str) -> Result<Unit, Diagnostic> {
        match self.run.symbol(name) {
            Some(index) => Ok(self.model.unit_at(index)),
            None => self.model.known_unit(name),
        }
    }

    /// A handle that stops this simulation from another thread.
    #[must_use]
    pub fn canceller(&self) -> Cancel {
        self.run.canceller()
    }

    // --- Going back

    /// Saves the present state. This is cheap; results are not copied.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            model: self.model.clone(),
            state: self.run.snapshot(),
            supplied: self.supplied.clone(),
            branch: Arc::clone(&self.lineage.present),
            mark: self.results.mark(),
            log: self.log.clone(),
            options: self.solving(),
        }
    }

    /// The options that decide about the steps.
    fn solving(&self) -> (Settings, f64) {
        (self.options.settings(), self.options.stop)
    }

    /// Returns to a saved state, with the inputs, parameters, input functions
    /// and planned changes of that time. The snapshot can be one of another simulation of the same
    /// compiled model.
    ///
    /// Functions that the equations call stay those of this simulation. If the
    /// other simulation kept no energy accounts, those of this one begin at the
    /// snapshot.
    ///
    /// Results that were recorded since then are dropped. All are dropped if
    /// they do not lead to the snapshot, because it belongs to another
    /// simulation or to a branch that was left.
    ///
    /// # Errors
    ///
    /// Fails if the snapshot belongs to another compiled model, or a simulation
    /// unit cannot return because it cannot save its state.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Outcome<()> {
        if !self.model.is_same(&snapshot.model) {
            let text = "this snapshot belongs to another compiled model";
            return Err(Diagnostic::error("wrong-snapshot", text).into());
        }
        self.go_back(snapshot)?;
        let time = self.time();
        if let Some(live) = &mut self.live {
            live.jump(time);
        }
        self.show_rest();
        Ok(())
    }

    /// Does the work of [`restore`](Self::restore).
    pub(super) fn go_back(&mut self, snapshot: &Snapshot) -> Outcome<()> {
        self.run.restore(&snapshot.state).map_err(|errors| self.explain(errors))?;
        self.supplied.inputs.clone_from(&snapshot.supplied.inputs);
        self.log.clone_from(&snapshot.log);
        if snapshot.options != self.solving() {
            self.log.journal.lose("it went on from a run with other options");
        }
        let result = (|| {
            if self.lineage.contains(&snapshot.branch, &snapshot.mark) {
                exclusive(&mut self.results)?.rewind(&snapshot.mark).map_err(one)?;
                self.lineage.divide(&snapshot.mark);
            } else {
                self.results = Arc::new(self.recording.attach(&mut self.run)?);
                self.lineage = Lineage { earlier: Vec::new(), present: Arc::new(()) };
            }
            Ok(())
        })();
        result.map_err(|errors: Vec<Diagnostic>| self.explain(errors))?;
        if !self.supplied.has_functions_of(&snapshot.supplied) {
            // The values of the snapshot come from other functions.
            self.connect();
            self.note_functions();
        }
        Ok(())
    }

    /// Another simulation in the present state, with the same options and functions
    /// and with everything that was recorded so far. Both then go their own way.
    ///
    /// # Errors
    ///
    /// Fails if a simulation unit cannot save its state.
    pub fn duplicate(&self) -> Outcome<Self> {
        let mut own = Self::new(&self.model, &self.options)?;
        own.supplied.functions.clone_from(&self.supplied.functions);
        own.connect();
        own.go_back(&self.snapshot())?;
        // Whoever goes on first copies them.
        own.results = Arc::clone(&self.results);
        Ok(own)
    }

    // --- What was found

    /// The results so far. They do not change any more, even if the simulation
    /// goes on; it copies them first if they are still in use.
    #[must_use]
    pub fn results(&self) -> Results {
        Results(Arc::clone(&self.results))
    }

    /// Problems that did not prevent the run, with those of the model.
    #[must_use]
    pub fn warnings(&self) -> Vec<Diagnostic> {
        let own = self.run.warnings();
        // Before the start, the run does not know those of the model.
        let own = if own.is_empty() { &self.model.inner().model().warnings } else { own };
        let energy =
            if self.options.energy { self.model.meter().doubts(&self.run) } else { Vec::new() };
        let all = own.iter().cloned().chain(energy);
        all.map(|message| self.model.source().with_line(message)).collect()
    }

    /// Steps, iterations, events and elapsed time so far.
    #[must_use]
    pub fn summary(&self) -> Summary {
        summary(&self.run)
    }

    /// Which components supplied, stored and lost energy so far, in joules.
    ///
    /// # Errors
    ///
    /// Fails if the option `energy` was not chosen.
    pub fn energy(&self) -> Outcome<EnergyReport> {
        if !self.options.energy {
            let text = "this simulation keeps no energy accounts";
            return Err(Diagnostic::error("invalid-request", text)
                .help("choose the option `energy`")
                .into());
        }
        Ok(self.model.meter().report(&self.run)?)
    }

    /// How long the run has spent on each kind of work so far.
    ///
    /// # Errors
    ///
    /// Fails if the option `profile` was not chosen.
    pub fn times(&self) -> Outcome<RunTimes> {
        self.run.times().ok_or_else(no_profile)
    }

    /// Which components the steps, iterations and events so far belong to.
    ///
    /// # Errors
    ///
    /// Fails if the option `profile` was not chosen.
    pub fn profile(&self) -> Outcome<RunProfile> {
        self.run.profile().ok_or_else(no_profile)
    }

    // --- Copies for analyses

    /// What analyses need to make runs like this one from the beginning.
    pub(super) fn experiment(&self) -> Messages<Experiment> {
        let mut experiment = Experiment::new(Arc::clone(self.model.inner()))
            .until(self.options.stop)
            .from_start(self.model.start().clone())
            .with_settings(self.options.settings());
        experiment.hosts = self.host_functions().map_err(one)?;
        if self.units.is_some() {
            let (model, others) = (self.model.clone(), experiment.hosts.clone());
            experiment.prepare = Some(Arc::new(move |run| {
                model.source().units().attach(run, others.clone());
                Ok(())
            }));
        }
        for (name, function) in &self.supplied.inputs {
            let own = self.model.known_unit(name).map_err(one)?;
            let function = function.for_solver(name, &own, self.options.stop).map_err(one)?;
            experiment = experiment.with_input(name, function);
        }
        let inputs = self.model.inner().runtime().inputs.keys();
        for name in inputs.filter(|name| !self.supplied.inputs.contains_key(*name)) {
            experiment = experiment.with(name, self.run.input(name).unwrap_or(0.0));
        }
        for (name, default) in self.model.inner().adjustable() {
            experiment = experiment.with(name, self.run.parameter(name).unwrap_or(*default));
        }
        Ok(experiment)
    }

    /// A simulation like this one that has not started.
    pub(super) fn copy(&self) -> Messages<Self> {
        let run = self.experiment()?.simulator()?;
        let copy = Self::around(self.model.clone(), self.options.clone(), run)?;
        Ok(copy.with_functions(&self.supplied))
    }
}

/// The results for changing them, as a copy if others still use them.
pub(super) fn exclusive(results: &mut Arc<Recorded>) -> Messages<&mut Recorded> {
    if Arc::get_mut(results).is_none() {
        *results = Arc::new(results.duplicate().map_err(one)?);
    }
    Arc::get_mut(results)
        .ok_or_else(|| one(Diagnostic::error("internal", "the results are still in use")))
}
