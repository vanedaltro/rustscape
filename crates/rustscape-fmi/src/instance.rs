//! One instance of a unit: the states of the standard and what is allowed in
//! them.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustscape_ir::Diagnostic;
use rustscape_solve::{Exchange, Progress, Sampling, SavedExchange, Simulator, Snapshot, Start};

use crate::interface::{Entry, Place};
use crate::standard::Status;
use crate::unit::{Unit, text};

/// Why a function has no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// The equations have no solution for these values. Others can be tried.
    Discard(String),
    /// Anything else.
    Error(String),
}

/// The result of a function.
pub type Outcome<T = ()> = Result<T, Failure>;

/// A message for the importing tool.
pub type Message = (Status, String);

fn error<T>(text: impl Into<String>) -> Outcome<T> {
    Err(Failure::Error(text.into()))
}

fn failed(errors: impl AsRef<[Diagnostic]>) -> Failure {
    Failure::Error(text(errors.as_ref()))
}

fn discarded(errors: impl AsRef<[Diagnostic]>) -> Failure {
    Failure::Discard(text(errors.as_ref()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Instantiated,
    Initialization,
    /// Events can happen.
    Event,
    /// Another solver integrates.
    Continuous,
    /// Between steps of Co-Simulation.
    Step,
    Terminated,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Instantiated => "before the initialization",
            Self::Initialization => "in Initialization Mode",
            Self::Event => "in Event Mode",
            Self::Continuous => "in Continuous-Time Mode",
            Self::Step => "in Step Mode",
            Self::Terminated => "after the end",
        }
    }
}

/// How the importing tool starts a run.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Initialization {
    /// The relative tolerance, if the tool chooses one.
    pub tolerance: Option<f64>,
    /// When the run starts, in seconds.
    pub start: f64,
    /// When it stops, if this is known.
    pub stop: Option<f64>,
}

/// Everything that was set.
#[derive(Debug, Clone)]
struct Setup {
    initialization: Initialization,
    /// Initial values that replace those of the model, by variable.
    starts: BTreeMap<usize, f64>,
    parameters: Vec<f64>,
    /// Value and rate of change.
    inputs: Vec<(f64, f64)>,
}

/// The model at work.
enum Run {
    Exchange(Box<Exchange>),
    Simulation(Box<Simulator>),
}

#[derive(Debug, Clone)]
enum SavedRun {
    Exchange(Box<SavedExchange>),
    Simulation(Box<Snapshot>),
}

/// The complete state of an instance at one moment.
#[derive(Debug, Clone)]
pub struct Saved {
    phase: Phase,
    setup: Setup,
    run: Option<SavedRun>,
}

/// What an event changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventUpdate {
    /// States have new values.
    pub values_changed: bool,
    /// States have new nominal values.
    pub nominals_changed: bool,
    /// The time of the next event, if it is known.
    pub next: Option<f64>,
}

/// One run of a unit by another tool.
///
/// The functions are those of the standard with the same names. Each refuses to
/// work in a state in which the standard does not allow it.
pub struct Instance {
    unit: Arc<Unit>,
    /// Whether another solver integrates.
    exchange: bool,
    phase: Phase,
    setup: Setup,
    /// Exists from the first time that a value is needed.
    run: Option<Run>,
    messages: Vec<Message>,
    /// How many warnings of the run have been passed on.
    told: usize,
}

impl Instance {
    /// An instance whose states another solver integrates.
    ///
    /// # Errors
    ///
    /// Fails if the unit was not exported for Model Exchange.
    pub fn model_exchange(unit: Arc<Unit>) -> Outcome<Self> {
        if unit.package.exchange.is_none() {
            return error("this unit is only for Co-Simulation");
        }
        Ok(Self::new(unit, true))
    }

    /// An instance that contains its solver.
    ///
    /// # Errors
    ///
    /// Fails if the unit was not exported for Co-Simulation.
    pub fn co_simulation(unit: Arc<Unit>) -> Outcome<Self> {
        if !unit.package.simulation {
            return error("this unit is only for Model Exchange");
        }
        Ok(Self::new(unit, false))
    }

    fn new(unit: Arc<Unit>, exchange: bool) -> Self {
        let setup = Setup::new(&unit);
        let phase = Phase::Instantiated;
        Self { unit, exchange, phase, setup, run: None, messages: Vec::new(), told: 0 }
    }

    fn warnings(&self) -> &[Diagnostic] {
        match &self.run {
            Some(Run::Exchange(run)) => run.run().warnings(),
            Some(Run::Simulation(run)) => run.warnings(),
            None => &[],
        }
    }

    /// Warnings since the last time that this was called.
    pub fn take_messages(&mut self) -> Vec<Message> {
        let warnings = self.warnings();
        let new = warnings.iter().skip(self.told);
        let new: Vec<Message> = new.map(|warning| (Status::Warning, warning.to_string())).collect();
        self.told = warnings.len();
        self.messages.extend(new);
        std::mem::take(&mut self.messages)
    }

    fn need(&self, what: &str, allowed: &[Phase]) -> Outcome {
        if allowed.contains(&self.phase) {
            return Ok(());
        }
        error(format!("{what} is not allowed {}", self.phase.name()))
    }

    /// `fmi3EnterInitializationMode`.
    ///
    /// # Errors
    ///
    /// Fails in another state or if a number makes no sense.
    pub fn enter_initialization_mode(&mut self, how: Initialization) -> Outcome {
        self.need("fmi3EnterInitializationMode", &[Phase::Instantiated])?;
        if !how.start.is_finite() {
            return error(format!("a run cannot start at {} s", how.start));
        }
        if let Some(stop) = how.stop
            && !(stop.is_finite() && stop >= how.start)
        {
            return error(format!("a run from {} s cannot stop at {stop} s", how.start));
        }
        if let Some(tolerance) = how.tolerance
            && !(tolerance.is_finite() && tolerance > 0.0 && tolerance < 1.0)
        {
            return error(format!("{tolerance} cannot be a relative tolerance"));
        }
        self.setup.initialization = how;
        self.phase = Phase::Initialization;
        Ok(())
    }

    /// `fmi3ExitInitializationMode`.
    ///
    /// # Errors
    ///
    /// Fails in another state or if the model has no consistent start.
    pub fn exit_initialization_mode(&mut self) -> Outcome {
        self.need("fmi3ExitInitializationMode", &[Phase::Initialization])?;
        self.run()?;
        self.phase = if self.exchange { Phase::Event } else { Phase::Step };
        Ok(())
    }

    /// The started run. Until the initialization ends, it is made again after
    /// each change.
    fn run(&mut self) -> Outcome<&mut Run> {
        if self.run.is_none() {
            let run = self.started()?;
            self.told = 0;
            self.run = Some(run);
        }
        self.run.as_mut().map_or_else(|| error("internal error: no run"), Ok)
    }

    fn prepare(&self, run: &mut Simulator) -> Result<(), Diagnostic> {
        let how = &self.setup.initialization;
        run.begin_at(how.start)?;
        for ((name, _), value) in self.unit.model.adjustable().iter().zip(&self.setup.parameters) {
            run.set_parameter(name, *value)?;
        }
        for (name, (value, rate)) in self.unit.interface.inputs.iter().zip(&self.setup.inputs) {
            run.set_input_ramp(name, *value, *rate)?;
        }
        for (k, value) in &self.setup.starts {
            run.set_initial(&self.unit.interface.entries[*k].name, *value)?;
        }
        Ok(())
    }

    /// A run without a start.
    fn fresh(&self) -> Result<Run, Vec<Diagnostic>> {
        if self.exchange {
            return Ok(Run::Exchange(Box::new(self.unit.exchange()?)));
        }
        let how = &self.setup.initialization;
        let length = how.stop.map(|stop| stop - how.start);
        let settings = self.unit.settings(how.tolerance, length);
        let mut run = Simulator::new(Arc::clone(&self.unit.model), settings)?;
        // The other tool records what it wants.
        run.record(&[], Sampling::Every(f64::MAX))?;
        Ok(Run::Simulation(Box::new(run)))
    }

    fn started(&self) -> Outcome<Run> {
        let mut run = self.fresh().map_err(failed)?;
        match &mut run {
            Run::Exchange(run) => {
                self.prepare(run.run_mut()).map_err(|error| failed([error]))?;
                for (name, (value, rate)) in
                    self.unit.interface.inputs.iter().zip(&self.setup.inputs)
                {
                    run.set_input(name, Some(*value), Some(*rate))
                        .map_err(|error| failed([error]))?;
                }
                run.start().map_err(failed)?;
            }
            Run::Simulation(run) => {
                self.prepare(run).map_err(|error| failed([error]))?;
                run.start(&Start::Targets).map_err(failed)?;
            }
        }
        Ok(run)
    }

    fn entry(&self, reference: u32) -> Outcome<(usize, &Entry)> {
        let position = reference as usize;
        match self.unit.interface.entries.get(position) {
            Some(entry) => Ok((position, entry)),
            None => error(format!("there is no variable with the value reference {reference}")),
        }
    }

    /// `fmi3GetFloat64`. Before the initialization, only variables with a start
    /// value have one.
    ///
    /// # Errors
    ///
    /// Fails if a variable does not exist or has no value, or the equations
    /// cannot be solved.
    pub fn get(&mut self, references: &[u32]) -> Outcome<Vec<f64>> {
        references.iter().map(|reference| self.value(*reference)).collect()
    }

    fn value(&mut self, reference: u32) -> Outcome<f64> {
        let (position, entry) = self.entry(reference)?;
        match entry.place {
            Place::Input(k) => return Ok(self.setup.inputs[k].0),
            Place::Rate(k) => return Ok(self.setup.inputs[k].1),
            Place::Parameter(k) => return Ok(self.setup.parameters[k]),
            _ => {}
        }
        if self.phase == Phase::Instantiated {
            let start = self.setup.starts.get(&position).copied().or(entry.start);
            let nothing = || Failure::Error(format!("`{}` has no value yet", entry.name));
            return start.ok_or_else(nothing);
        }
        let place = entry.place;
        let discard = self.phase == Phase::Continuous;
        let sort = |errors| if discard { discarded(errors) } else { failed(errors) };
        match (self.run()?, place) {
            (Run::Exchange(run), Place::Time) => Ok(run.run().time()),
            (Run::Exchange(run), Place::Symbol(id)) => run.value(id.index()).map_err(sort),
            (Run::Exchange(run), Place::State(k)) => Ok(run.states()[k]),
            (Run::Exchange(run), Place::Slope(k)) => Ok(run.derivatives().map_err(sort)?[k]),
            (Run::Exchange(run), Place::Indicator(k)) => Ok(run.indicators().map_err(sort)?[k]),
            (Run::Simulation(run), Place::Time) => Ok(run.time()),
            (Run::Simulation(run), Place::Symbol(id)) => Ok(run.value_at(id)),
            // The description says that these are not used here.
            _ => Ok(0.0),
        }
    }

    /// `fmi3SetFloat64`.
    ///
    /// # Errors
    ///
    /// Fails if a variable does not exist or cannot be set now, or if a number
    /// is not finite.
    pub fn set(&mut self, references: &[u32], values: &[f64]) -> Outcome {
        self.need(
            "setting variables",
            &[
                Phase::Instantiated,
                Phase::Initialization,
                Phase::Event,
                Phase::Continuous,
                Phase::Step,
            ],
        )?;
        for (reference, value) in references.iter().zip(values) {
            self.set_one(*reference, *value)?;
        }
        if self.phase == Phase::Initialization {
            // Its start has to be found again.
            self.run = None;
        }
        Ok(())
    }

    fn set_one(&mut self, reference: u32, value: f64) -> Outcome {
        let (position, entry) = self.entry(reference)?;
        let name = entry.name.clone();
        if !value.is_finite() {
            return error(format!("`{name}` cannot be {value}"));
        }
        let early = matches!(self.phase, Phase::Instantiated | Phase::Initialization);
        let result = match entry.place {
            Place::Parameter(_) if self.phase == Phase::Continuous => {
                return error(format!("parameter `{name}` can change only in Event Mode"));
            }
            Place::Parameter(k) => {
                self.setup.parameters[k] = value;
                match &mut self.run {
                    Some(Run::Exchange(run)) if !early => run.run_mut().set_parameter(&name, value),
                    Some(Run::Simulation(run)) if !early => run.set_parameter(&name, value),
                    _ => Ok(()),
                }
            }
            Place::Input(k) => {
                self.setup.inputs[k].0 = value;
                self.supply(k, early)
            }
            Place::Rate(k) => {
                self.setup.inputs[k].1 = value;
                self.supply(k, early)
            }
            Place::Symbol(_) if early && entry.start.is_some() => {
                self.setup.starts.insert(position, value);
                Ok(())
            }
            _ => return self.set_state(position, &name, value),
        };
        result.map_err(|error| failed([error]))
    }

    /// Some tools set the states like other variables.
    fn set_state(&mut self, position: usize, name: &str, value: f64) -> Outcome {
        let mut states = self.unit.interface.states.iter();
        let state = states.position(|(state, _)| *state == position);
        match (&mut self.run, state) {
            (Some(Run::Exchange(run)), Some(state)) if self.phase == Phase::Continuous => {
                let mut values = run.states().to_vec();
                values[state] = value;
                run.set_states(&values);
                Ok(())
            }
            _ => error(format!("`{name}` cannot be set {}", self.phase.name())),
        }
    }

    /// Passes on an input that was set after the start.
    fn supply(&mut self, input: usize, early: bool) -> Result<(), Diagnostic> {
        let (value, rate) = self.setup.inputs[input];
        let name = &self.unit.interface.inputs[input];
        match &mut self.run {
            Some(Run::Exchange(run)) if !early => run.set_input(name, Some(value), Some(rate)),
            // In Co-Simulation, both count from the next step on.
            _ => Ok(()),
        }
    }

    /// `fmi3DoStep`. Returns the time that was reached, and whether the model
    /// ended the run there. A pause that a model asks for has no effect.
    ///
    /// # Errors
    ///
    /// Fails if the step does not begin at the present time or has no length, or
    /// the solver cannot continue.
    pub fn do_step(&mut self, current: f64, length: f64) -> Outcome<(f64, bool)> {
        self.need("fmi3DoStep", &[Phase::Step])?;
        if !(current.is_finite() && length.is_finite() && length > 0.0) {
            return error(format!("a step from {current} s cannot have a length of {length} s"));
        }
        let stop = self.setup.initialization.stop;
        let inputs = self.setup.inputs.clone();
        let names = self.unit.interface.inputs.clone();
        let Run::Simulation(run) = self.run()? else {
            return error("fmi3DoStep is only for Co-Simulation");
        };
        let time = run.time();
        let rounding = 1e-9 * (length + current.abs().max(time.abs()) * 1e-3);
        if (current - time).abs() > rounding {
            return error(format!("a step cannot begin at {current} s; the unit is at {time} s"));
        }
        let end = current + length;
        if stop.is_some_and(|stop| end > stop + rounding.max(1e-6 * length)) {
            return error(format!("a step to {end} s goes past the end of the run"));
        }
        for (name, (value, rate)) in names.iter().zip(&inputs) {
            let same = rate.to_bits() == 0 && run.input(name) == Some(*value);
            if !same {
                run.set_input_ramp(name, *value, *rate).map_err(|error| failed([error]))?;
            }
        }
        loop {
            match run.advance(end.max(time)).map_err(failed)? {
                Progress::Reached => return Ok((run.time(), false)),
                Progress::Finished => return Ok((run.time(), true)),
                Progress::Cancelled => return error("the step was cancelled"),
                Progress::Paused => {}
            }
        }
    }

    fn exchange(&mut self, what: &str, allowed: &[Phase]) -> Outcome<&mut Exchange> {
        if !self.exchange {
            return error(format!("{what} is only for Model Exchange"));
        }
        self.need(what, allowed)?;
        match self.run()? {
            Run::Exchange(run) => Ok(run),
            Run::Simulation(_) => error("internal error: the wrong kind of run"),
        }
    }

    /// `fmi3EnterEventMode`.
    ///
    /// # Errors
    ///
    /// Fails in another state.
    pub fn enter_event_mode(&mut self) -> Outcome {
        self.exchange("fmi3EnterEventMode", &[Phase::Continuous])?;
        self.phase = Phase::Event;
        Ok(())
    }

    /// `fmi3EnterContinuousTimeMode`.
    ///
    /// # Errors
    ///
    /// Fails in another state.
    pub fn enter_continuous_time_mode(&mut self) -> Outcome {
        self.exchange("fmi3EnterContinuousTimeMode", &[Phase::Event])?;
        self.phase = Phase::Continuous;
        Ok(())
    }

    /// `fmi3UpdateDiscreteStates`. One call lets everything happen that is due.
    ///
    /// # Errors
    ///
    /// Fails in another state, or if there are no consistent values after the
    /// event.
    pub fn update_discrete_states(&mut self) -> Outcome<EventUpdate> {
        let run = self.exchange("fmi3UpdateDiscreteStates", &[Phase::Event])?;
        let outcome = run.event().map_err(failed)?;
        Ok(EventUpdate {
            values_changed: outcome.values_changed,
            nominals_changed: outcome.sizes_changed,
            next: outcome.next,
        })
    }

    /// `fmi3CompletedIntegratorStep`. Returns whether an event is necessary.
    ///
    /// # Errors
    ///
    /// Fails in another state, or if an assertion of the model is violated.
    pub fn completed_integrator_step(&mut self) -> Outcome<bool> {
        let run = self.exchange("fmi3CompletedIntegratorStep", &[Phase::Continuous])?;
        run.complete_step().map_err(failed)
    }

    /// `fmi3SetTime`.
    ///
    /// # Errors
    ///
    /// Fails in another state or if the time is not finite.
    pub fn set_time(&mut self, time: f64) -> Outcome {
        let run = self.exchange("fmi3SetTime", &[Phase::Continuous, Phase::Event])?;
        if !time.is_finite() {
            return error(format!("the time cannot be {time}"));
        }
        run.set_time(time);
        Ok(())
    }

    /// `fmi3SetContinuousStates`.
    ///
    /// # Errors
    ///
    /// Fails in another state or for a wrong number of states. Values that are
    /// not finite are discarded.
    pub fn set_continuous_states(&mut self, values: &[f64]) -> Outcome {
        let run = self.exchange("fmi3SetContinuousStates", &[Phase::Continuous])?;
        if values.len() != run.states().len() {
            return error(format!("there are {} states, not {}", run.states().len(), values.len()));
        }
        if values.iter().any(|value| !value.is_finite()) {
            return Err(Failure::Discard("a state is not finite".to_owned()));
        }
        run.set_states(values);
        Ok(())
    }

    /// `fmi3GetContinuousStates`.
    ///
    /// # Errors
    ///
    /// Fails in another state.
    pub fn continuous_states(&mut self) -> Outcome<Vec<f64>> {
        Ok(self.exchange("fmi3GetContinuousStates", RUNNING)?.states().to_vec())
    }

    /// `fmi3GetContinuousStateDerivatives`.
    ///
    /// # Errors
    ///
    /// Fails in another state or if the equations have no solution.
    pub fn continuous_state_derivatives(&mut self) -> Outcome<Vec<f64>> {
        let run = self.exchange("fmi3GetContinuousStateDerivatives", RUNNING)?;
        run.derivatives().map_err(discarded)
    }

    /// `fmi3GetNominalsOfContinuousStates`.
    ///
    /// # Errors
    ///
    /// Fails in another state.
    pub fn nominals_of_continuous_states(&mut self) -> Outcome<Vec<f64>> {
        Ok(self.exchange("fmi3GetNominalsOfContinuousStates", RUNNING)?.sizes())
    }

    /// `fmi3GetEventIndicators`.
    ///
    /// # Errors
    ///
    /// Fails in another state or if the equations have no solution.
    pub fn event_indicators(&mut self) -> Outcome<Vec<f64>> {
        self.exchange("fmi3GetEventIndicators", RUNNING)?.indicators().map_err(discarded)
    }

    /// The numbers of states and of event indicators, which never change.
    ///
    /// # Errors
    ///
    /// Fails for Co-Simulation.
    pub fn sizes(&self) -> Outcome<(usize, usize)> {
        if !self.exchange {
            return error("states and event indicators are only for Model Exchange");
        }
        Ok((self.unit.interface.states.len(), self.unit.interface.indicators.len()))
    }

    /// `fmi3Terminate`. Values can still be read.
    ///
    /// # Errors
    ///
    /// Fails if the instance does not run.
    pub fn terminate(&mut self) -> Outcome {
        self.need("fmi3Terminate", &[Phase::Event, Phase::Continuous, Phase::Step])?;
        self.phase = Phase::Terminated;
        Ok(())
    }

    /// `fmi3Reset`. Everything is again as after the instantiation.
    pub fn reset(&mut self) {
        self.phase = Phase::Instantiated;
        self.setup = Setup::new(&self.unit);
        self.run = None;
        self.told = 0;
    }

    /// `fmi3GetFMUState`.
    #[must_use]
    pub fn save(&self) -> Saved {
        let run = self.run.as_ref().map(|run| match run {
            Run::Exchange(run) => SavedRun::Exchange(Box::new(run.save())),
            Run::Simulation(run) => SavedRun::Simulation(Box::new(run.snapshot())),
        });
        Saved { phase: self.phase, setup: self.setup.clone(), run }
    }

    /// `fmi3SetFMUState`.
    ///
    /// # Errors
    ///
    /// Fails if the state belongs to an instance of another unit or kind.
    pub fn restore(&mut self, saved: &Saved) -> Outcome {
        let old = std::mem::replace(&mut self.setup, saved.setup.clone());
        // The settings of the solver are not part of the state.
        let suits = old.initialization == saved.setup.initialization;
        match self.restored(saved, suits) {
            Ok(run) => {
                self.run = run;
                // Those of the run that it leaves say nothing about this one.
                self.told = self.told.min(self.warnings().len());
                self.phase = saved.phase;
                Ok(())
            }
            Err(errors) => {
                self.setup = old;
                Err(failed(errors))
            }
        }
    }

    /// A run in a saved state. The present one is used if it `suits`.
    fn restored(&mut self, saved: &Saved, suits: bool) -> Result<Option<Run>, Vec<Diagnostic>> {
        let Some(state) = &saved.run else { return Ok(None) };
        let own = if suits { self.run.take() } else { None };
        let (mut run, is_own) = match own {
            Some(run) => (run, true),
            None => (self.fresh()?, false),
        };
        let result = match (&mut run, state) {
            (Run::Exchange(run), SavedRun::Exchange(state)) => run.restore(state),
            (Run::Simulation(run), SavedRun::Simulation(state)) => run.restore(state),
            _ => Err(vec![Diagnostic::error(
                "wrong-snapshot",
                "this state belongs to an instance of another kind",
            )]),
        };
        if result.is_err() {
            if is_own {
                self.run = Some(run);
            }
            return result.map(|()| None);
        }
        Ok(Some(run))
    }
}

const RUNNING: &[Phase] =
    &[Phase::Initialization, Phase::Event, Phase::Continuous, Phase::Terminated];

impl Setup {
    fn new(unit: &Unit) -> Self {
        let start = |place: Place| {
            let mut entries = unit.interface.entries.iter();
            entries.find(|entry| entry.place == place).and_then(|entry| entry.start)
        };
        let inputs = 0..unit.interface.inputs.len();
        Self {
            initialization: Initialization { tolerance: None, start: 0.0, stop: None },
            starts: BTreeMap::new(),
            parameters: unit.model.adjustable().iter().map(|(_, value)| *value).collect(),
            inputs: inputs.map(|k| (start(Place::Input(k)).unwrap_or(0.0), 0.0)).collect(),
        }
    }
}
