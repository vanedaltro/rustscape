//! One run of a model.

mod monitor;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustscape_compile::{
    CompiledModel, Host, Mode, Point, Selection, Stage, SymbolId, SymbolKind, System,
};
use rustscape_ir::{Diagnostic, ExprId, HostId, Priority, Severity};

use crate::constrained::{Constrained, Goal};
use crate::diagnose::{blame_equations, blame_symbols, error, largest};
use crate::integrate::{Errors, Formula, History, Measure, Past, as_float};
use crate::plan::{Context, Diverged, Factors, Plan, conditions, is_quiet};
use crate::start::{OperatingPoint, Rules, Start, Wish};
use crate::tape::Tape;
use crate::trace::{Sampling, Trace};

use monitor::Monitor;

/// Evaluates the host functions of a model.
pub type HostFunctions = Arc<dyn Fn(HostId, &[f64]) -> f64 + Send + Sync>;

type Outcome<T> = Result<T, Vec<Diagnostic>>;

/// How to advance in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Backward differentiation formulas up to an order from 1 to 5. A good
    /// choice for almost every model.
    Bdf {
        /// Highest order to use.
        max_order: usize,
    },
    /// The trapezoidal rule. It does not damp oscillations.
    Trapezoidal,
    /// The most robust and least accurate method. It damps oscillations.
    BackwardEuler,
}

/// How accurately and with which steps to simulate.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The integration method.
    pub method: Method,
    /// Error allowed in each step relative to the value of a variable.
    pub relative_tolerance: f64,
    /// Error allowed in each step relative to the typical size of a variable.
    pub absolute_tolerance: f64,
    /// Use steps of this length in seconds instead of choosing them by error.
    /// Steps are still cut short at events and at the end of an advance.
    pub fixed_step: Option<f64>,
    /// Longest step in seconds. Without a limit, a step covers at most 1/50 of
    /// the time from the start to the end of the current advance, so that short
    /// events are not overlooked.
    pub max_step: Option<f64>,
    /// How precisely events are located, in seconds.
    pub event_tolerance: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            method: Method::Bdf { max_order: 5 },
            relative_tolerance: 1e-6,
            absolute_tolerance: 1e-9,
            fixed_step: None,
            max_step: None,
            event_tolerance: 1e-10,
        }
    }
}

/// How an advance ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    /// The requested time was reached.
    Reached,
    /// The run was cancelled. It can be continued.
    Cancelled,
}

/// Stops a run from another thread.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// Asks the simulator to stop after the current step. If it is not running,
    /// its next advance stops at once.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// The value of an input as a function of time.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Given {
    symbol: usize,
    value: f64,
    rate: f64,
    since: f64,
}

/// Everything that changes during a run.
#[derive(Debug, Clone)]
struct State {
    started: bool,
    /// Start of the run.
    begin: f64,
    time: f64,
    /// Values of all symbols of the current system.
    values: Vec<f64>,
    system: Option<Arc<System>>,
    mode: Option<Mode>,
    /// Truth of the conditions of the current plan.
    held: Vec<f64>,
    /// Truth of the signals.
    truth: Vec<bool>,
    parameters: Vec<f64>,
    inputs: Vec<Given>,
    /// An input or parameter changed since the last step.
    disturbed: bool,
    history: History,
    order: usize,
    /// Steps made with this order.
    at_order: usize,
    /// Steps to make before the length may grow again after a rejected one.
    hold: usize,
    /// Whether order and step still grow quickly after a restart.
    growing: bool,
    /// Length of the next step, if known.
    step: Option<f64>,
    /// Number of samples recorded at regular intervals.
    samples: u32,
    /// Events in immediate succession.
    crowded: usize,
    /// Which checks of the model are violated.
    violated: Vec<bool>,
    /// Why the run cannot go on.
    failed: Vec<Diagnostic>,
}

/// The complete state of a run at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    model: Arc<CompiledModel>,
    state: State,
}

/// Conditions of the whole model: those that decide the structure, then
/// triggers of events, then resets of integrals.
struct Signals {
    tape: Tape,
    quiet: Vec<bool>,
    /// Number of structural conditions.
    structural: usize,
    /// The event of each trigger.
    events: Vec<usize>,
    /// The integral of each reset.
    integrals: Vec<usize>,
}

/// Runs a compiled model.
///
/// All values are in SI units. Each simulator is independent; several can use
/// the same compiled model on different threads.
pub struct Simulator {
    model: Arc<CompiledModel>,
    settings: Settings,
    host: Option<HostFunctions>,
    names: HashMap<String, SymbolId>,
    signals: Signals,
    monitor: Monitor,
    plans: Vec<(Plan, Factors)>,
    state: State,
    cancel: Cancel,
    warnings: Vec<Diagnostic>,
    columns: Vec<usize>,
    sampling: Sampling,
    trace: Trace,
}

/// How often conditions may change at one moment before giving up.
const ROUNDS: usize = 100;

/// Relative positions at which a step is searched for events.
const PROBES: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

fn context<'a>(state: &'a State, host: Option<&'a HostFunctions>, time: f64) -> Context<'a> {
    Context {
        time,
        parameters: &state.parameters,
        fixed: &state.held,
        host: host.map(|host| -> Host<'a> { &**host }),
    }
}

impl Simulator {
    /// Prepares a run. Nothing is computed until it is started or advanced.
    ///
    /// # Errors
    ///
    /// Fails if the settings make no sense or the model uses something that
    /// cannot be simulated yet.
    pub fn new(model: Arc<CompiledModel>, settings: Settings) -> Outcome<Self> {
        check(&settings)?;
        let past: Vec<Diagnostic> = model
            .runtime()
            .past
            .iter()
            .map(|(id, origin)| {
                error("delays and shaped signals cannot be simulated yet")
                    .at(origin, format!("`{}` is defined here", model.name(*id)))
            })
            .collect();
        if !past.is_empty() {
            return Err(past);
        }
        let count = model.symbol_count();
        let names = (0..count)
            .map(|k| (model.name(model.symbol_at(k)), model.symbol_at(k)))
            .collect::<HashMap<_, _>>();
        let mut columns: Vec<usize> =
            (0..count).filter(|k| model.symbol_info(model.symbol_at(*k)).order == 0).collect();
        columns.retain(|k| !model.name(model.symbol_at(*k)).contains('#'));
        let titles = columns.iter().map(|k| model.name(model.symbol_at(*k))).collect();
        let parameters: Vec<f64> = model.adjustable().iter().map(|(_, value)| *value).collect();
        let state = State {
            started: false,
            begin: 0.0,
            time: 0.0,
            values: vec![0.0; count],
            system: None,
            mode: None,
            held: Vec::new(),
            truth: Vec::new(),
            parameters,
            inputs: Vec::new(),
            disturbed: false,
            history: History::default(),
            order: 1,
            at_order: 0,
            hold: 0,
            growing: true,
            step: None,
            samples: 0,
            crowded: 0,
            violated: Vec::new(),
            failed: Vec::new(),
        };
        let mut simulator = Self {
            signals: Signals::new(&model),
            monitor: Monitor::new(&model),
            settings,
            host: None,
            names,
            plans: Vec::new(),
            state,
            cancel: Cancel::default(),
            warnings: Vec::new(),
            columns,
            sampling: Sampling::Steps,
            trace: Trace::new(titles),
            model,
        };
        let targets = simulator.targets();
        for symbol in simulator.model.runtime().inputs.values() {
            let value = targets.iter().find(|wish| wish.symbol == *symbol).map_or(0.0, |w| w.value);
            let symbol = symbol.index();
            simulator.state.inputs.push(Given { symbol, value, rate: 0.0, since: 0.0 });
        }
        Ok(simulator)
    }

    // --- What users set and read

    /// The compiled model.
    #[must_use]
    pub fn model(&self) -> &CompiledModel {
        &self.model
    }

    /// Supplies the host functions of the model.
    pub fn set_host_functions(&mut self, host: HostFunctions) {
        self.host = Some(host);
    }

    /// Changes an adjustable parameter, in SI units.
    ///
    /// # Errors
    ///
    /// Fails if the parameter is not adjustable or the value is not finite.
    pub fn set_parameter(&mut self, name: &str, value: f64) -> Result<(), Diagnostic> {
        finite(name, value)?;
        let position = self.model.adjustable().iter().position(|(other, _)| other == name);
        let position = position.ok_or_else(|| {
            error(format!("`{name}` is not an adjustable parameter"))
                .help("list it in the compiler options to change it without compiling again")
        })?;
        self.state.disturbed |= self.state.parameters[position].to_bits() != value.to_bits();
        self.state.parameters[position] = value;
        Ok(())
    }

    /// Changes an input, in SI units, from the current time on.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or the value is not finite.
    pub fn set_input(&mut self, name: &str, value: f64) -> Result<(), Diagnostic> {
        self.set_input_ramp(name, value, 0.0)
    }

    /// Changes an input to a value that grows at a constant rate from the
    /// current time on, both in SI units.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or a number is not finite.
    pub fn set_input_ramp(&mut self, name: &str, value: f64, rate: f64) -> Result<(), Diagnostic> {
        finite(name, value)?;
        finite(name, rate)?;
        let symbol = self.model.runtime().inputs.get(name).map(|symbol| symbol.index());
        let since = self.state.time;
        let given = self.state.inputs.iter_mut().find(|given| Some(given.symbol) == symbol);
        let given = given.ok_or_else(|| error(format!("there is no input `{name}`")))?;
        let new = Given { value, rate, since, ..*given };
        self.state.disturbed |= *given != new;
        *given = new;
        Ok(())
    }

    /// The current time in seconds.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.state.time
    }

    /// The current value of a variable, such as `r.i`, or of a derivative that
    /// the model uses, such as `der(x)`.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.symbol_named(name).map(|id| self.state.values[id.index()])
    }

    /// Chooses what to record, for all variables if `names` is empty. Earlier
    /// results are dropped.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable or the interval is not positive.
    pub fn record(&mut self, names: &[&str], sampling: Sampling) -> Outcome<()> {
        let mut errors = Vec::new();
        if let Sampling::Every(interval) = sampling
            && !(interval.is_finite() && interval > 0.0)
        {
            errors.push(error("the sampling interval must be positive"));
        }
        let mut columns = Vec::new();
        for name in names {
            match self.symbol_named(name) {
                Some(id) => columns.push(id.index()),
                None => errors.push(error(format!("there is no variable `{name}`"))),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        if !names.is_empty() {
            self.columns = columns;
        }
        let titles = self.columns.iter().map(|k| self.model.name(self.model.symbol_at(*k)));
        self.trace = Trace::new(titles.collect());
        self.sampling = sampling;
        if let Sampling::Every(interval) = sampling {
            // The next multiple of the interval from here on.
            let mut samples = 0;
            while self.state.begin + f64::from(samples) * interval < self.state.time {
                samples += 1;
            }
            self.state.samples = samples;
        }
        Ok(())
    }

    /// The recorded results so far.
    #[must_use]
    pub fn trace(&self) -> &Trace {
        &self.trace
    }

    /// Problems that did not prevent the run.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// A handle that stops this simulator from another thread.
    #[must_use]
    pub fn canceller(&self) -> Cancel {
        self.cancel.clone()
    }

    /// Saves the state of the run. Recorded results are not included.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        Snapshot { model: Arc::clone(&self.model), state: self.state.clone() }
    }

    /// Returns to a saved state, also one of another simulator of the same
    /// compiled model. Results recorded after that time are dropped.
    ///
    /// # Errors
    ///
    /// Fails if the snapshot belongs to another model.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Outcome<()> {
        if !Arc::ptr_eq(&self.model, &snapshot.model) {
            return Err(vec![error("this snapshot belongs to another model")]);
        }
        if let Some(system) = &snapshot.state.system {
            self.prepare(system)?;
        }
        self.state = snapshot.state.clone();
        let kept = self.trace.times.iter().take_while(|t| **t <= self.state.time).count();
        self.trace.times.truncate(kept);
        self.trace.values.iter_mut().for_each(|list| list.truncate(kept));
        if let Sampling::Every(_) = self.sampling {
            let sampling = self.sampling;
            let trace = std::mem::replace(&mut self.trace, Trace::new(Vec::new()));
            self.record(&[], sampling)?;
            // The sample at the current time may have been taken already.
            if trace.times.last() == Some(&self.state.time) {
                self.state.samples += 1;
            }
            self.trace = trace;
        }
        Ok(())
    }

    /// The current values of all variables, for a later start.
    #[must_use]
    pub fn operating_point(&self) -> OperatingPoint {
        let mut point = OperatingPoint::new();
        for k in 0..self.model.symbol_count() {
            let symbol = self.model.symbol_info(self.model.symbol_at(k));
            if symbol.order == 0 && symbol.kind != SymbolKind::Input {
                let name = &self.model.model().variables[symbol.variable.index()].name;
                // Elements have consecutive positions.
                point.entry(name.clone()).or_default().push(self.state.values[k]);
            }
        }
        point
    }

    // --- Access for the search of a start

    pub(crate) fn values(&self) -> &[f64] {
        &self.state.values
    }

    pub(crate) fn values_mut(&mut self) -> &mut [f64] {
        &mut self.state.values
    }

    pub(crate) fn parameters(&self) -> &[f64] {
        &self.state.parameters
    }

    pub(crate) fn plan(&self, index: usize) -> &Plan {
        &self.plans[index].0
    }

    pub(crate) fn context(&self) -> Context<'_> {
        context(&self.state, self.host.as_ref(), self.state.time)
    }

    pub(crate) fn symbol_named(&self, name: &str) -> Option<SymbolId> {
        self.names.get(name).copied()
    }

    pub(crate) fn warn(&mut self, message: Diagnostic) {
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    // --- Systems and modes

    /// The position of the plan for a system, translating it if it is new.
    fn prepare(&mut self, system: &Arc<System>) -> Outcome<usize> {
        let known = self.plans.iter().position(|(plan, _)| Arc::ptr_eq(&plan.system, system));
        if let Some(index) = known {
            return Ok(index);
        }
        let made = Plan::new(system, self.model.model(), self.state.parameters.len());
        self.plans.push(made.map_err(|error| vec![error])?);
        for note in system.notes() {
            self.warn(note.clone());
        }
        Ok(self.plans.len() - 1)
    }

    /// The plan in use.
    fn current(&self) -> usize {
        let system = self.state.system.as_ref().expect("the run has started");
        let known = self.plans.iter().position(|(plan, _)| Arc::ptr_eq(&plan.system, system));
        known.expect("the current system has a plan")
    }

    /// Uses another system, keeping the values of quantities that exist in both.
    fn use_system(&mut self, system: &Arc<System>) -> Outcome<usize> {
        let index = self.prepare(system)?;
        if let Some(old) = &self.state.system
            && Arc::ptr_eq(old, system)
        {
            return Ok(index);
        }
        let base = self.model.symbol_count();
        let key = |system: &System, k: usize| {
            let symbol = system.symbol(system.symbol_at(k));
            (symbol.variable, symbol.element, symbol.order)
        };
        let mut known = HashMap::new();
        if let Some(old) = &self.state.system {
            known.extend((base..old.symbol_count()).map(|k| (key(old, k), self.state.values[k])));
        }
        let mut values = self.state.values[..base].to_vec();
        for k in base..system.symbol_count() {
            values.push(known.get(&key(system, k)).copied().unwrap_or(0.0));
        }
        self.state.values = values;
        self.state.system = Some(Arc::clone(system));
        Ok(index)
    }

    /// Values of expressions of the whole model.
    fn run_base(&self, tape: &Tape, time: f64, values: &[f64]) -> Vec<f64> {
        let context = Context { fixed: &[], ..context(&self.state, self.host.as_ref(), time) };
        context.run(tape, &values[..self.model.symbol_count()])
    }

    fn evaluate_base(&self, roots: &[ExprId]) -> Vec<f64> {
        let (symbols, parameters) = (self.model.symbol_count(), self.state.parameters.len());
        let tape = Tape::new(self.model.graph(), roots, symbols, parameters, &[]);
        self.run_base(&tape, self.state.time, &self.state.values)
    }

    fn read_signals(&self, time: f64, values: &[f64]) -> Vec<bool> {
        let results = self.run_base(&self.signals.tape, time, values);
        results.into_iter().map(|value| value != 0.0).collect()
    }

    /// Chooses the system and the branches that fit the current values. Returns
    /// whether anything changed.
    fn choose_mode(&mut self) -> Outcome<bool> {
        let truth = self.read_signals(self.state.time, &self.state.values);
        let mut position = HashMap::new();
        for (k, id) in self.model.conditions().iter().enumerate() {
            position.insert(*id, k);
        }
        let mode = self.model.mode(|_, id| truth[position[&id]]);
        let mut changed = false;
        if self.state.mode.as_ref() != Some(&mode) {
            let system = self.model.system(&mode).map_err(|errors| {
                let time = self.state.time;
                errors.into_iter().map(|e| e.help(format!("this happened at {time} s"))).collect()
            });
            let system: Arc<System> = system.map_err(|errors: Vec<Diagnostic>| errors)?;
            self.use_system(&system)?;
            self.state.mode = Some(mode);
            changed = true;
        }
        let structural = self.signals.structural;
        self.state.truth.resize(truth.len(), false);
        self.state.truth[..structural].copy_from_slice(&truth[..structural]);
        let live = Context { fixed: &[], ..self.context() };
        let held = live.run(&self.plan(self.current()).watch, &self.state.values);
        changed |= held != self.state.held;
        self.state.held = held;
        Ok(changed)
    }

    /// Puts the inputs for a time into a list of values.
    fn fill_inputs(&self, time: f64, values: &mut [f64]) {
        let system = self.state.system.as_ref();
        for given in &self.state.inputs {
            values[given.symbol] = given.value + given.rate * (time - given.since);
            let id = self.model.symbol_at(given.symbol);
            if let Some(rate) = system.and_then(|system| system.derivative(id)) {
                values[rate.index()] = given.rate;
            }
        }
    }

    // --- Start

    /// Initial values of variables in the model.
    fn targets(&self) -> Vec<Wish> {
        let targets = &self.model.runtime().targets;
        let roots: Vec<ExprId> = targets.iter().map(|target| target.value).collect();
        let values = self.evaluate_base(&roots);
        let wish = |(target, value): (&rustscape_compile::Target, f64)| Wish {
            symbol: target.symbol,
            value,
            priority: target.priority,
        };
        targets.iter().zip(values).map(wish).collect()
    }

    /// Finds consistent values at the current time and begins a run there,
    /// which is time zero for a new simulator. Earlier results are dropped.
    ///
    /// # Errors
    ///
    /// Fails if no consistent values can be found.
    pub fn start(&mut self, start: &Start) -> Outcome<()> {
        let model = Arc::clone(&self.model);
        if !model.model().hosts.is_empty() && self.host.is_none() {
            let names: Vec<&str> = model.model().hosts.iter().map(|h| h.name.as_str()).collect();
            let text = format!("this model needs host functions: {}", names.join(", "));
            return Err(vec![error(text)]);
        }
        self.state.started = false;
        self.state.system = None;
        self.state.mode = None;
        self.state.held.clear();
        self.state.values = vec![0.0; model.symbol_count()];
        self.warnings.clear();
        for warning in &model.model().warnings {
            self.warn(warning.clone());
        }
        self.begin_checks()?;
        let targets = self.targets();
        for wish in &targets {
            self.state.values[wish.symbol.index()] = wish.value;
        }
        let mut saved: HashMap<SymbolId, f64> = HashMap::new();
        if let Start::From(point) = start {
            saved = self.match_point(point);
            for (id, value) in &saved {
                self.state.values[id.index()] = *value;
            }
        }
        let (rules, events) = match start {
            Start::Targets => (Rules::Model, true),
            Start::Steady => (Rules::Steady, true),
            Start::From(_) => (Rules::Saved, false),
        };
        self.find_start(&targets, &saved, rules)?;
        if events {
            self.check_start_events()?;
            if self.start_events() {
                self.find_start(&targets, &saved, rules)?;
            }
        }
        self.check_start()?;
        self.state.truth = self.read_signals(self.state.time, &self.state.values);
        let time = self.state.time;
        self.state.begin = time;
        self.state.started = true;
        self.state.disturbed = false;
        self.state.samples = 0;
        self.state.crowded = 0;
        self.restart();
        self.trace = Trace::new(std::mem::take(&mut self.trace.names));
        match self.sampling {
            Sampling::Steps => self.record_row(),
            Sampling::Every(_) => self.record_samples(),
        }
        Ok(())
    }

    /// Alternates between solving and choosing the mode until both agree.
    fn find_start(
        &mut self,
        targets: &[Wish],
        saved: &HashMap<SymbolId, f64>,
        rules: Rules,
    ) -> Outcome<()> {
        let mut values = std::mem::take(&mut self.state.values);
        self.fill_inputs(self.state.time, &mut values);
        self.state.values = values;
        self.choose_mode()?;
        for _ in 0..ROUNDS {
            let mut values = std::mem::take(&mut self.state.values);
            self.fill_inputs(self.state.time, &mut values);
            self.state.values = values;
            let current = self.current();
            let system = Arc::clone(&self.plan(current).system);
            let states: HashSet<SymbolId> = system.states().iter().map(|s| s.symbol).collect();
            let known = |wish: &&Wish| {
                !saved.contains_key(&wish.symbol) && self.model.is_unknown(wish.symbol)
            };
            let mut wishes: Vec<Wish> = targets.iter().filter(known).copied().collect();
            // The states determine everything else, which only needs a guess.
            let mut own: Vec<(&SymbolId, &f64)> =
                saved.iter().filter(|(id, _)| states.contains(id)).collect();
            own.sort_by_key(|(id, _)| id.index());
            wishes.extend(own.into_iter().map(|(id, value)| Wish {
                symbol: *id,
                value: *value,
                priority: Priority::High,
            }));
            self.solve_start(current, &wishes, rules)?;
            self.settle(current)?;
            if !self.choose_mode()? {
                return Ok(());
            }
        }
        Err(vec![self.undecided()])
    }

    /// Makes the assignments of events at the start. Returns whether there are
    /// any.
    fn start_events(&mut self) -> bool {
        let model = Arc::clone(&self.model);
        let events = model.runtime().events.iter().filter(|event| event.condition.is_none());
        let updates: Vec<(SymbolId, ExprId)> =
            events.flat_map(|event| event.updates.iter().copied()).collect();
        self.assign(&updates);
        !updates.is_empty()
    }

    /// Makes assignments computed from the values before any of them.
    fn assign(&mut self, updates: &[(SymbolId, ExprId)]) {
        let roots: Vec<ExprId> = updates.iter().map(|(_, value)| *value).collect();
        for ((id, _), value) in updates.iter().zip(self.evaluate_base(&roots)) {
            self.state.values[id.index()] = value;
        }
    }

    /// Finds the variables of a saved point and reports those that are missing.
    fn match_point(&mut self, point: &OperatingPoint) -> HashMap<SymbolId, f64> {
        let mut found = HashMap::new();
        let mut missing = Vec::new();
        for (name, list) in point {
            let symbols: Option<Vec<SymbolId>> =
                (0..).take(list.len()).map(|k| self.model.symbol(name, k)).collect();
            let complete = u32::try_from(list.len())
                .is_ok_and(|count| self.model.symbol(name, count).is_none());
            match symbols {
                Some(symbols) if complete && list.iter().all(|value| value.is_finite()) => {
                    found.extend(symbols.into_iter().zip(list.iter().copied()));
                }
                _ => missing.push(format!("`{name}`")),
            }
        }
        if !missing.is_empty() {
            self.warn(Diagnostic::new(
                Severity::Warning,
                format!("saved values that do not fit this model: {}", missing.join(", ")),
            ));
        }
        found
    }

    /// Solves for all unknowns with the states as they are.
    fn settle(&mut self, index: usize) -> Outcome<()> {
        let time = self.state.time;
        let mut values = std::mem::take(&mut self.state.values);
        self.fill_inputs(time, &mut values);
        let before = values.clone();
        let (plan, factors) = &mut self.plans[index];
        let context = context(&self.state, self.host.as_ref(), time);
        let offsets: Vec<f64> = plan.states.iter().map(|state| values[state.symbol]).collect();
        let (relative, absolute) =
            (self.settings.relative_tolerance, self.settings.absolute_tolerance);
        let sizes = &plan.sizes;
        let weight = |k: usize, value: f64| relative * value.abs() + absolute * sizes[k];
        factors.coefficient = None;
        let solved =
            plan.solve(&context, &mut values, (0.0, &offsets), weight, (30, 1e-3), factors);
        let mut failure = None;
        if let Err(diverged) = solved {
            // Newton's method alone was not enough; take the slower way.
            values = before;
            if !solve_carefully(plan, self.model.model(), &context, &mut values)? {
                failure = Some(diverged);
            }
        }
        plan.complete(&context, &mut values);
        self.state.values = values;
        let Some(diverged) = failure else { return Ok(()) };
        let text = format!("no solution was found for the state reached at {time} s");
        Err(vec![self.blame(error(text), &diverged)])
    }

    /// Adds the culprits of a failed solution to a message.
    fn blame(&self, message: Diagnostic, diverged: &Diverged) -> Diagnostic {
        let (model, system) = (self.model.model(), &self.plan(self.current()).system);
        let message = blame_symbols(message, model, system, &diverged.unknowns);
        blame_equations(message, model, system, &diverged.equations)
    }

    fn undecided(&self) -> Diagnostic {
        let time = self.state.time;
        let mut message = error(format!("the conditions of this model never settle at {time} s"))
            .help("a condition may depend on the result of its own choice; add hysteresis");
        let now = self.read_signals(time, &self.state.values);
        for (event, k) in self.signals.events.iter().zip(self.signals.structural..) {
            if now[k] {
                let origin = &self.model.runtime().events[*event].origin;
                message = message.at(origin, "this event takes part");
            }
        }
        let system = &self.plan(self.current()).system;
        let watched: HashSet<ExprId> =
            self.plan(self.current()).conditions.iter().copied().collect();
        for (k, equation) in system.equations().iter().enumerate().take(200) {
            let uses = system.graph().reachable(&[*equation]);
            if uses.iter().any(|id| watched.contains(id))
                && let Some(source) = system.source(k)
            {
                message = message.at(&source.origin, format!("`{}` has a condition", source.owner));
            }
        }
        message
    }

    // --- Recording

    fn record_row(&mut self) {
        let values = &self.state.values;
        self.trace.push(self.state.time, self.columns.iter().map(|k| values[*k]));
    }

    /// Records the samples due up to the current time.
    fn record_samples(&mut self) {
        let Sampling::Every(interval) = self.sampling else { return };
        loop {
            let time = self.state.begin + f64::from(self.state.samples) * interval;
            if time > self.state.time {
                break;
            }
            let values = self.interpolate(time);
            self.trace.push(time, self.columns.iter().map(|k| values[*k]));
            self.state.samples += 1;
        }
    }

    /// Values at a time within the last step.
    fn interpolate(&self, time: f64) -> Vec<f64> {
        let history = &self.state.history;
        let mut values = history.points[0].values.clone();
        if time.to_bits() == history.points[0].time.to_bits() {
            return values;
        }
        let plan = self.plan(self.current());
        let order = match self.settings.method {
            // Straight lines would be less accurate than the steps.
            Method::Trapezoidal => 2,
            _ => self.state.order,
        };
        let count = (order + 1).min(history.genuine()).max(2);
        let (weights, _) = history.extrapolate(count, time);
        for symbol in plan.known() {
            values[symbol] = history.combine(&weights, symbol);
        }
        self.fill_inputs(time, &mut values);
        plan.complete(&context(&self.state, self.host.as_ref(), time), &mut values);
        values
    }

    // --- Advancing

    /// Advances to a time, starting the run first if necessary.
    ///
    /// # Errors
    ///
    /// Fails if the equations cannot be solved. The simulator then stays at the
    /// last good time, and results up to there can be read.
    pub fn advance(&mut self, to: f64) -> Outcome<Progress> {
        if !to.is_finite() || to < self.state.time {
            let text = format!("cannot advance from {} s to {to} s", self.state.time);
            return Err(vec![error(text)]);
        }
        if !self.state.started {
            self.start(&Start::Targets)?;
        }
        while self.state.time < to {
            if self.cancel.0.swap(false, Ordering::Relaxed) {
                return Ok(Progress::Cancelled);
            }
            self.step(to)?;
        }
        // An event exactly at the end can violate an assertion.
        self.can_go_on()?;
        Ok(Progress::Reached)
    }

    /// Makes one step that ends at `limit` or before. Returns the new time.
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::advance`].
    pub fn step(&mut self, limit: f64) -> Outcome<f64> {
        if !self.state.started {
            self.start(&Start::Targets)?;
        }
        if self.state.disturbed {
            self.check_parameters()?;
            let saved = self.state.clone();
            self.state.disturbed = false;
            if let Err(errors) = self.handle_event() {
                // Nothing may be skipped by trying again.
                self.state = saved;
                return Err(errors);
            }
            self.check_now();
        }
        self.can_go_on()?;
        if !(limit.is_finite() && limit > self.state.time) {
            return Ok(self.state.time);
        }
        let saved = self.state.clone();
        let result = self.make_step(limit);
        if result.is_err() {
            self.state = saved;
        }
        result
    }

    /// Error allowed for a symbol of the current plan.
    fn tolerance(&self, plan: &Plan, symbol: usize, value: f64) -> f64 {
        self.settings.relative_tolerance * value.abs()
            + self.settings.absolute_tolerance * plan.sizes[symbol]
    }

    fn max_order(&self) -> usize {
        match self.settings.method {
            Method::Bdf { max_order } => max_order,
            _ => 1,
        }
    }

    fn longest(&self, limit: f64) -> f64 {
        self.settings.max_step.unwrap_or((limit - self.state.begin) / 50.0)
    }

    /// Prepares the first step after a restart.
    fn first_step(&mut self, limit: f64) -> f64 {
        let plan = self.plan(self.current());
        let values = &self.state.values;
        let distance = limit - self.state.time;
        let length = self.settings.fixed_step.unwrap_or_else(|| {
            let mut fastest = 0.0_f64;
            for rate in &plan.rates {
                let size = self.tolerance(plan, rate.symbol, values[rate.symbol]);
                fastest = fastest.max((values[rate.derivative] / size).abs());
            }
            let length = (1e-3 * distance).min(self.longest(limit));
            if fastest * length > 0.5 { 0.5 / fastest } else { length }
        });
        // A point before the start, from the derivatives, allows an estimate of
        // the error of the first step.
        let mut before = values.clone();
        for rate in &plan.rates {
            before[rate.symbol] -= length * values[rate.derivative];
        }
        let time = self.state.time - length;
        self.state.history.points.truncate(1);
        self.state.history.points.push_back(Past { time, values: before });
        self.state.history.made_up = true;
        length
    }

    fn make_step(&mut self, limit: f64) -> Outcome<f64> {
        let mut length = match self.state.step {
            Some(length) => length,
            None => self.first_step(limit),
        };
        let start = self.state.time;
        let fixed = self.settings.fixed_step.is_some();
        let smallest = 16.0 * f64::EPSILON * start.abs().max(1e-6 * (limit - self.state.begin));
        let mut failures = 0;
        loop {
            if !fixed {
                length = length.min(self.longest(limit));
            }
            let wished = length;
            let rest = limit - start;
            let end = if length >= rest * (1.0 - 1e-9) {
                limit
            } else if !fixed && 2.0 * length > rest {
                start + rest / 2.0
            } else {
                start + length
            };
            length = end - start;
            let problem = match self.attempt(end) {
                Ok((values, errors)) if fixed || errors.made <= 1.0 => {
                    if let Some(shorter) = self.accept(end, values, fixed, 1e3 * smallest)? {
                        length = shorter;
                        continue;
                    }
                    self.plan_next(length, wished, errors, fixed);
                    return self.finish_step(start);
                }
                Ok((values, errors)) => {
                    failures += 1;
                    self.state.growing = false;
                    let worst = self.worst(end, &values);
                    let order = self.state.order;
                    self.state.hold = order + 1;
                    if failures > 2 {
                        self.state.order = 1;
                        self.state.at_order = 0;
                        length *= 0.25;
                    } else {
                        if errors.favour_lower(order) {
                            self.state.order -= 1;
                            self.state.at_order = 0;
                        }
                        let power = -1.0 / as_float(order + 1);
                        length *= (0.9 * (2.0 * errors.made + 1e-4).powf(power)).clamp(0.25, 0.9);
                    }
                    Diverged { unknowns: worst, equations: Vec::new() }
                }
                Err(diverged) => {
                    failures += 1;
                    self.state.growing = false;
                    self.state.hold = self.state.order + 1;
                    length *= 0.25;
                    diverged
                }
            };
            if fixed || length < smallest {
                let text = if fixed {
                    format!("the equations could not be solved with this step at {start} s")
                } else {
                    format!(
                        "the simulation cannot continue at {start} s; its steps became too small"
                    )
                };
                return Err(vec![self.blame(error(text), &problem)]);
            }
        }
    }

    /// Solves the equations at a new time and estimates the error.
    fn attempt(&mut self, end: f64) -> Result<(Vec<f64>, Errors), Diverged> {
        let index = self.current();
        let history = &self.state.history;
        let trapezoidal = self.settings.method == Method::Trapezoidal && history.genuine() > 1;
        let formula = if trapezoidal {
            Formula::trapezoidal(history, end)
        } else {
            Formula::backward(history, self.state.order, end)
        };
        let mut values = self.state.values.clone();
        for symbol in self.plan(index).known() {
            values[symbol] = history.combine(&formula.guess, symbol);
        }
        self.fill_inputs(end, &mut values);
        let (relative, absolute) =
            (self.settings.relative_tolerance, self.settings.absolute_tolerance);
        let (plan, factors) = &mut self.plans[index];
        let context = context(&self.state, self.host.as_ref(), end);
        let offsets: Vec<f64> = plan
            .states
            .iter()
            .map(|state| formula.offset(history, state.symbol, state.derivative))
            .collect();
        let coefficient = formula.coefficient;
        // An error in a derivative matters through its effect on the variable.
        let weight = |k: usize, value: f64| {
            relative * value.abs() + absolute * plan.sizes[k] / coefficient.powi(plan.orders[k])
        };
        let goal = (8, 0.05);
        plan.solve(&context, &mut values, (coefficient, &offsets), weight, goal, factors)?;
        plan.complete(&context, &mut values);
        let plan = self.plan(index);
        let symbols: Vec<(usize, bool)> =
            plan.controlled.iter().copied().zip(plan.is_state.iter().copied()).collect();
        let tolerance = |symbol: usize, value: f64| self.tolerance(plan, symbol, value);
        let measure = Measure {
            history,
            time: end,
            values: &values,
            symbols: &symbols,
            tolerance: &tolerance,
        };
        let errors =
            if trapezoidal { measure.trapezoidal() } else { measure.backward(self.state.order) };
        Ok((values, errors))
    }

    /// The symbols that differ most from what was expected.
    fn worst(&self, end: f64, values: &[f64]) -> Vec<SymbolId> {
        let plan = self.plan(self.current());
        let count = self.state.order + 1;
        let (guess, _) = self.state.history.extrapolate(count, end);
        let ratios = plan.controlled.iter().map(|&symbol| {
            let change = values[symbol] - self.state.history.combine(&guess, symbol);
            change / self.tolerance(plan, symbol, values[symbol])
        });
        let system = &plan.system;
        largest(ratios).into_iter().map(|k| system.symbol_at(plan.controlled[k])).collect()
    }

    /// Takes over a solution, up to the first event in the step. Returns a
    /// length if the step must be repeated because the choice of states does
    /// not suit all of it.
    fn accept(
        &mut self,
        end: f64,
        values: Vec<f64>,
        fixed: bool,
        smallest: f64,
    ) -> Outcome<Option<f64>> {
        let index = self.current();
        let start = self.state.time;
        let system = Arc::clone(&self.plan(index).system);
        let choice = system.has_choice();
        let projecting = choice && matches!(system.selection(), Selection::Projection);
        let old = (choice && !projecting && !fixed).then(|| self.state.history.clone());
        self.state.time = end;
        let before = std::mem::replace(&mut self.state.values, values);
        if projecting {
            self.project(index)?;
        }
        self.state.history.push(end, self.state.values.clone());
        if let Some(old) = old
            && end - start > smallest
        {
            for probe in &PROBES[..3] {
                let time = start + probe * (end - start);
                if self.wants_projection(&system, time)? {
                    self.state.history = old;
                    self.state.values = before;
                    self.state.time = start;
                    return Ok(Some((end - start) / 2.0));
                }
            }
        }
        Ok(None)
    }

    /// Whether no choice of states is good at a time within the last step.
    fn wants_projection(&self, system: &Arc<System>, time: f64) -> Outcome<bool> {
        let values = self.interpolate(time);
        let better = self.reselect(system, time, &values)?;
        Ok(better.is_some_and(|other| matches!(other.selection(), Selection::Projection)))
    }

    fn reselect(
        &self,
        system: &Arc<System>,
        time: f64,
        values: &[f64],
    ) -> Outcome<Option<Arc<System>>> {
        let context = context(&self.state, self.host.as_ref(), time);
        system.reselect(&Point {
            time,
            symbols: values,
            parameters: context.parameters,
            host: context.host,
        })
    }

    /// Moves the states onto the constraints between them.
    fn project(&mut self, index: usize) -> Outcome<()> {
        let mut values = std::mem::take(&mut self.state.values);
        let (plan, factors) = &mut self.plans[index];
        let context = context(&self.state, self.host.as_ref(), self.state.time);
        let mut done = true;
        if let Some(projection) = &mut factors.projection {
            let goal =
                |state: &crate::plan::Rate| Goal { value: values[state.symbol], weight: 1.0 };
            let goals: Vec<Goal> = plan.states.iter().map(goal).collect();
            let bounds = vec![(f64::NEG_INFINITY, f64::INFINITY); goals.len()];
            let shift = vec![0.0; plan.system.constraints().len()];
            done = projection.solve(&context, &mut values, &goals, &bounds, &shift).is_ok();
        }
        self.state.values = values;
        if !done {
            let text =
                format!("the constraints between states cannot be met at {} s", self.state.time);
            return Err(vec![error(text)]);
        }
        self.settle(index)
    }

    /// Chooses order and length of the next step.
    fn plan_next(&mut self, length: f64, wished: f64, errors: Errors, fixed: bool) {
        let genuine = self.state.history.genuine();
        let most = self.max_order().min(genuine.saturating_sub(1)).max(1);
        self.state.at_order += 1;
        let order = self.state.order;
        if fixed {
            self.state.order = (order + 1).min(most);
            self.state.step = self.settings.fixed_step;
            return;
        }
        let [_, below, same, above] = errors.terms;
        let bdf = matches!(self.settings.method, Method::Bdf { .. });
        let settled = self.state.at_order > order;
        let lower =
            bdf && (errors.favour_lower(order) || settled && order > 1 && below <= same.min(above));
        if self.state.growing && !lower && errors.made <= 0.5 {
            if order < most {
                self.state.order = order + 1;
                self.state.at_order = 0;
            }
            self.state.step = Some((2.0 * length).max(wished));
            return;
        }
        self.state.growing = false;
        let (mut new, mut term) = (order, same);
        if lower {
            (new, term) = (order - 1, below);
        } else if bdf && order < most && settled {
            let gain = if order == 1 { 0.5 } else { 1.0 };
            if above < gain * same {
                (new, term) = (order + 1, above);
            }
        }
        if new != order {
            self.state.order = new;
            self.state.at_order = 0;
        }
        let (error, power) = if self.settings.method == Method::Trapezoidal {
            (errors.made, 3)
        } else {
            (term / as_float(new + 1), new + 1)
        };
        let factor = (2.0 * error + 1e-4).powf(-1.0 / as_float(power));
        // Growing at once would often only repeat the rejected step.
        let held = self.state.hold > 0;
        self.state.hold = self.state.hold.saturating_sub(1);
        let factor = if factor >= 2.0 {
            if held { 1.0 } else { 2.0 }
        } else if factor <= 1.0 {
            factor.clamp(0.5, 0.9)
        } else {
            1.0
        };
        // A step cut short by the limit says nothing against longer ones.
        let next = length * factor;
        self.state.step = Some(if factor >= 1.0 { next.max(wished) } else { next });
    }

    /// Looks for events in the step just made and handles the first of them.
    fn finish_step(&mut self, start: f64) -> Outcome<f64> {
        let end = self.state.time;
        let mut truth = self.state.truth.clone();
        let mut left = start;
        let mut found = None;
        if !self.signals.quiet.is_empty() || !self.state.held.is_empty() {
            for probe in PROBES {
                let time = if probe < 1.0 { start + probe * (end - start) } else { end };
                let values = self.interpolate(time);
                if self.interrupts(time, &values, &truth, probe >= 1.0) {
                    found = Some(self.locate(left, (time, values), &truth, end - start));
                    break;
                }
                // Triggers that became false can fire again later in the step.
                let now = self.read_signals(time, &values);
                for k in self.signals.structural..truth.len() {
                    truth[k] &= now[k];
                }
                left = time;
            }
        }
        self.state.truth = truth;
        if self.check_step(start, found.as_ref().map(|(time, _)| *time)) {
            return Ok(self.state.time);
        }
        if let Some((time, values)) = found {
            let near = 10.0 * self.settings.event_tolerance.min(1e-3 * (end - start));
            let close = time - start <= near.max(16.0 * f64::EPSILON * time.abs());
            self.state.crowded = if close { self.state.crowded + 1 } else { 0 };
            if self.state.crowded > ROUNDS {
                return Err(vec![self.undecided()]);
            }
            self.state.time = time;
            self.state.values = values;
            self.record_samples();
            if self.sampling == Sampling::Steps {
                self.record_row();
            }
            self.handle_event()?;
            self.check_now();
            return Ok(self.state.time);
        }
        self.state.crowded = 0;
        self.record_samples();
        if self.sampling == Sampling::Steps {
            self.record_row();
        }
        let system = Arc::clone(&self.plan(self.current()).system);
        if system.has_choice()
            && let Some(better) = self.reselect(&system, end, &self.state.values)?
        {
            // Both systems have the same symbols, so the history stays valid.
            let values = self.state.values.clone();
            let index = self.use_system(&better)?;
            self.state.values = values;
            let live = Context { fixed: &[], ..self.context() };
            self.state.held = live.run(&self.plan(index).watch, &self.state.values);
        }
        Ok(end)
    }

    /// Whether conditions at a time differ from those of the last step in a way
    /// that must be handled. Quiet ones count only at the `end` of a step.
    fn interrupts(&self, time: f64, values: &[f64], truth: &[bool], end: bool) -> bool {
        let mode = self.state.mode.as_ref().expect("the run has started").truth();
        let now = self.read_signals(time, values);
        let changed = (0..now.len()).any(|k| {
            if self.signals.quiet[k] && !end {
                return false;
            }
            if k < self.signals.structural {
                mode[k].is_some_and(|held| held != now[k])
            } else {
                now[k] && !truth[k]
            }
        });
        let live = Context { fixed: &[], ..context(&self.state, self.host.as_ref(), time) };
        changed || live.run(&self.plan(self.current()).watch, values) != self.state.held
    }

    /// Narrows down the time of an event between two times, the second of which
    /// is after it. Returns a time just after it with the values there.
    fn locate(
        &self,
        mut left: f64,
        (mut right, mut values): (f64, Vec<f64>),
        truth: &[bool],
        length: f64,
    ) -> (f64, Vec<f64>) {
        // Changes of quiet conditions are not worth a search.
        if !self.interrupts(right, &values, truth, false) {
            return (right, values);
        }
        let tolerance = self.settings.event_tolerance.min(1e-3 * length);
        while right - left > tolerance {
            let middle = f64::midpoint(left, right);
            if middle <= left || middle >= right {
                break;
            }
            let there = self.interpolate(middle);
            if self.interrupts(middle, &there, truth, false) {
                (right, values) = (middle, there);
            } else {
                left = middle;
            }
        }
        (right, values)
    }

    fn restart(&mut self) {
        self.state.history.restart(self.state.time, &self.state.values);
        self.state.order = 1;
        self.state.at_order = 0;
        self.state.hold = 0;
        self.state.growing = true;
        self.state.step = None;
    }

    /// Makes the assignments of events that are due, finds the mode that fits
    /// and restarts from consistent values.
    fn handle_event(&mut self) -> Outcome<()> {
        let mut values = std::mem::take(&mut self.state.values);
        self.fill_inputs(self.state.time, &mut values);
        self.state.values = values;
        let mut seen: Vec<(Mode, Vec<f64>, Vec<f64>)> = Vec::new();
        for round in 0..ROUNDS {
            let fired = self.fire()?;
            let changed = self.choose_mode()?;
            if round > 0 && !fired && !changed {
                self.restart();
                if self.sampling == Sampling::Steps {
                    self.record_row();
                }
                return Ok(());
            }
            let index = self.current();
            let mode = self.state.mode.clone().expect("the mode was just chosen");
            self.settle(index)?;
            let values = &self.state.values;
            let plan = self.plan(index);
            // Exactly at a threshold, rounding can make a condition alternate
            // although nothing else changes. Either choice is right then.
            let same = |(other, held, old): &(Mode, Vec<f64>, Vec<f64>)| {
                *other == mode
                    && *held == self.state.held
                    && plan
                        .known()
                        .all(|k| (values[k] - old[k]).abs() <= self.tolerance(plan, k, values[k]))
            };
            if fired {
                seen.clear();
            } else if seen.iter().any(same) {
                let first = seen.first().is_some_and(|(_, _, old)| {
                    let base = 0..self.model.symbol_count();
                    base.into_iter().all(|k| {
                        let size = self.model.scaling(self.model.symbol_at(k)).0;
                        let allowed = self.settings.relative_tolerance * values[k].abs()
                            + self.settings.absolute_tolerance * size;
                        (values[k] - old[k]).abs() <= allowed
                    })
                });
                if !first {
                    return Err(vec![self.undecided()]);
                }
                self.restart();
                if self.sampling == Sampling::Steps {
                    self.record_row();
                }
                return Ok(());
            }
            seen.push((mode, self.state.held.clone(), self.state.values.clone()));
        }
        Err(vec![self.undecided()])
    }

    /// Makes the assignments of triggers that just became true. Returns whether
    /// there were any.
    fn fire(&mut self) -> Outcome<bool> {
        let model = Arc::clone(&self.model);
        let now = self.read_signals(self.state.time, &self.state.values);
        let first = self.signals.structural;
        let rising: Vec<bool> =
            now.iter().zip(&self.state.truth).map(|(now, before)| *now && !before).collect();
        let runtime = model.runtime();
        let (mut updates, mut due) = (Vec::new(), Vec::new());
        for (event, k) in self.signals.events.iter().zip(first..) {
            if rising[k] {
                due.push(Stage::Event(*event));
                updates.extend(runtime.events[*event].updates.iter().copied());
            }
        }
        let first = first + self.signals.events.len();
        let (mut resets, mut restarted) = (Vec::new(), Vec::new());
        for (integral, k) in self.signals.integrals.iter().zip(first..) {
            if rising[k] {
                restarted.push(Stage::Reset(*integral));
                let integral = &runtime.integrals[*integral];
                resets.push((integral.output, integral.initial));
            }
        }
        self.state.truth = now;
        self.check_updates(&due)?;
        self.assign(&updates);
        // Integrals start again from the new values of discrete variables.
        self.check_updates(&restarted)?;
        self.assign(&resets);
        Ok(!updates.is_empty() || !resets.is_empty())
    }
}

impl Signals {
    fn new(model: &CompiledModel) -> Self {
        let (graph, runtime) = (model.graph(), model.runtime());
        let mut roots = model.conditions().to_vec();
        let structural = roots.len();
        let loud: HashSet<ExprId> = conditions(graph, &model.residuals()).into_iter().collect();
        let mut quiet: Vec<bool> = roots.iter().map(|id| !loud.contains(id)).collect();
        let (mut events, mut integrals) = (Vec::new(), Vec::new());
        for (k, event) in runtime.events.iter().enumerate() {
            if let Some(condition) = event.condition {
                roots.push(condition);
                events.push(k);
            }
        }
        for (k, integral) in runtime.integrals.iter().enumerate() {
            if let Some(reset) = integral.reset {
                roots.push(reset);
                integrals.push(k);
            }
        }
        quiet.extend(roots[structural..].iter().map(|id| is_quiet(graph, *id)));
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        let tape = Tape::new(graph, &roots, symbols, parameters, &[]);
        Self { tape, quiet, structural, events, integrals }
    }
}

/// Solves for the unknowns of a plan with damping and, if necessary, by gradual
/// change. Returns whether it succeeded.
fn solve_carefully(
    plan: &Plan,
    model: &rustscape_ir::Model,
    context: &Context,
    values: &mut Vec<f64>,
) -> Outcome<bool> {
    let mut graph = plan.system.graph().clone();
    let columns: Vec<(usize, f64)> =
        plan.unknowns.iter().map(|id| (id.index(), plan.sizes[id.index()])).collect();
    let goals: Vec<Goal> =
        columns.iter().map(|(k, _)| Goal { value: values[*k], weight: 1e-9 }).collect();
    let bounds = vec![(f64::NEG_INFINITY, f64::INFINITY); columns.len()];
    let counts = (values.len(), context.parameters.len());
    let rows = plan.system.equations();
    let made = Constrained::new(&mut graph, rows, columns, &model.hosts, counts, &plan.conditions);
    let mut equations = made.map_err(|error| vec![error])?;
    let shift = vec![0.0; rows.len()];
    for method in 0..3 {
        let mut trial = values.clone();
        let result = match method {
            0 => equations.solve(context, &mut trial, &goals, &bounds, &shift),
            1 => equations.follow(context, &mut trial, &goals, &bounds),
            _ => equations.flow(context, &mut trial, &goals, &bounds),
        };
        if result.is_ok() {
            *values = trial;
            return Ok(true);
        }
    }
    Ok(false)
}

fn finite(name: &str, value: f64) -> Result<(), Diagnostic> {
    if value.is_finite() {
        return Ok(());
    }
    Err(error(format!("`{name}` must be a finite number, not {value}")))
}

fn check(settings: &Settings) -> Outcome<()> {
    let mut errors = Vec::new();
    let mut positive = |name: &str, value: Option<f64>| {
        if value.is_some_and(|value| !(value.is_finite() && value > 0.0)) {
            errors.push(error(format!("the {name} must be positive")));
        }
    };
    positive("relative tolerance", Some(settings.relative_tolerance));
    positive("absolute tolerance", Some(settings.absolute_tolerance));
    positive("event tolerance", Some(settings.event_tolerance));
    positive("fixed step", settings.fixed_step);
    positive("longest step", settings.max_step);
    if let Method::Bdf { max_order } = settings.method
        && !(1..=5).contains(&max_order)
    {
        errors.push(error("the order must be from 1 to 5"));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
