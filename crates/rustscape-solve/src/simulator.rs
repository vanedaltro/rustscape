//! One run of a model.

mod accelerate;
mod crawl;
mod crossings;
mod exchange;
mod monitor;
mod ringing;
mod search;
mod sensitivity;
mod shorten;
mod turns;
mod watch;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use rustscape_compile::{
    CompiledModel, Mode, Point, Runtime, Selection, SymbolId, SymbolKind, System,
};
use rustscape_ir::{BinaryOp, Diagnostic, ExprId, Number as _, Priority, Stop};

use crate::analog::{Analysis, Clocks, End};
use crate::buffer::{Buffer, Mark};
use crate::ceiling::Ceiling;
use crate::clock::Stopwatch;
use crate::companion::{Companion, Place};
use crate::constrained::{Constrained, Goal};
use crate::count::Counts;
use crate::delay::{Cursor, Delays, Overshoot, REPEATS};
use crate::diagnose::{blame_equations, blame_symbols, largest};
use crate::event::{Cause, Passing};
use crate::host::{Caller, Faults, Given, HostFunctions, next_number};
use crate::impulse::Balance;
use crate::integrate::{Errors, Formula, History, Measure, Past, as_float};
use crate::interrupt::poll;
use crate::limit::Limits;
use crate::plan::{Context, Diverged, Factors, Plan, quiet_conditions, same_held};
use crate::point::{ModelMessage, Points};
use crate::profile::Culprit;
use crate::shape::{Ramp, Shapes, Slew};
use crate::signals::Signals;
use crate::start::{OperatingPoint, Rules, Saved, Start, Wish};
use crate::tally::Tally;
use crate::tape::Tape;
use crate::times::{Activity, RunTimes, during};
use crate::trace::{Sampling, Trace};
use crate::trim::{Trimming, states_behind};

use accelerate::Boost;
use crawl::Crawl;
pub use exchange::{EventOutcome, Exchange, Layout, SavedExchange};
use monitor::Monitor;
use ringing::Stretch;
use search::{Credit, Found, Parts};
pub(crate) use sensitivity::StartSolution;
use sensitivity::Variation;
use shorten::Sooner;
use turns::{Angles, Turning};
pub use watch::{Glance, Watcher};

/// Receives the recorded results during a run.
pub type Receive<'a> = dyn FnMut(&mut Trace) -> Result<(), Vec<Diagnostic>> + 'a;

pub(crate) type Outcome<T> = Result<T, Vec<Diagnostic>>;

/// The most samples of results or of an input in one advance.
const MOST_SAMPLES: f64 = 1e9;

/// The most steps in one advance.
const MOST_STEPS: f64 = 1e12;

/// Samples that are recorded before asking whether to go on.
const SAMPLES_AT_ONCE: usize = 4096;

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
    /// In steps shorter than 1e-4 of the longest one, variables that are no
    /// states may have an error at least 100 times larger, because it does not
    /// last.
    ///
    /// A derivative has an error that is a property of the formula, and so has
    /// the current through a capacitance or a force of inertia. The solver knows
    /// it approximately and holds only the rest of it to this tolerance. The
    /// states themselves are not concerned.
    pub relative_tolerance: f64,
    /// Error allowed in each step relative to the typical size of a variable.
    pub absolute_tolerance: f64,
    /// Use steps of this length in seconds instead of choosing them by error.
    /// Steps are still cut short at events and at the end of an advance.
    /// A step with an event in it is made again so that it ends there, which
    /// counts as a rejected step. The errors of the method are not checked.
    pub fixed_step: Option<f64>,
    /// Longest step in seconds. Without a limit, a step covers at most 1/50 of
    /// the time from the start to the end of the current advance, so that short
    /// events are not overlooked.
    pub max_step: Option<f64>,
    /// How precisely events are located, in seconds.
    pub event_tolerance: f64,
    /// How many events may follow each other without any time passing.
    pub micro_step_limit: usize,
    /// When a change of mode or a jump of an input forces states to jump,
    /// choose their new values such that impulses are balanced. Momentum and
    /// charge are then conserved. Otherwise the new values only satisfy the
    /// equations.
    pub conserve_impulses: bool,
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
            micro_step_limit: 1000,
            conserve_impulses: false,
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
    /// The model paused the run. It can be continued.
    Paused,
    /// The model ended the run, or [`Simulator::finish`] did. It stays at the
    /// time it has reached.
    Finished,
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

    /// Whether somebody has asked to stop. This also takes the request back, so
    /// that the next advance is not stopped by it. Other engines that run beside
    /// this one use it.
    #[must_use]
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::Relaxed)
    }
}

/// The symbols by their names.
fn names(model: &CompiledModel) -> HashMap<String, SymbolId> {
    let symbols = (0..model.symbol_count()).map(|k| model.symbol_at(k));
    symbols.map(|symbol| (model.name(symbol), symbol)).collect()
}

/// The symbols that are recorded: no derivatives, and nothing that was added.
fn columns(model: &CompiledModel) -> Vec<usize> {
    let mut columns: Vec<usize> = (0..model.symbol_count())
        .filter(|k| model.symbol_info(model.symbol_at(*k)).order == 0)
        .collect();
    columns.retain(|k| !model.name(model.symbol_at(*k)).contains('#'));
    columns
}

/// How the solver came to a lower order. An error estimate can be far too small
/// by chance. If it leads from order 2 to 1, the next step is rejected and the
/// order grows again, and that could go on for ever.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lowering {
    /// Whether the last step chose a lower order for the next one.
    now: bool,
    /// Counts down from [`CALM`] after a step of order 1 that was rejected
    /// because of that. Until then, no estimate leads to order 1 again.
    regret: u32,
}

/// Everything that changes during a run.
#[derive(Debug, Clone)]
pub(crate) struct State {
    pub started: bool,
    /// Start of the run.
    pub begin: f64,
    pub time: f64,
    /// Values of all symbols of the current system.
    pub values: Vec<f64>,
    pub system: Option<Arc<System>>,
    pub mode: Option<Mode>,
    /// Truth of the conditions of the current plan.
    pub held: Vec<f64>,
    /// Truth of the signals.
    pub truth: Vec<bool>,
    pub parameters: Vec<f64>,
    pub inputs: Vec<Given>,
    /// An input or parameter changed since the last step.
    pub disturbed: bool,
    pub history: History,
    pub order: usize,
    /// Steps made with this order.
    pub at_order: usize,
    /// Steps to make before the length may grow again after a rejected one.
    pub hold: usize,
    /// Whether order and step still grow quickly after a restart.
    pub growing: bool,
    /// Length of the next step, if known.
    pub step: Option<f64>,
    /// Number of samples recorded at regular intervals, a whole number.
    pub samples: f64,
    /// Events in immediate succession.
    pub crowded: usize,
    /// When the first of them happened.
    pub crowded_since: f64,
    /// Counts down from [`CALM`] after a step that was rejected because of a
    /// variable that is no state, and from twice as much after another one.
    /// Refined values are computed while it is above [`CALM`].
    pub strain: u32,
    pub lowering: Lowering,
    pub ceiling: Ceiling,
    pub stretch: Stretch,
    pub credit: Credit,
    pub turning: Turning,
    /// How many of the last events had no measurable time between them.
    pub stalled: usize,
    /// Which checks of the model are violated.
    pub violated: Vec<bool>,
    /// Why the run cannot go on.
    pub failed: Vec<Diagnostic>,
    /// Charts that are in a mode for a single micro-step.
    pub passing: Vec<Option<Passing>>,
    pub ramps: Vec<Ramp>,
    pub slews: Vec<Slew>,
    /// Where each delay reads the past of its input.
    pub cursors: Vec<Cursor>,
    /// The first value of each delayed signal.
    pub held_back: Vec<f64>,
    /// Totals of the tally.
    pub totals: Vec<f64>,
    /// For each variation, the slope of every symbol.
    pub slopes: Vec<Vec<f64>>,
    pub slope_history: Vec<History>,
    /// For each variation, how the time of the event being handled moves.
    pub shift: Vec<f64>,
    /// When each timer is due next.
    pub timers: Vec<f64>,
    /// How the model asked to stop.
    pub stop: Option<Stop>,
    pub end: End,
    /// The time for which the events of each solution have happened.
    pub point: Option<u64>,
    /// What messages that appear only when they change said last.
    pub said: BTreeMap<(usize, usize), Arc<str>>,
    /// The error with which the model ended the run.
    pub fatal: Option<Diagnostic>,
}

/// The complete state of a run at one moment.
#[derive(Debug, Clone)]
pub struct Snapshot {
    model: Arc<CompiledModel>,
    state: State,
    past: Vec<Buffer>,
    /// The results this belongs to, with their numbers of rows and changes.
    recording: (Arc<()>, usize, usize),
    /// The series of regular samples this belongs to.
    series: Arc<()>,
    /// What sensitivities were followed.
    followed: Vec<String>,
    place: Option<Place>,
}

/// Runs a compiled model.
///
/// All values are in SI units. Each simulator is independent; several can use
/// the same compiled model on different threads.
pub struct Simulator {
    pub(crate) model: Arc<CompiledModel>,
    pub(crate) settings: Settings,
    host: Option<Caller>,
    pub(crate) companion: Option<Arc<dyn Companion>>,
    /// What went wrong in the host program.
    pub(crate) faults: Arc<Faults>,
    names: HashMap<String, SymbolId>,
    /// Initial values that were given instead of those of the model, by symbol.
    given_starts: HashMap<SymbolId, f64>,
    pub(crate) signals: Signals,
    monitor: Monitor,
    pub(crate) clocks: Clocks,
    angles: Angles,
    parts: Parts,
    pub(crate) analysis: Analysis,
    pub(crate) points: Points,
    /// Conditions that cause no events of their own but may cause jumps.
    quiet: Option<Arc<Tape>>,
    /// What the model wrote.
    pub(crate) written: Vec<ModelMessage>,
    pub(crate) shapes: Shapes,
    pub(crate) delays: Delays,
    pub(crate) plans: Vec<(Arc<Plan>, Factors)>,
    /// Balances of impulses, as far as they were needed.
    pub(crate) balances: Vec<(Mode, Option<Balance>)>,
    pub(crate) state: State,
    /// What happened most recently, for messages.
    pub(crate) recent: VecDeque<Cause>,
    cancel: Cancel,
    warnings: Vec<Diagnostic>,
    columns: Vec<usize>,
    pub(crate) sampling: Sampling,
    pub(crate) trace: Trace,
    pub(crate) tally: Option<Tally>,
    /// Is shown every step.
    watcher: Option<Watcher>,
    pub(crate) counts: Counts,
    pub(crate) times: Option<Box<RunTimes>>,
    /// The operating point being solved for.
    pub(crate) trimming: Option<Trimming>,
    /// Parameters and inputs whose influence is followed.
    variations: Vec<Variation>,
    /// Slopes at the end of a step that was not accepted yet.
    trial_slopes: Vec<Vec<f64>>,
    /// Differs between results that have nothing in common.
    recording: Arc<()>,
    /// Differs between series of regular samples. Unlike `recording`, it stays
    /// when somebody takes the results away.
    series: Arc<()>,
    boost: Boost,
    crawl: Crawl,
}

/// The result of a step that is not accepted yet.
struct Attempt {
    values: Vec<f64>,
    /// The same without known errors.
    refined: Option<Vec<f64>>,
    errors: Errors,
}

/// Times that differ by less than this, relative to their size, are the same.
const NOTHING: f64 = 4.0 * f64::EPSILON;

/// For how many steps a rejected step is remembered. The second one within this
/// time starts refined values, which cost about as much as an iteration for each
/// step, and they end after as many good steps. A single one is what any bend of
/// a signal causes.
const CALM: u32 = 100;

/// What it means that no choice of states is valid.
const DEPENDENT: &str = "the constraints between the states stop being independent here; a \
                         mechanism with closed loops can lock or go on in several ways where its \
                         bars lie in one line; stop before it, or add what decides the way, such \
                         as elasticity";

/// How often conditions may change at one moment before giving up.
pub(crate) const ROUNDS: usize = 100;

/// Relative positions at which a step is searched for events.
const PROBES: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

fn context<'a>(state: &'a State, host: Option<&'a Caller>, time: f64) -> Context<'a> {
    Context {
        time,
        parameters: &state.parameters,
        fixed: &state.held,
        host: host.map(|host| host.at(time)),
    }
}

impl Simulator {
    /// Prepares a run. Nothing is computed until it is started or advanced.
    ///
    /// # Errors
    ///
    /// Fails if the settings make no sense.
    pub fn new(model: Arc<CompiledModel>, settings: Settings) -> Outcome<Self> {
        check(&settings)?;
        let count = model.symbol_count();
        let (names, columns) = (names(&model), columns(&model));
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
            samples: 0.0,
            crowded: 0,
            crowded_since: 0.0,
            strain: 0,
            lowering: Lowering::default(),
            ceiling: Ceiling::default(),
            stretch: Stretch::default(),
            credit: Credit::default(),
            turning: Turning::default(),
            stalled: 0,
            violated: Vec::new(),
            failed: Vec::new(),
            passing: Vec::new(),
            ramps: Vec::new(),
            slews: Vec::new(),
            cursors: Vec::new(),
            held_back: Vec::new(),
            totals: Vec::new(),
            slopes: Vec::new(),
            slope_history: Vec::new(),
            shift: Vec::new(),
            timers: Vec::new(),
            stop: None,
            end: End::Ahead,
            point: None,
            said: BTreeMap::new(),
            fatal: None,
        };
        let (graph, runtime) = (model.graph(), model.runtime());
        let sizes = (count, state.parameters.len());
        let signals = Signals::new(&model);
        let mut simulator = Self {
            angles: Angles::new(&model, &signals.roots),
            parts: Parts::new(&model, &signals),
            signals,
            monitor: Monitor::new(&model),
            clocks: Clocks::new(&model),
            analysis: Analysis::default(),
            points: Points::new(&model),
            quiet: quiet_conditions(&model).map(Arc::new),
            written: Vec::new(),
            shapes: Shapes::new(graph, runtime, sizes.0, sizes.1),
            delays: Delays::new(graph, runtime, sizes.0, sizes.1),
            balances: Vec::new(),
            recent: VecDeque::new(),
            settings,
            host: None,
            companion: None,
            faults: Arc::default(),
            names,
            given_starts: HashMap::new(),
            plans: Vec::new(),
            state,
            cancel: Cancel::default(),
            warnings: Vec::new(),
            columns,
            sampling: Sampling::Steps,
            trace: Trace::new(titles),
            tally: None,
            watcher: None,
            counts: Counts::default(),
            times: None,
            trimming: None,
            variations: Vec::new(),
            trial_slopes: Vec::new(),
            recording: Arc::new(()),
            series: Arc::new(()),
            boost: Boost::default(),
            crawl: Crawl::default(),
            model,
        };
        let targets = simulator.targets();
        for symbol in simulator.model.runtime().inputs.values() {
            let value = targets.iter().find(|wish| wish.symbol == *symbol).map_or(0.0, |w| w.value);
            simulator.state.inputs.push(Given::new(symbol.index(), value));
        }
        Ok(simulator)
    }

    // --- What users set and read

    /// The compiled model.
    #[must_use]
    pub fn model(&self) -> &CompiledModel {
        &self.model
    }

    /// Supplies the host functions of the model. During a run, others apply from
    /// the current time on. Snapshots do not contain them.
    pub fn set_host_functions(&mut self, host: HostFunctions) {
        let names = self.model.model().hosts.iter().map(|host| host.name.clone()).collect();
        self.host = Some(Caller::new(host, names, Arc::clone(&self.faults)));
        // Whatever depends on them can jump.
        self.state.disturbed |= self.state.started;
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
            Diagnostic::error("not-adjustable", format!("`{name}` is not an adjustable parameter"))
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
        let time = self.state.time;
        let changed = self.given_mut(name)?.grow(value, rate, time);
        self.state.disturbed |= changed;
        Ok(())
    }

    /// Uses another initial value, in SI units, for a variable that has one. Its
    /// priority stays. It counts from the next start on.
    ///
    /// # Errors
    ///
    /// Fails if the variable has no initial value or the number is not finite.
    pub fn set_initial(&mut self, name: &str, value: f64) -> Result<(), Diagnostic> {
        finite(name, value)?;
        let symbol = self.symbol_named(name).filter(|symbol| {
            let targets = &self.model.runtime().targets;
            targets.iter().any(|target| target.symbol == *symbol)
        });
        let Some(symbol) = symbol else {
            let text = format!("`{name}` has no initial value that could be replaced");
            return Err(Diagnostic::error("unknown-name", text));
        };
        self.given_starts.insert(symbol, value);
        Ok(())
    }

    /// Lets a run that has not started begin at a time other than zero, in
    /// seconds.
    ///
    /// # Errors
    ///
    /// Fails if the run has started or the time is not finite.
    pub fn begin_at(&mut self, time: f64) -> Result<(), Diagnostic> {
        finite("the time of the start", time)?;
        if self.state.started {
            return Err(Diagnostic::error("invalid-request", "the run has started already"));
        }
        self.state.time = time;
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

    /// The current value of a symbol of the compiled model, in SI units.
    #[must_use]
    pub fn value_at(&self, symbol: SymbolId) -> f64 {
        self.state.values.get(symbol.index()).copied().unwrap_or(f64::NAN)
    }

    /// Follows the largest absolute values of some variables from now on, whatever is
    /// recorded. Names that do not exist are left out.
    pub fn follow_peaks(&mut self, names: &[&str]) {
        let symbols = names.iter().filter_map(|name| self.symbol_named(name));
        self.counts.peaks = symbols.map(|symbol| (symbol, 0.0)).collect();
        if self.state.started {
            self.note_peaks();
        }
    }

    /// The largest absolute value of a variable at the start and at the ends of all
    /// steps, in SI units, or `None` if [`follow_peaks`](Self::follow_peaks) did not
    /// get its name.
    #[must_use]
    pub fn peak(&self, name: &str) -> Option<f64> {
        let symbol = self.symbol_named(name)?;
        self.counts.peaks.iter().find(|own| own.0 == symbol).map(|own| own.1)
    }

    fn note_peaks(&mut self) {
        for (symbol, peak) in &mut self.counts.peaks {
            *peak = peak.max(self.state.values[symbol.index()].abs());
        }
    }

    /// Chooses what to record, for all variables if `names` is empty. Earlier
    /// results are dropped.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable or the interval is not positive.
    pub fn record(&mut self, names: &[&str], sampling: Sampling) -> Outcome<()> {
        let mut errors = Vec::new();
        if let Some(interval) = sampling.interval()
            && !(interval.is_finite() && interval > 0.0)
        {
            errors.push(Diagnostic::error(
                "invalid-setting",
                "the sampling interval must be positive",
            ));
        }
        let mut columns = Vec::new();
        for name in names {
            match self.symbol_named(name) {
                Some(id) => columns.push(id.index()),
                None => errors.push(Diagnostic::error(
                    "unknown-name",
                    format!("there is no variable `{name}`"),
                )),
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
        self.recording = Arc::new(());
        self.series = Arc::new(());
        self.sampling = sampling;
        if let Some(interval) = sampling.interval() {
            // The next multiple of the interval from here on.
            let (begin, now) = (self.state.begin, self.state.time);
            let mut samples = ((now - begin) / interval).floor().max(0.0);
            if begin + samples * interval < now {
                samples = next_number(samples);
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
        let past = self.delays.buffers.clone();
        let (rows, changes) = (self.trace.times.len(), self.trace.changes.len());
        let recording = (Arc::clone(&self.recording), rows, changes);
        Snapshot {
            model: Arc::clone(&self.model),
            state: self.state.clone(),
            past,
            recording,
            series: Arc::clone(&self.series),
            followed: self.followed(),
            place: self.companion_place(),
        }
    }

    /// Returns to a saved state, also one of another simulator of the same
    /// compiled model. Results recorded after that time are dropped.
    ///
    /// # Errors
    ///
    /// Fails if the snapshot belongs to another model, or a companion cannot go
    /// back.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Outcome<()> {
        if !Arc::ptr_eq(&self.model, &snapshot.model) {
            return Err(vec![Diagnostic::error(
                "wrong-snapshot",
                "this snapshot belongs to another model",
            )]);
        }
        if snapshot.state.started && snapshot.followed != self.followed() {
            return Err(vec![Diagnostic::error(
                "wrong-snapshot",
                "this snapshot belongs to a run with other sensitivities",
            )]);
        }
        if let Some(system) = &snapshot.state.system {
            self.prepare(system)?;
        }
        self.companion_returns(snapshot.place.as_ref())?;
        let totals = self.state.totals.len();
        self.state = snapshot.state.clone();
        self.delays.buffers.clone_from(&snapshot.past);
        self.recent.clear();
        if self.state.order > self.max_order() {
            // The other run used a method of higher order.
            self.state.order = self.max_order();
            self.state.at_order = 0;
        }
        let now = self.state.time;
        let mut rows = self.trace.times.iter().take_while(|time| **time <= now).count();
        let mut changes = self.trace.changes.iter().take_while(|c| c.time <= now).count();
        // Something can have happened at the same time but after the snapshot.
        let (recording, own_rows, own_changes) = &snapshot.recording;
        if Arc::ptr_eq(&self.recording, recording) {
            (rows, changes) = (rows.min(*own_rows), changes.min(*own_changes));
        }
        self.trace.truncate(rows, changes);
        self.state.totals.resize(totals, 0.0);
        // In its own series, the snapshot knows which samples were taken.
        if self.sampling.interval().is_some() && !Arc::ptr_eq(&self.series, &snapshot.series) {
            let sampling = self.sampling;
            let recording = Arc::clone(&self.recording);
            let trace = std::mem::replace(&mut self.trace, Trace::new(Vec::new()));
            self.record(&[], sampling)?;
            // The sample at the current time may have been taken already.
            if trace.times.last() == Some(&self.state.time) {
                self.state.samples += 1.0;
            }
            self.trace = trace;
            self.recording = recording;
        }
        self.show(Glance::Back);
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

    pub(crate) fn context_at(&self, time: f64) -> Context<'_> {
        context(&self.state, self.host.as_ref(), time)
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
        let parameters = self.state.parameters.len();
        let (runtime, read) = (self.model.runtime(), &self.signals.read);
        let model = self.model.model();
        let made =
            during(Activity::Analysis, || Plan::new(system, model, parameters, runtime, read));
        let (mut plan, mut factors) = made.map_err(|error| vec![error])?;
        self.boost.plan(&mut plan, &mut factors);
        factors.blame = self.counts.shared.as_ref().map(|_| vec![0; plan.unknowns.len()]);
        self.warn_of_bytecode();
        self.plans.push((Arc::new(plan), factors));
        for note in system.notes() {
            self.warn(note.clone());
        }
        Ok(self.plans.len() - 1)
    }

    /// The plan in use.
    pub(crate) fn current(&self) -> usize {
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
        let old = self.state.system.as_ref();
        for slopes in &mut self.state.slopes {
            let mut known = HashMap::new();
            if let Some(old) = old {
                known.extend((base..old.symbol_count()).map(|k| (key(old, k), slopes[k])));
            }
            slopes.truncate(base);
            for k in base..system.symbol_count() {
                slopes.push(known.get(&key(system, k)).copied().unwrap_or(0.0));
            }
        }
        self.state.values = values;
        self.state.system = Some(Arc::clone(system));
        Ok(index)
    }

    /// Values of expressions of the whole model.
    pub(crate) fn run_base(&self, tape: &Tape, time: f64, values: &[f64]) -> Vec<f64> {
        let context = Context { fixed: &[], ..context(&self.state, self.host.as_ref(), time) };
        context.run(tape, &values[..self.model.symbol_count()])
    }

    pub(crate) fn evaluate_base(&self, roots: &[ExprId]) -> Vec<f64> {
        self.evaluate_at(roots, self.state.time, &self.state.values)
    }

    /// The values of expressions of the model at this moment.
    pub(crate) fn evaluate_with(&self, roots: &[ExprId], values: &[f64]) -> Vec<f64> {
        self.evaluate_at(roots, self.state.time, values)
    }

    fn evaluate_at(&self, roots: &[ExprId], time: f64, values: &[f64]) -> Vec<f64> {
        let (symbols, parameters) = (self.model.symbol_count(), self.state.parameters.len());
        let tape = Tape::new(self.model.graph(), roots, symbols, parameters, &[]);
        self.run_base(&tape, time, values)
    }

    pub(crate) fn read_signals(&self, time: f64, values: &[f64]) -> Vec<bool> {
        let results = self.run_base(&self.signals.tape, time, values);
        results.into_iter().map(|value| value != 0.0).collect()
    }

    /// Chooses the system and the branches that fit the current values. Returns
    /// whether anything changed.
    pub(crate) fn choose_mode(&mut self) -> Outcome<bool> {
        let truth = self.read_signals(self.state.time, &self.state.values);
        let mut position = HashMap::new();
        for (k, id) in self.model.conditions().iter().enumerate() {
            position.insert(*id, k);
        }
        let mode = self.model.mode(|_, id| truth[position[&id]]);
        let mut changed = false;
        if self.state.mode.as_ref() != Some(&mode) {
            let system = during(Activity::Analysis, || self.model.system(&mode));
            let system = system.map_err(|errors| {
                let time = self.state.time;
                let dated = |mut error: Diagnostic| {
                    let advice = error.help.take().map_or_else(String::new, |help| help + "; ");
                    error.help(format!("{advice}this happened at {time} s"))
                };
                errors.into_iter().map(dated).collect()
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
        changed |= !same_held(&held, &self.state.held);
        self.state.held = held;
        Ok(changed)
    }

    /// Puts everything known beforehand for the current time into a list of
    /// values.
    pub(crate) fn fill_known(&self, values: &mut [f64]) {
        self.fill_inputs(self.state.time, values);
        self.fill_delays(self.state.time, values);
    }

    /// Puts the inputs and shaped signals for a time into a list of values.
    fn fill_inputs(&self, time: f64, values: &mut [f64]) {
        let system = self.state.system.as_ref();
        for given in &self.state.inputs {
            values[given.symbol()] = self.given_at(given, time);
            let id = self.model.symbol_at(given.symbol());
            if let Some(rate) = system.and_then(|system| system.derivative(id)) {
                values[rate.index()] = self.given_rate(given, time);
            }
        }
        self.fill_shapes(time, values);
    }

    // --- Start

    /// Initial values of discrete variables.
    pub(crate) fn first_discrete(&self) -> Vec<f64> {
        let unknown = |wish: &Wish| self.model.is_unknown(wish.symbol);
        self.targets().iter().filter(|wish| !unknown(wish)).map(|wish| wish.value).collect()
    }

    /// Initial values of variables in the model.
    pub(crate) fn targets(&self) -> Vec<Wish> {
        let targets = &self.model.runtime().targets;
        let roots: Vec<ExprId> = targets.iter().map(|target| target.value).collect();
        let values = self.evaluate_base(&roots);
        let wish = |(target, value): (&rustscape_compile::Target, f64)| Wish {
            symbol: target.symbol,
            value: self.given_starts.get(&target.symbol).copied().unwrap_or(value),
            priority: target.priority,
            from_model: true,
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
        self.start_with(start, false)
    }

    /// Like [`Simulator::start`] with [`Start::Steady`], but looks for the point of
    /// rest near the current values first. After a small change of a parameter,
    /// this is faster, and of several points of rest it finds the one that the
    /// model would stay at.
    ///
    /// # Errors
    ///
    /// Fails if no consistent values can be found.
    pub fn rest_again(&mut self) -> Outcome<()> {
        let near = self.state.started && self.start_with(&Start::Steady, true).is_ok();
        if near { Ok(()) } else { self.start(&Start::Steady) }
    }

    /// Like [`Simulator::rest_again`], but near given values.
    ///
    /// # Errors
    ///
    /// Fails if no consistent values can be found.
    pub fn rest_near(&mut self, point: &OperatingPoint) -> Outcome<()> {
        let values = self.match_point(point);
        self.state.values = vec![0.0; self.model.symbol_count()];
        for (id, value) in values {
            self.state.values[id.index()] = value;
        }
        self.state.started = true;
        self.rest_again()
    }

    fn start_with(&mut self, start: &Start, near: bool) -> Outcome<()> {
        poll(self.state.time)?;
        self.faults.clear();
        let result = self.noted(Activity::Start, |run| run.start_from(start, near));
        // This explains everything that went wrong afterwards.
        self.faults.check().inspect_err(|_| self.state.started = false)?;
        result
    }

    /// With `near`, the search begins with the current values.
    fn start_from(&mut self, start: &Start, near: bool) -> Outcome<()> {
        let clock = Stopwatch::start();
        let model = Arc::clone(&self.model);
        if !model.model().hosts.is_empty() && self.host.is_none() {
            let names: Vec<&str> = model.model().hosts.iter().map(|h| h.name.as_str()).collect();
            let text = format!("this model needs host functions: {}", names.join(", "));
            return Err(vec![Diagnostic::error("missing-host-function", text)]);
        }
        if let Some(companion) = &self.companion {
            companion.begin();
        }
        self.state.started = false;
        self.state.totals.fill(0.0);
        self.counts.restart();
        for (_, factors) in &mut self.plans {
            factors.work = (0, 0);
            factors.blame.iter_mut().for_each(|blame| blame.fill(0));
        }
        self.state.system = None;
        self.state.mode = None;
        self.state.held.clear();
        self.state.ramps.clear();
        self.state.slews.clear();
        self.state.cursors.clear();
        self.state.held_back.clear();
        self.state.timers.clear();
        self.state.stop = None;
        self.state.end = End::Ahead;
        self.state.point = None;
        self.state.said.clear();
        self.state.fatal = None;
        self.written.clear();
        self.delays.buffers.clear();
        if !near {
            self.state.values = vec![0.0; model.symbol_count()];
        }
        self.warnings.clear();
        for warning in &model.model().warnings {
            self.warn(warning.clone());
        }
        self.state.begin = self.state.time;
        self.restart_samples();
        self.warn_of_bytecode();
        self.begin_checks()?;
        let targets = self.targets();
        for wish in targets.iter().filter(|_| !near) {
            self.state.values[wish.symbol.index()] = wish.value;
        }
        let mut saved = Saved::new();
        if let Start::From(point) = start {
            saved = self.match_point(point);
            for (id, value) in &saved {
                self.state.values[id.index()] = *value;
            }
        }
        self.begin_phase();
        let rules = match start {
            Start::Targets => Rules::Model,
            Start::Steady => Rules::Steady,
            Start::From(_) => Rules::Saved,
        };
        self.begin_slopes(&targets);
        for id in saved.keys() {
            self.state.slopes.iter_mut().for_each(|slopes| slopes[id.index()] = 0.0);
        }
        self.start_charts(&saved);
        self.find_start(&targets, &saved, rules)?;
        self.start_events(&targets, &saved, rules)?;
        if let Some(shared) = &mut self.counts.shared {
            shared.end_start();
        }
        self.start_shapes()?;
        self.start_delays()?;
        self.check_start()?;
        self.state.started = true;
        self.state.disturbed = false;
        self.state.samples = 0.0;
        (self.state.crowded, self.state.stalled) = (0, 0);
        self.state.credit = self.parts.credit();
        self.restart();
        self.trace = Trace::new(std::mem::take(&mut self.trace.names));
        self.recording = Arc::new(());
        self.series = Arc::new(());
        self.record_first_modes();
        match self.sampling {
            Sampling::Steps => self.record_row(),
            _ => self.record_samples()?,
        }
        self.note_peaks();
        self.finish_point();
        self.companion_starts()?;
        self.end_start_phase();
        self.counts.elapsed = clock.elapsed();
        Ok(())
    }

    /// Alternates between solving and choosing the mode until both agree.
    pub(crate) fn find_start(
        &mut self,
        targets: &[Wish],
        saved: &Saved,
        rules: Rules,
    ) -> Outcome<()> {
        let mut values = std::mem::take(&mut self.state.values);
        self.fill_known(&mut values);
        self.state.values = values;
        self.choose_mode()?;
        for _ in 0..ROUNDS {
            // What an earlier mode, or the values before an event at the start,
            // could not meet says nothing about this attempt.
            self.warnings.retain(|message| message.code.as_deref() != Some("approximate-start"));
            let mut values = std::mem::take(&mut self.state.values);
            self.fill_known(&mut values);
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
            // A state such as `der(x)` may be known under the name of a
            // variable that equals it.
            let mut named: HashSet<SymbolId> = own.iter().map(|(id, _)| **id).collect();
            for (id, _) in system.eliminated() {
                if let Some(entry) = saved.get_key_value(id)
                    && let [state] = states_behind(&system, *id)[..]
                    && named.insert(state)
                {
                    own.push(entry);
                }
            }
            own.sort_by_key(|(id, _)| id.index());
            wishes.extend(own.into_iter().map(|(id, value)| Wish {
                symbol: *id,
                value: *value,
                priority: Priority::High,
                from_model: false,
            }));
            self.solve_start(current, &wishes, rules)?;
            let current = self.suit_states(current)?;
            self.settle(current)?;
            if !self.choose_mode()? {
                return Ok(());
            }
        }
        Err(vec![self.undecided()])
    }

    /// Chooses other states if the first ones do not determine the rest at the
    /// present values. Before a start or a change of the structure, these were
    /// not known.
    pub(crate) fn suit_states(&mut self, index: usize) -> Outcome<usize> {
        let system = Arc::clone(&self.plan(index).system);
        let time = self.state.time;
        match self.reselect(&system, time, &self.state.values)? {
            Some(better) if system.has_choice() => {
                let values = self.state.values.clone();
                let index = self.use_system(&better)?;
                self.state.values = values;
                let live = Context { fixed: &[], ..self.context() };
                self.state.held = live.run(&self.plan(index).watch, &self.state.values);
                Ok(index)
            }
            _ => Ok(index),
        }
    }

    /// Finds the variables of a saved point and reports those that are missing.
    fn match_point(&mut self, point: &OperatingPoint) -> Saved {
        let mut found = Saved::new();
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
            self.warn(Diagnostic::warning(
                "unused-value",
                format!("saved values that do not fit this model: {}", missing.join(", ")),
            ));
        }
        found
    }

    /// Solves for all unknowns with the states as they are.
    pub(crate) fn settle(&mut self, index: usize) -> Outcome<()> {
        // Delays may depend on the solution.
        for _ in 0..REPEATS {
            if !self.settle_once(index)? {
                return self.settle_slopes(index);
            }
        }
        let time = self.state.time;
        Err(vec![Diagnostic::error(
            "never-settles",
            format!("the delays of this model never settle at {time} s"),
        )])
    }

    /// Solves with the delays as they are. Returns whether they changed.
    fn settle_once(&mut self, index: usize) -> Outcome<bool> {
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
            if !solve_carefully(
                plan,
                self.model.model(),
                self.model.runtime(),
                &context,
                &mut values,
            )? {
                failure = Some(diverged);
            }
        }
        plan.complete(&context, &mut values);
        let moved = failure.is_none() && self.fill_delays(time, &mut values);
        self.state.values = values;
        let Some(diverged) = failure else { return Ok(moved) };
        let text = format!("no solution was found for the state reached at {time} s");
        let message = self.blame(Diagnostic::error("no-solution", text), &diverged);
        // Later, what a source gives may have led to a state without a solution.
        Err(vec![if self.state.started { message } else { self.with_certain_reason(message) }])
    }

    /// Adds the culprits of a failed solution to a message.
    fn blame(&self, message: Diagnostic, diverged: &Diverged) -> Diagnostic {
        let (model, system) = (self.model.model(), &self.plan(self.current()).system);
        let message = blame_symbols(message, model, system, &diverged.unknowns);
        blame_equations(message, model, system, &diverged.equations)
    }

    // --- Recording

    pub(crate) fn record_row(&mut self) {
        let values = &self.state.values;
        let row = self.columns.iter().map(|k| values[*k]);
        during(Activity::Recording, || self.trace.push(self.state.time, row));
    }

    /// Records the values just before an event at the current time, unless they
    /// were recorded as a sample.
    fn record_before_event(&mut self) {
        let sampled = self.sampling != Sampling::Steps
            && self.trace.times.last().is_some_and(|time| *time >= self.state.time);
        if self.sampling.has_events() && !sampled {
            self.record_row();
        }
    }

    /// Records the samples due up to the current time. One step can have so many
    /// that the work must be able to end in between.
    fn record_samples(&mut self) -> Outcome<()> {
        during(Activity::Recording, || self.take_due_samples())
    }

    fn take_due_samples(&mut self) -> Outcome<()> {
        let Some(interval) = self.sampling.interval() else { return Ok(()) };
        for count in 1_usize.. {
            let time = self.state.begin + self.state.samples * interval;
            // Three times 0.1 is a little more than 0.3 because of rounding. Such
            // a sample is due now: a run to 0.3 s would never have it.
            if time > self.state.time + NOTHING * self.state.time.abs() {
                break;
            }
            let time = time.min(self.state.time);
            if count.is_multiple_of(SAMPLES_AT_ONCE) {
                poll(self.state.time)?;
            }
            let values = self.interpolate(time);
            self.trace.push(time, self.columns.iter().map(|k| values[*k]));
            self.state.samples = next_number(self.state.samples);
        }
        Ok(())
    }

    /// Refuses to advance to a time with so many samples or steps on the way that
    /// they would fill the memory or never end.
    fn check_samples(&self, to: f64) -> Outcome<()> {
        let refuse = |interval: f64, what: &str| {
            if (to - self.state.time) / interval <= MOST_SAMPLES {
                return Ok(());
            }
            let text = format!(
                "{what} every {interval:e} s until {to:?} s would be more than {MOST_SAMPLES:e} times"
            );
            Err(vec![Diagnostic::error("invalid-setting", text).help("choose a longer interval")])
        };
        if let Some(interval) = self.sampling.interval() {
            refuse(interval, "recording")?;
        }
        let mut inputs = self.input_intervals();
        inputs
            .try_for_each(|(name, interval)| refuse(interval, &format!("asking for `{name}`")))?;
        let longest = self.settings.fixed_step.or(self.settings.max_step);
        if longest.is_some_and(|step| (to - self.state.time) / step > MOST_STEPS) {
            let text = format!("more than {MOST_STEPS:e} steps would be needed until {to:?} s");
            let help = "choose longer steps or an earlier end";
            return Err(vec![Diagnostic::error("invalid-setting", text).help(help)]);
        }
        Ok(())
    }

    /// How much each of the last points counts at a time within the last step.
    fn interpolation_weights(&self, time: f64) -> Vec<f64> {
        let order = match self.settings.method {
            // Straight lines would be less accurate than the steps.
            Method::Trapezoidal => 2,
            _ => self.state.order,
        };
        let history = &self.state.history;
        let count = (order + 1).min(history.genuine()).max(2);
        history.extrapolate(count, time).0
    }

    /// Values at a time within the last step.
    pub(crate) fn interpolate(&self, time: f64) -> Vec<f64> {
        let history = &self.state.history;
        let mut values = history.points[0].values.to_vec();
        if time.to_bits() == history.points[0].time.to_bits() {
            return values;
        }
        let plan = self.plan(self.current());
        let weights = self.interpolation_weights(time);
        for symbol in plan.known() {
            values[symbol] = history.combine(&weights, symbol);
        }
        self.fill_inputs(time, &mut values);
        self.fill_constant_delays(time, &mut values);
        let context = context(&self.state, self.host.as_ref(), time);
        plan.complete(&context, &mut values);
        for _ in 0..REPEATS {
            if !self.fill_delays(time, &mut values) {
                break;
            }
            plan.complete(&context, &mut values);
        }
        values
    }

    /// The same for some unknowns and states, without what depends on them.
    /// Delays must be constant.
    pub(crate) fn interpolate_some(&self, time: f64, symbols: &[usize]) -> Vec<f64> {
        let history = &self.state.history;
        let mut values = history.points[0].values.to_vec();
        if time.to_bits() != history.points[0].time.to_bits() {
            let weights = self.interpolation_weights(time);
            for &symbol in symbols {
                values[symbol] = history.combine(&weights, symbol);
            }
            self.fill_inputs(time, &mut values);
            self.fill_constant_delays(time, &mut values);
        }
        values
    }

    // --- Advancing

    /// Advances to a time, starting the run first if necessary.
    ///
    /// # Errors
    ///
    /// Fails if the equations cannot be solved, or if the steps stay so short
    /// that the run would never end. The simulator then stays at the last good
    /// time, and results up to there can be read.
    pub fn advance(&mut self, to: f64) -> Outcome<Progress> {
        self.advance_with(to, &mut |_| Ok(()))
    }

    /// Like [`Simulator::advance`], and hands over the results recorded so far
    /// after the start and after each step. `receive` can take rows and changes
    /// out of the trace, so that it does not grow.
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::advance`], or with the errors of `receive`.
    pub fn advance_with(&mut self, to: f64, receive: &mut Receive) -> Outcome<Progress> {
        self.check_advance(to)?;
        self.hand_over(receive)?;
        if let Some(progress) = self.stopped(receive)? {
            return Ok(progress);
        }
        while self.state.time < to {
            if let Some(progress) = self.one_step(to, receive)? {
                return Ok(progress);
            }
        }
        // An event exactly at the end can violate an assertion.
        self.can_go_on()?;
        Ok(Progress::Reached)
    }

    /// Does one step of [`Simulator::advance_with`], or nothing but the start if
    /// the time is reached with it. Called until it says how the advance ended,
    /// it does the same to the last bit. `None` means that there is more to do.
    ///
    /// Whoever wants to look at a run while it goes on advances it with this: a
    /// shorter advance would end a step where none ends otherwise, and change
    /// the results a little.
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::advance_with`].
    pub fn proceed(&mut self, to: f64, receive: &mut Receive) -> Outcome<Option<Progress>> {
        self.check_advance(to)?;
        if !(self.trace.times.is_empty() && self.trace.changes.is_empty()) {
            self.hand_over(receive)?;
        }
        if let Some(progress) = self.stopped(receive)? {
            return Ok(Some(progress));
        }
        if self.state.time < to
            && let Some(progress) = self.one_step(to, receive)?
        {
            return Ok(Some(progress));
        }
        if self.state.time < to {
            return Ok(None);
        }
        self.can_go_on()?;
        Ok(Some(Progress::Reached))
    }

    /// Starts the run, if that was not done, for an advance that is possible.
    fn check_advance(&mut self, to: f64) -> Outcome<()> {
        if !to.is_finite() || to < self.state.time {
            let text = format!("cannot advance from {} s to {to} s", self.state.time);
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        }
        self.check_samples(to)?;
        if !self.state.started {
            self.start(&Start::Targets)?;
        }
        Ok(())
    }

    fn one_step(&mut self, to: f64, receive: &mut Receive) -> Outcome<Option<Progress>> {
        if self.cancel.take() {
            return Ok(Some(Progress::Cancelled));
        }
        self.crawl.aims = self.cannot_stop();
        let result = self.step(to);
        self.crawl.aims = false;
        result?;
        self.hand_over(receive)?;
        self.stopped(receive)
    }

    /// The values of all symbols, by [`Simulator::symbol`], at a time within the
    /// last step. There are none if the time is outside of it, or if something
    /// happened at its end and the run began anew there.
    #[must_use]
    pub fn values_within(&self, time: f64) -> Option<Vec<f64>> {
        let history = &self.state.history;
        let (last, before) = (history.points.front()?, history.points.get(1)?);
        let is_within = last.time.to_bits() == self.state.time.to_bits()
            && history.genuine() > 1
            && (before.time..=last.time).contains(&time);
        is_within.then(|| self.interpolate(time))
    }

    /// Forgets what the model has written after the first `kept` messages, which
    /// belongs to a step that was undone with [`Simulator::restore`].
    pub fn forget_messages(&mut self, kept: usize) {
        self.written.truncate(kept);
    }

    /// Whether the model stopped the run. A pause counts only once.
    fn stopped(&mut self, receive: &mut Receive) -> Outcome<Option<Progress>> {
        self.check_fatal()?;
        if self.state.stop == Some(Stop::Pause) {
            self.state.stop = None;
            return Ok(Some(Progress::Paused));
        }
        // Only a start leaves this to do; steps do it themselves.
        if self.state.stop.is_some() {
            self.finish_if_asked()?;
            self.hand_over(receive)?;
        }
        Ok((self.state.end == End::Over).then_some(Progress::Finished))
    }

    /// Fails for good if the model ended the run with an error.
    fn check_fatal(&self) -> Outcome<()> {
        self.state.fatal.as_ref().map_or(Ok(()), |error| Err(vec![error.clone()]))
    }

    /// Makes one step that ends at `limit` or before. Returns the new time,
    /// which is the old one if the run is over; see
    /// [`Simulator::is_finished`]. A pause that the model asks for is reported by
    /// the next [`Simulator::advance`].
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::advance`].
    pub fn step(&mut self, limit: f64) -> Outcome<f64> {
        if !self.state.started {
            self.start(&Start::Targets)?;
        }
        poll(self.state.time)?;
        self.check_progress(limit)?;
        self.noted(Activity::Control, |run| run.whole_step(limit))
    }

    /// Makes a step, or goes back to where it began if it fails.
    fn whole_step(&mut self, limit: f64) -> Outcome<f64> {
        let clock = Stopwatch::start();
        self.tidy_past();
        let saved = self.state.clone();
        let place = self.companion_place();
        let steps = self.counts.steps;
        let marks: Vec<Mark> = self.delays.buffers.iter().map(Buffer::mark).collect();
        let (rows, changes) = (self.trace.times.len(), self.trace.changes.len());
        self.faults.clear();
        let written = self.written.len();
        let result =
            self.finish_if_asked().and_then(|()| self.advance_once(limit)).and_then(|time| {
                self.finish_point();
                self.finish_if_asked().map(|()| time)
            });
        let result = self.faults.check().and(result);
        if result.is_err() {
            self.state = saved;
            for (buffer, mark) in self.delays.buffers.iter_mut().zip(&marks) {
                buffer.rewind(mark);
            }
            self.trace.truncate(rows, changes);
            self.written.truncate(written);
            self.counts.steps = steps;
            // If this fails, the next attempt says so. The first error matters.
            let _ = self.companion_returns(place.as_ref());
        } else {
            self.note_peaks();
        }
        self.counts.elapsed += clock.elapsed();
        result
    }

    /// Lets someone take recorded results.
    fn hand_over(&mut self, receive: &mut Receive) -> Outcome<()> {
        let before = (self.trace.times.len(), self.trace.changes.len());
        let result = self.noted(Activity::Recording, |run| receive(&mut run.trace));
        if (self.trace.times.len(), self.trace.changes.len()) != before {
            // Numbers of rows in earlier snapshots mean nothing any more.
            self.recording = Arc::new(());
        }
        result
    }

    fn advance_once(&mut self, limit: f64) -> Outcome<f64> {
        self.take_samples();
        if self.state.disturbed {
            self.check_parameters()?;
            self.state.disturbed = false;
            if self.sampling != Sampling::Steps {
                self.record_before_event();
            }
            self.handle_event(None)?;
            self.check_now();
        }
        self.can_go_on()?;
        self.check_fatal()?;
        if self.state.end == End::Over {
            return Ok(self.state.time);
        }
        if !(limit.is_finite() && limit > self.state.time) {
            return Ok(self.state.time);
        }
        if limit - self.state.time <= NOTHING * limit.abs() && self.next_jump()? > limit {
            // An event fell on the limit except for rounding.
            self.state.time = limit;
            self.restart();
            self.record_samples()?;
            if self.sampling == Sampling::Steps {
                self.record_row();
            }
            return Ok(limit);
        }
        self.make_step(limit)
    }

    /// Error allowed for a symbol of the current plan.
    pub(crate) fn tolerance(&self, plan: &Plan, symbol: usize, value: f64) -> f64 {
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

    /// The shortest step that is tried before a run is given up.
    fn smallest_step(&self, limit: f64) -> f64 {
        let time = self.state.time.abs().max(1e-6 * (limit - self.state.begin));
        // For a limit such as 1e-310 s this would be zero, which no length is below.
        (16.0 * f64::EPSILON * time).max(f64::MIN_POSITIVE)
    }

    /// A length that surely changes the present time, which has its rounding.
    fn least_change(&self) -> f64 {
        4.0 * f64::EPSILON * self.state.time.abs()
    }

    /// Prepares the first step after a restart, which is not below `smallest`.
    fn first_step(&mut self, limit: f64, smallest: f64) -> f64 {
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
            let length = if fastest * length > 0.5 {
                (0.5 / fastest).max(smallest).min(length)
            } else {
                length
            };
            // The next stop can be so close that a part of the way is no time at all.
            length.max(self.least_change())
        });
        self.begin_with(length);
        length
    }

    /// Prepares a step of this length after a restart.
    fn begin_with(&mut self, length: f64) {
        // A point before the start, from the derivatives, allows an estimate of
        // the error of the first step.
        let plan = self.plan(self.current());
        let values = &self.state.values;
        let mut before = values.clone();
        for rate in &plan.rates {
            before[rate.symbol] -= length * values[rate.derivative];
        }
        let time = self.state.time - length;
        self.state.history.points.truncate(1);
        self.state.history.points.push_back(Past::new(time, before));
        self.state.history.made_up = true;
        self.first_slopes(length);
    }

    /// The next jump that is known beforehand, which no step may pass.
    fn next_jump(&mut self) -> Outcome<f64> {
        let shapes = self.delay_horizon().min(self.shape_horizon());
        let clocks = self.sample_horizon().min(self.timer_horizon()?);
        Ok(shapes.min(clocks).min(self.companion_horizon()?))
    }

    /// Says that no step leads on from a time.
    fn no_step(&self, start: f64, problem: &Diverged) -> Diagnostic {
        let text = if self.settings.fixed_step.is_some() {
            format!("the equations could not be solved with this step at {start} s")
        } else {
            format!("the simulation cannot continue at {start} s; its steps became too small")
        };
        let message = self.blame(Diagnostic::error("step-too-small", text), problem);
        let system = &self.plan(self.current()).system;
        if system.has_choice() && matches!(system.selection(), Selection::Projection) {
            return message.help(DEPENDENT);
        }
        message
    }

    fn make_step(&mut self, limit: f64) -> Outcome<f64> {
        let start = self.state.time;
        let fixed = self.settings.fixed_step.is_some();
        let smallest = self.smallest_step(limit);
        let mut length = match self.state.step {
            Some(length) => length,
            None => self.first_step(limit, smallest),
        };
        // Right after a jump, a value can settle faster than time has digits, as
        // at a tiny capacitance. The first step is then as short as it can be and
        // counts as it is: an implicit step ends where the value settles.
        let first = !fixed
            && smallest > f64::MIN_POSITIVE
            && self.state.history.made_up
            && self.state.order == 1;
        let least = smallest.min((1e-3 * (limit - start)).max(self.least_change()));
        let shortest_tried = if first { least } else { smallest };
        let stop = limit.min(self.next_jump()?);
        let bound = self.step_bound()?.max(2.0 * smallest);
        let (mut failures, mut cuts) = (0, 0);
        let near = self.settings.event_tolerance.min(1e-6 * (limit - self.state.begin));
        let mut hunt = self.hunt(near.max(smallest));
        loop {
            if !fixed {
                length = length.min(self.longest(limit));
            }
            length = length.min(bound);
            let wished = length;
            // Rounding of the times makes the step slightly longer or shorter.
            let shortest = first && length <= least;
            let varied = if fixed || shortest { None } else { self.vary_step(length, stop) };
            let end = varied.unwrap_or_else(|| end_of_step(start, stop, length, fixed));
            length = end - start;
            self.counts.attempts += 1;
            let attempt = self.attempt(end, 1e-4 * self.longest(limit));
            self.faults.check()?;
            let problem = match attempt {
                Ok(Attempt { values, refined, errors })
                    if fixed || errors.made <= 1.0 || shortest =>
                {
                    match self.overshoot(end, &values) {
                        None => {}
                        Some(Overshoot::Turn { delay, rate }) => {
                            self.state.crowded += 1;
                            if self.state.crowded > ROUNDS {
                                return Err(vec![self.stuck_delay(start)]);
                            }
                            self.turn(delay, rate)?;
                            return Ok(start);
                        }
                        Some(Overshoot::Part(part)) => {
                            cuts += 1;
                            // The part is exact only if delays change evenly.
                            length *= if cuts > 5 { 0.9 * part } else { part };
                            if length < smallest {
                                return Err(vec![self.stuck_delay(start)]);
                            }
                            continue;
                        }
                    }
                    let limited = fixed || end >= stop || length >= bound.min(self.longest(limit));
                    let culprit = self.step_culprit(limited, end, &values, errors.made);
                    if let Some(shorter) =
                        self.accept(end, (values, refined), fixed, 1e3 * smallest)?
                    {
                        length = shorter;
                        continue;
                    }
                    self.accept_slopes(end);
                    self.plan_next(length, (wished, bound.min(self.longest(limit))), errors, fixed);
                    let event = during(Activity::Events, || self.find_event(start, &mut hunt));
                    match event {
                        Ok(found) => return self.count_step(start, found, culprit),
                        Err(Sooner(end)) => length = end - start,
                    }
                    continue;
                }
                Ok(Attempt { values, errors, .. }) => {
                    failures += 1;
                    let worst = self.worst(end, &values);
                    length *= self.after_error(&errors, failures > 2);
                    if first {
                        length = length.max(least);
                    }
                    Diverged { unknowns: worst, equations: Vec::new() }
                }
                Err(diverged) => {
                    failures += 1;
                    self.state.growing = false;
                    self.state.hold = self.state.order + 1;
                    length *= 0.25;
                    if self.counts.shared.is_some() {
                        let plan = self.current();
                        self.counts.fail(plan, &diverged.unknowns, &diverged.equations);
                    }
                    diverged
                }
            };
            self.count_rejected(&problem);
            if !fixed && end - start <= near.max(smallest) && self.pass_jump(end)? {
                return Ok(self.state.time);
            }
            if fixed || length < shortest_tried {
                return Err(vec![self.no_step(start, &problem)]);
            }
        }
    }

    /// Finishes an accepted step and counts it.
    fn count_step(
        &mut self,
        start: f64,
        found: Option<Found>,
        culprit: Option<Culprit>,
    ) -> Outcome<f64> {
        self.counts.steps += 1;
        let events = self.counts.events;
        let end = self.finish_step(start, found)?;
        let ended = self.counts.events > events;
        if let Some(shared) = &mut self.counts.shared {
            shared.end_step(culprit, ended);
        }
        Ok(end)
    }

    /// Goes on after a time that no step can reach, if the reason is a jump
    /// that a quiet condition causes. Returns whether it was one.
    fn pass_jump(&mut self, end: f64) -> Outcome<bool> {
        let Some(quiet) = self.quiet.clone() else { return Ok(false) };
        let start = self.state.time;
        let before = self.run_base(&quiet, start, &self.state.values);
        let old = self.state.clone();
        let marks: Vec<Mark> = self.delays.buffers.iter().map(Buffer::mark).collect();
        let (rows, changes) = (self.trace.times.len(), self.trace.changes.len());
        self.record_past(start, end)?;
        for state in &self.plans[self.current()].0.states {
            let rate = old.values[state.derivative];
            self.state.values[state.symbol] += rate * (end - start);
        }
        self.state.time = end;
        self.state.crowded += 1;
        self.record_samples()?;
        self.record_before_event();
        let settled = self.handle_event(None).is_ok();
        let after = self.run_base(&quiet, end, &self.state.values);
        if !settled || same_held(&before, &after) {
            self.state = old;
            for (buffer, mark) in self.delays.buffers.iter_mut().zip(&marks) {
                buffer.rewind(mark);
            }
            self.trace.truncate(rows, changes);
            return Ok(false);
        }
        if self.state.crowded > ROUNDS {
            return Err(vec![self.undecided()]);
        }
        self.check_now();
        Ok(true)
    }

    /// Prepares another attempt after one with too large an error. Returns how
    /// much shorter it must be.
    fn after_error(&mut self, errors: &Errors, again: bool) -> f64 {
        let order = self.state.order;
        self.state.ceiling.reject();
        self.state.growing = false;
        self.state.hold = order + 1;
        if std::mem::take(&mut self.state.lowering.now) && order == 1 {
            self.state.lowering.regret = CALM;
        }
        if errors.states <= 1.0 {
            self.state.strain = if self.state.strain > 0 { 2 * CALM } else { CALM };
        }
        if again {
            self.state.order = 1;
            self.state.at_order = 0;
            return 0.25;
        }
        if errors.favour_lower(order) {
            self.state.order -= 1;
            self.state.at_order = 0;
        }
        let power = -1.0 / as_float(order + 1);
        (0.9 * (2.0 * errors.made + 1e-4).binary(BinaryOp::Power, power)).clamp(0.25, 0.9)
    }

    /// Solves the equations at a new time and estimates the error. `short` is a
    /// length of time that is short for the run.
    fn attempt(&mut self, end: f64, short: f64) -> Result<Attempt, Diverged> {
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
        let plan = Arc::clone(&self.plans[index].0);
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
        let delayed = !self.delays.buffers.is_empty();
        if delayed {
            plan.complete(&context, &mut values);
            self.fill_delays(end, &mut values);
        }
        let mut repeats = 0;
        loop {
            let factors = &mut self.plans[index].1;
            plan.solve(&context, &mut values, (coefficient, &offsets), weight, goal, factors)?;
            plan.complete(&context, &mut values);
            // Delays may depend on the solution.
            if !(delayed && self.fill_delays(end, &mut values)) {
                break;
            }
            repeats += 1;
            if repeats > REPEATS {
                return Err(Diverged::default());
            }
        }
        let better = formula.refined().filter(|_| self.state.strain > CALM);
        let refined = better.and_then(|better| {
            let offsets: Vec<f64> =
                plan.states.iter().map(|state| better.offset(history, state.symbol)).collect();
            let factors = &mut self.plans[index].1;
            let formulas = (coefficient, better.coefficient, &*offsets);
            plan.refine(&context, (&values, &history.points[0]), formulas, weight, factors)
        });
        let tolerance = |symbol: usize, value: f64| self.tolerance(&plan, symbol, value);
        let measure = Measure {
            history,
            time: end,
            values: &values,
            refined: refined.as_deref(),
            symbols: &plan.controlled,
            tolerance: &tolerance,
            short,
        };
        let errors =
            if trapezoidal { measure.trapezoidal() } else { measure.backward(self.state.order) };
        let refined = refined.filter(|_| !errors.astray);
        let errors = self.step_slopes(end, &values, &formula, trapezoidal, errors)?;
        Ok(Attempt { values, refined, errors })
    }

    /// The symbols that differ most from what was expected.
    pub(crate) fn worst(&self, end: f64, values: &[f64]) -> Vec<SymbolId> {
        let plan = self.plan(self.current());
        let count = self.state.order + 1;
        let (guess, _) = self.state.history.extrapolate(count, end);
        let ratios = plan.controlled.iter().map(|&(symbol, _)| {
            let change = values[symbol] - self.state.history.combine(&guess, symbol);
            change / self.tolerance(plan, symbol, values[symbol])
        });
        let system = &plan.system;
        largest(ratios).into_iter().map(|k| system.symbol_at(plan.controlled[k].0)).collect()
    }

    /// Takes over a solution, up to the first event in the step. Returns a
    /// length if the step must be repeated because the choice of states does
    /// not suit all of it.
    fn accept(
        &mut self,
        end: f64,
        (values, refined): (Vec<f64>, Option<Vec<f64>>),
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
        if projecting && let Err(error) = self.project(index) {
            if fixed || end - start <= smallest {
                return Err(error);
            }
            // A shorter step comes closer to the constraints on its own.
            self.state.values = before;
            self.state.time = start;
            return Ok(Some((end - start) / 4.0));
        }
        self.state.history.push(end, self.state.values.clone(), refined);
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
        self.count_turns(start, &before);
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
        let Context { parameters, host, .. } = context(&self.state, self.host.as_ref(), time);
        let point = Point { time, symbols: values, parameters, host };
        during(Activity::States, || system.reselect(&point))
    }

    /// The states cannot be moved onto the constraints between them.
    fn lost_constraints(&self, index: usize) -> Diagnostic {
        let system = &self.plan(index).system;
        let tied = self.plan(index).states.iter().take(3);
        let tied: Vec<String> = tied
            .map(|state| self.model.model().in_words(&system.name(system.symbol_at(state.symbol))))
            .collect();
        let text = format!(
            "the constraints between states such as {} cannot be met at {} s",
            tied.join(", "),
            self.state.time
        );
        Diagnostic::error("no-solution", text).help(DEPENDENT)
    }

    /// Moves the states onto the constraints between them.
    pub(crate) fn project(&mut self, index: usize) -> Outcome<()> {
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
            return Err(vec![self.lost_constraints(index)]);
        }
        self.settle(index)
    }

    /// Chooses order and length of the next step.
    fn plan_next(
        &mut self,
        length: f64,
        (wished, longest): (f64, f64),
        errors: Errors,
        fixed: bool,
    ) {
        let genuine = self.state.history.genuine();
        let most = self.max_order().min(genuine.saturating_sub(1)).max(1);
        self.state.at_order += 1;
        self.state.strain = self.state.strain.saturating_sub(1);
        let order = self.state.order;
        if fixed {
            self.state.order = (order + 1).min(most);
            self.state.step = self.settings.fixed_step;
            return;
        }
        let free = length >= 0.99 * wished && length < 0.5 * longest;
        if self.calm_down(length, free, errors.made) {
            return;
        }
        let [_, below, same, above] = errors.terms;
        let bdf = matches!(self.settings.method, Method::Bdf { .. });
        self.state.ceiling.accept(length, order);
        let most = self.state.ceiling.limit(most);
        let settled = self.state.at_order > order;
        let lower = bdf
            && (self.state.lowering.regret == 0 || order > 2)
            && (errors.favour_lower(order)
                || order > most
                || settled && order > 1 && below <= same.min(above));
        let regret = self.state.lowering.regret.saturating_sub(1);
        self.state.lowering = Lowering { now: lower, regret };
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
        let factor = (2.0 * error + 1e-4).binary(BinaryOp::Power, -1.0 / as_float(power));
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

    /// Whether anything in the present mode can cause an event within a step.
    fn can_have_events(&self) -> bool {
        let watching = !self.signals.quiet.is_empty() || !self.state.slews.is_empty();
        watching || !self.state.held.is_empty()
    }

    /// Handles the event `found` in the step just made, if any.
    fn finish_step(&mut self, start: f64, found: Option<Found>) -> Outcome<f64> {
        let end = self.state.time;
        let event = found.as_ref().map(|(time, _)| *time);
        if during(Activity::Events, || self.check_step(start, event))? {
            return Ok(self.state.time);
        }
        if let Some((time, values)) = found {
            // A step of a fixed length may have been shortened to end here.
            let length = self.settings.fixed_step.unwrap_or(end - start);
            let near = 10.0 * self.settings.event_tolerance.min(1e-3 * length);
            let least = (16.0 * f64::EPSILON * time.abs()).max(2.0 * self.coarseness(time));
            let close = time - start <= near.max(least);
            self.state.crowded = if close { self.state.crowded + 1 } else { 0 };
            if self.state.crowded <= 1 {
                self.state.crowded_since = start;
            }
            let stalled = time - start <= least;
            self.state.stalled = if stalled { self.state.stalled + 1 } else { 0 };
            if self.state.crowded > ROUNDS {
                return Err(vec![self.too_rapid(time)]);
            }
            self.record_past(start, time)?;
            self.state.time = time;
            self.state.values = values;
            self.tally_step(start);
            // The event can change them.
            self.note_peaks();
            self.begin_event()?;
            self.show(Glance::Before);
            self.record_samples()?;
            self.record_before_event();
            self.count_conditions();
            self.companion_accepts()?;
            self.handle_event(None)?;
            self.check_now();
            return Ok(self.state.time);
        }
        self.record_past(start, end)?;
        (self.state.crowded, self.state.stalled) = (0, 0);
        self.tally_step(start);
        self.record_samples()?;
        if self.sampling == Sampling::Steps {
            self.record_row();
        }
        let level = self.delay_break();
        let asked = self.companion_accepts()?;
        let due = self.timer_is_due();
        if asked || self.ramp_is_due(start) || due || level.is_some() {
            if self.sampling != Sampling::Steps {
                self.record_before_event();
            }
            let wished = self.state.step.filter(|_| asked && level.is_none());
            self.handle_event(level)?;
            // A companion can ask for an event after every step. If each began
            // with a small part of the rest, the run would never end.
            if let (Some(length), None) = (wished, self.state.step) {
                self.begin_with(length);
                self.state.step = Some(length);
            }
            self.check_now();
            return Ok(end);
        }
        self.refresh_rates()?;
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
            (end || !self.signals.quiet[k]) && self.signals.matters(k, &now, truth, mode, values)
        });
        let changed = changed || self.slew_is_due(time, values);
        let live = Context { fixed: &[], ..context(&self.state, self.host.as_ref(), time) };
        changed || !same_held(&live.run(&self.plan(self.current()).watch, values), &self.state.held)
    }

    /// Narrows down the time of an event between two times, the second of which
    /// is after it. Returns a time just after it with the values there.
    fn locate(
        &mut self,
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
        let tolerance = self.crossing_tolerance(right, &values, tolerance);
        let tolerance = tolerance.max(self.coarseness(right));
        // Companions announce most of their events, which are then exactly at
        // the end of a step, and their functions can take long.
        if self.companion.is_some() && right - left > tolerance {
            let before = right - tolerance;
            let there = self.look(before);
            if self.interrupts(before, &there, truth, false) {
                (right, values) = (before, there);
            } else {
                left = before;
            }
        }
        while right - left > tolerance || self.is_far(right, &values, truth) {
            let middle = f64::midpoint(left, right);
            if middle <= left || middle >= right {
                break;
            }
            let there = self.look(middle);
            if self.interrupts(middle, &there, truth, false) {
                (right, values) = (middle, there);
            } else {
                left = middle;
            }
        }
        (right, values)
    }

    /// How exactly the time of an event can be known. After several events with
    /// no measurable time between them, a state may have too few digits to show
    /// what has just happened, and only a later time makes a difference. Events
    /// that are merely close to each other keep their exact times.
    fn coarseness(&self, time: f64) -> f64 {
        let doubled = i32::try_from(self.state.stalled.saturating_sub(8)).unwrap_or(0);
        f64::EPSILON * time.abs() * 2_f64.powi(doubled)
    }

    /// The smallest tolerance that a crossing asks for its time.
    fn crossing_tolerance(&self, time: f64, values: &[f64], usual: f64) -> f64 {
        let own = self.signals.crossings.iter().filter_map(|place| place.time_tolerance);
        let own: Vec<ExprId> = own.collect();
        if own.is_empty() {
            return usual;
        }
        let list = self.evaluate_at(&own, time, values);
        list.into_iter().filter(|tolerance| *tolerance > 0.0).fold(usual, f64::min)
    }

    /// Whether a value that has just crossed zero is too large for the tolerance
    /// of its crossing.
    fn is_far(&self, time: f64, values: &[f64], truth: &[bool]) -> bool {
        let limited = self.signals.crossings.iter().filter_map(|place| {
            let limit = place.value_tolerance?;
            Some((place.above, [place.size, limit]))
        });
        let limited: Vec<(usize, [ExprId; 2])> = limited.collect();
        if limited.is_empty() {
            return false;
        }
        let mode = self.state.mode.as_ref().expect("the run has started").truth();
        let now = self.read_signals(time, values);
        let roots: Vec<ExprId> = limited.iter().flat_map(|(_, pair)| *pair).collect();
        let sizes = self.evaluate_at(&roots, time, values);
        limited.iter().zip(sizes.chunks(2)).any(|((above, _), pair)| {
            let crossed = [*above, above + 1]
                .into_iter()
                .any(|k| self.signals.matters(k, &now, truth, mode, values));
            crossed && pair[1] > 0.0 && pair[0] > pair[1]
        })
    }

    pub(crate) fn restart(&mut self) {
        self.state.history.restart(self.state.time, &self.state.values);
        self.restart_slopes();
        self.state.stretch.restart();
        self.state.ceiling.restart();
        self.state.order = 1;
        self.state.at_order = 0;
        self.state.hold = 0;
        self.state.growing = true;
        self.state.step = None;
    }

    /// A delay moves in a way that no step can follow.
    fn stuck_delay(&self, time: f64) -> Diagnostic {
        let mut message = Diagnostic::error(
            "invalid-delay",
            format!(
                "the simulation cannot continue at {time} s; a delay is too short or changes too fast"
            ),
        );
        for plan in &self.model.runtime().delays {
            message =
                message.at(&plan.origin, format!("`{}` is defined here", self.model.name(plan.of)));
        }
        message
    }
}

/// Where a step of about this length ends that must not pass `stop`. If the way
/// is not much longer, two equal steps are better than a tiny second one.
fn end_of_step(start: f64, stop: f64, length: f64, fixed: bool) -> f64 {
    let rest = stop - start;
    if length >= rest * (1.0 - 1e-9) {
        stop
    } else if !fixed && 2.0 * length > rest {
        start + rest / 2.0
    } else {
        start + length
    }
}

/// Solves for the unknowns of a plan with damping and, if necessary, by gradual
/// change. Returns whether it succeeded.
fn solve_carefully(
    plan: &Plan,
    model: &rustscape_ir::Model,
    runtime: &Runtime,
    context: &Context,
    values: &mut Vec<f64>,
) -> Outcome<bool> {
    let mut graph = plan.graph().clone();
    let columns: Vec<(usize, f64)> =
        plan.unknowns.iter().map(|id| (id.index(), plan.sizes[id.index()])).collect();
    let goals: Vec<Goal> =
        columns.iter().map(|(k, _)| Goal { value: values[*k], weight: 1e-9 }).collect();
    let bounds = vec![(f64::NEG_INFINITY, f64::INFINITY); columns.len()];
    let counts = (values.len(), context.parameters.len());
    let rows = plan.system.equations();
    let made = Constrained::new(&mut graph, rows, columns, &model.hosts, counts, &plan.conditions);
    let mut equations = made.map_err(|error| vec![error])?;
    equations.limits = Limits::new(&graph, runtime, &plan.limit_roots, counts, &plan.conditions);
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
    Err(Diagnostic::error(
        "invalid-value",
        format!("`{name}` must be a finite number, not {value}"),
    ))
}

fn check(settings: &Settings) -> Outcome<()> {
    let mut errors = Vec::new();
    let mut positive = |name: &str, value: Option<f64>| {
        if value.is_some_and(|value| !(value.is_finite() && value > 0.0)) {
            errors
                .push(Diagnostic::error("invalid-setting", format!("the {name} must be positive")));
        }
    };
    positive("relative tolerance", Some(settings.relative_tolerance));
    positive("absolute tolerance", Some(settings.absolute_tolerance));
    positive("event tolerance", Some(settings.event_tolerance));
    positive("fixed step", settings.fixed_step);
    positive("longest step", settings.max_step);
    if settings.micro_step_limit == 0 {
        errors.push(Diagnostic::error("invalid-setting", "the micro-step limit must be positive"));
    }
    if let Method::Bdf { max_order } = settings.method
        && !(1..=5).contains(&max_order)
    {
        errors.push(Diagnostic::error("invalid-setting", "the order must be from 1 to 5"));
    }
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
