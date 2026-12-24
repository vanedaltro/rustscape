//! Lets another program integrate the states of a model.
//!
//! The other program sees ordinary differential equations: it chooses a time
//! and values for the states, and gets the derivatives. Simultaneous equations
//! are solved here. Conditions keep their truth until the program asks for an
//! event, so between events everything changes smoothly.

use std::collections::BTreeSet;
use std::sync::Arc;

use rustscape_compile::{CompiledModel, EventPlan, Selection, SymbolKind, System};
use rustscape_ir::{Diagnostic, Trigger};

use super::crossings::Crossings;
use super::{Outcome, Settings, Simulator, Snapshot};
use crate::signals::Role;
use crate::start::Start;
use crate::trace::Sampling;

/// How many modes are analysed to find out which states a model has.
const MODES: usize = 128;

/// Times that differ by less, relative to their size, are the same. Other
/// solvers cannot make steps of a few rounding errors.
const SAME_TIME: f64 = 4e-15;

/// Which quantities another program integrates.
///
/// The number of states must not change during a run, although a model can have
/// fewer independent ones in some of its modes, as when a clutch locks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// A name for each state. If they are not `numbered`, it is the name of a
    /// variable, such as `mass.v`, or of a derivative.
    pub names: Vec<String>,
    /// Whether the states stand for other variables from time to time. They are
    /// then called `state(1)`, `state(2)` and so on.
    pub numbered: bool,
}

impl Layout {
    /// Finds the states of a model in all its modes.
    ///
    /// Where the modes are too many to look at each, all variables count that
    /// could be a state.
    ///
    /// # Errors
    ///
    /// Fails if the equations cannot be solved in any mode, or the model has
    /// operators that ordinary differential equations cannot express.
    pub fn new(model: &CompiledModel) -> Outcome<Self> {
        refuse_operators(model)?;
        let (found, complete) = model.modes(MODES);
        let mut names: Vec<String> = Vec::new();
        let (mut most, mut varies) = (0, false);
        let mut problem = None;
        let mut solved = false;
        for mode in &found {
            // Some of these modes never occur, so errors are not final.
            let system = match model.system(mode) {
                Ok(system) => system,
                Err(errors) => {
                    problem.get_or_insert(errors);
                    continue;
                }
            };
            solved = true;
            varies |= system.choice_varies();
            most = most.max(system.states().len());
            for state in system.states() {
                let name = system.name(state.symbol);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        if let (false, Some(errors)) = (solved, problem) {
            return Err(errors);
        }
        if !complete {
            for name in possible_states(model) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            most = names.len();
        }
        if varies || most < names.len() {
            let names = (1..=most).map(|k| format!("state({k})")).collect();
            return Ok(Self { names, numbered: true });
        }
        Ok(Self { names, numbered: false })
    }
}

/// Variables whose rate of change the equations contain.
fn possible_states(model: &CompiledModel) -> Vec<String> {
    let symbols = || (0..model.symbol_count()).map(|k| model.symbol_at(k));
    let key = |id| {
        let symbol = model.symbol_info(id);
        (symbol.variable, symbol.element, symbol.order)
    };
    let moving: BTreeSet<_> = symbols()
        .map(key)
        .filter_map(|(variable, element, order)| Some((variable, element, order.checked_sub(1)?)))
        .collect();
    let own = symbols().filter(|id| model.symbol_info(*id).kind == SymbolKind::Unknown);
    own.filter(|id| moving.contains(&key(*id))).map(|id| model.name(id)).collect()
}

/// Operators whose state is more than a few numbers.
fn refuse_operators(model: &CompiledModel) -> Outcome<()> {
    let runtime = model.runtime();
    let delays = runtime.delays.iter().map(|delay| ("a delay", delay.of, &delay.origin));
    let slews = runtime.slews.iter().map(|slew| ("a limited rate", slew.output, &slew.origin));
    let samplers = runtime.samplers.iter();
    let filters = samplers.map(|filter| ("a filter of samples", filter.output, &filter.origin));
    let help = "export the model for Co-Simulation, which includes the solver";
    let events = runtime.events.iter().filter(|event| needs_own_solver(event)).map(|event| {
        let text = "this event depends on the steps of a solver of its own";
        Diagnostic::error("not-exchangeable", text).at(&event.origin, "defined here").help(help)
    });
    let errors: Vec<Diagnostic> = delays
        .chain(slews)
        .chain(filters)
        .map(|(what, symbol, origin)| {
            let name = model.name(symbol);
            let text = format!(
                "`{name}` has {what}, which needs the past of a signal and not only its states"
            );
            Diagnostic::error("not-exchangeable", text).at(origin, "defined here").help(help)
        })
        .chain(events)
        .collect();
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}

/// Whether an event waits for or does what only programs in Verilog-A ask for.
fn needs_own_solver(event: &EventPlan) -> bool {
    fn waits<E>(trigger: &Trigger<E>) -> bool {
        match trigger {
            Trigger::Crosses(_) | Trigger::Timer(..) | Trigger::End | Trigger::Point => true,
            Trigger::Any(items) | Trigger::All(items) => items.iter().any(waits),
            Trigger::While(trigger, _) => waits(trigger),
            Trigger::Unless(yes, no) => waits(yes) || waits(no),
            Trigger::Start | Trigger::BecomesTrue(_) => false,
        }
    }
    waits(&event.trigger) || !event.messages.is_empty() || event.stop.is_some() || event.then
}

/// What a state stands for in the present system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    symbol: Option<usize>,
    derivative: Option<usize>,
    /// Whether the system integrates it. The others follow from those that are.
    independent: bool,
}

/// What an event changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EventOutcome {
    /// States have other values than before.
    pub values_changed: bool,
    /// States have other typical sizes, because they stand for other variables.
    pub sizes_changed: bool,
    /// The time of the next event that is known already.
    pub next: Option<f64>,
}

/// A model whose states another program integrates.
///
/// Call [`start`](Self::start) first. Then choose time, states and inputs and
/// ask for derivatives and [indicators](Self::indicators). Report each accepted
/// step with [`complete_step`](Self::complete_step). At events, that is if a
/// step asks for one, an indicator changes its sign, or a known time is
/// reached, call [`event`](Self::event) and read the states again.
pub struct Exchange {
    run: Simulator,
    layout: Layout,
    places: Vec<Place>,
    crossings: Crossings,
    states: Vec<f64>,
    /// Name, value and rate of change of each input.
    inputs: Vec<(String, f64, f64)>,
    /// Values at the last accepted point, from which each solution begins, so
    /// that it does not depend on points that were only tried.
    accepted: Vec<f64>,
    /// The next event that depends only on time, and a time right after it.
    next: (f64, f64),
    /// Whether time, states or inputs changed since the last solution.
    stale: bool,
}

/// The complete state at one moment.
#[derive(Debug, Clone)]
pub struct SavedExchange {
    run: Snapshot,
    places: Vec<Place>,
    states: Vec<f64>,
    inputs: Vec<(String, f64, f64)>,
    accepted: Vec<f64>,
    offsets: Vec<f64>,
    next: (f64, f64),
    stale: bool,
}

impl Exchange {
    /// Prepares a model with the states that [`Layout::new`] found for it.
    ///
    /// # Errors
    ///
    /// Fails if the settings make no sense or the model has operators that need
    /// the past.
    pub fn new(model: Arc<CompiledModel>, settings: Settings, layout: Layout) -> Outcome<Self> {
        refuse_operators(&model)?;
        let mut run = Simulator::new(model, settings)?;
        // Nobody reads the results, so as little as possible is recorded.
        run.columns.clear();
        run.sampling = Sampling::Every(f64::MAX);
        let crossings = Crossings::new(&run.model, &run.signals);
        let names = run.model.runtime().inputs.keys().cloned();
        let inputs = names.map(|name| {
            let value = run.input(&name).unwrap_or(0.0);
            (name, value, 0.0)
        });
        let inputs = inputs.collect();
        let nowhere = Place { symbol: None, derivative: None, independent: false };
        Ok(Self {
            places: vec![nowhere; layout.names.len()],
            states: vec![0.0; layout.names.len()],
            accepted: Vec::new(),
            next: (f64::INFINITY, f64::INFINITY),
            stale: false,
            run,
            layout,
            crossings,
            inputs,
        })
    }

    /// The run behind it, for parameters and what must be set before the start.
    pub fn run_mut(&mut self) -> &mut Simulator {
        self.stale |= self.run.state.started;
        &mut self.run
    }

    /// The run behind it. Its values are those of the last solution.
    #[must_use]
    pub fn run(&self) -> &Simulator {
        &self.run
    }

    /// Finds consistent values to begin with.
    ///
    /// # Errors
    ///
    /// Fails like [`Simulator::start`].
    pub fn start(&mut self) -> Outcome<()> {
        self.supply();
        self.run.start(&Start::Targets)?;
        self.adopt()
    }

    /// Chooses the time in seconds.
    pub fn set_time(&mut self, time: f64) {
        self.stale |= self.run.state.time.to_bits() != time.to_bits();
        self.run.state.time = time;
    }

    /// The states, in SI units.
    #[must_use]
    pub fn states(&self) -> &[f64] {
        &self.states
    }

    /// Chooses the values of the states.
    pub fn set_states(&mut self, values: &[f64]) {
        for (state, value) in self.states.iter_mut().zip(values) {
            self.stale |= state.to_bits() != value.to_bits();
            *state = *value;
        }
    }

    /// Changes an input, and how fast it changes if the model asks for that.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or a number is not finite.
    pub fn set_input(
        &mut self,
        name: &str,
        value: Option<f64>,
        rate: Option<f64>,
    ) -> Result<(), Diagnostic> {
        value.iter().chain(&rate).try_for_each(|number| super::finite(name, *number))?;
        let own = self.inputs.iter_mut().find(|(other, ..)| other == name);
        let Some((_, old, old_rate)) = own else {
            return Err(Diagnostic::error("unknown-name", format!("there is no input `{name}`")));
        };
        let new = (value.unwrap_or(*old), rate.unwrap_or(*old_rate));
        self.stale |= new != (*old, *old_rate);
        (*old, *old_rate) = new;
        if !self.run.state.started {
            self.supply();
        }
        Ok(())
    }

    /// Hands the inputs to the run. A change of them is no event.
    fn supply(&mut self) {
        let time = self.run.state.time;
        for (name, value, rate) in &self.inputs {
            if let Ok(given) = self.run.given_mut(name) {
                given.grow(*value, *rate, time);
            }
        }
    }

    /// Solves the equations for the chosen time, states and inputs.
    ///
    /// # Errors
    ///
    /// Fails if there is no solution. Another point can still be tried.
    pub fn solve(&mut self) -> Outcome<()> {
        if !self.stale {
            return Ok(());
        }
        self.supply();
        self.run.state.values.clone_from(&self.accepted);
        for (place, state) in self.places.iter().zip(&self.states) {
            if let (true, Some(symbol)) = (place.independent, place.symbol) {
                self.run.state.values[symbol] = *state;
            }
        }
        self.run.faults.clear();
        let index = self.run.current();
        let result = self.run.settle(index);
        self.run.faults.check().and(result)?;
        self.stale = false;
        Ok(())
    }

    /// The rate of change of each state for each second.
    ///
    /// # Errors
    ///
    /// Fails like [`solve`](Self::solve).
    pub fn derivatives(&mut self) -> Outcome<Vec<f64>> {
        self.solve()?;
        let values = &self.run.state.values;
        let rate = |place: &Place| place.derivative.map_or(0.0, |k| values[k]);
        Ok(self.places.iter().map(rate).collect())
    }

    /// The typical size of each state.
    #[must_use]
    pub fn sizes(&self) -> Vec<f64> {
        if !self.run.state.started {
            return vec![1.0; self.places.len()];
        }
        let plan = self.run.plan(self.run.current());
        self.places.iter().map(|place| place.symbol.map_or(1.0, |k| plan.sizes[k])).collect()
    }

    /// The value of a variable or derivative of the model by its position among
    /// the symbols.
    ///
    /// # Errors
    ///
    /// Fails like [`solve`](Self::solve).
    pub fn value(&mut self, symbol: usize) -> Outcome<f64> {
        self.solve()?;
        Ok(self.run.state.values.get(symbol).copied().unwrap_or(f64::NAN))
    }

    /// How many indicators there are.
    #[must_use]
    pub fn indicator_count(&self) -> usize {
        self.crossings.len()
    }

    /// Numbers of which one changes its sign where an event is necessary. They
    /// also change it at some moments where nothing happens.
    ///
    /// # Errors
    ///
    /// Fails like [`solve`](Self::solve).
    pub fn indicators(&mut self) -> Outcome<Vec<f64>> {
        self.solve()?;
        Ok(self.crossings.indicators(&self.run))
    }

    /// Accepts the present point as the end of a step. Returns whether an event
    /// is necessary here.
    ///
    /// # Errors
    ///
    /// Fails if the equations have no solution here or an assertion of the model
    /// is violated.
    pub fn complete_step(&mut self) -> Outcome<bool> {
        self.solve()?;
        let time = self.run.state.time;
        self.run.check_now();
        super::monitor::stop(self.run.state.failed.clone())?;
        self.accepted.clone_from(&self.run.state.values);
        let run = &mut self.run;
        let now = run.read_signals(time, &run.state.values);
        let due = run.interrupts(time, &run.state.values, &run.state.truth, true)
            || run.shape_horizon() <= time;
        // What became false can become true again later.
        for (k, now) in now.iter().enumerate().skip(run.signals.structural) {
            run.state.truth[k] &= *now || run.signals.roles[k] == Role::Watch;
        }
        Ok(due || self.better_choice()?.is_some())
    }

    /// Lets everything happen that is due at the present point, and finds
    /// consistent values after it.
    ///
    /// # Errors
    ///
    /// Fails if there are none, or an assertion of the model is violated. What
    /// was before the event is kept then.
    pub fn event(&mut self) -> Outcome<EventOutcome> {
        self.solve()?;
        let saved = (self.run.state.clone(), self.next);
        let before = (self.states.clone(), self.places.clone(), self.sizes());
        let result = self.pass_events();
        self.run.trace.truncate(0, 0);
        if let Err(errors) = result {
            (self.run.state, self.next) = saved;
            (self.states, self.places) = (before.0, before.1);
            return Err(errors);
        }
        let same = before.0.iter().zip(&self.states).all(|(a, b)| a.to_bits() == b.to_bits());
        let moved = before.1.iter().zip(&self.places).any(|(a, b)| a.symbol != b.symbol);
        Ok(EventOutcome {
            values_changed: !same || moved,
            sizes_changed: moved || before.2 != self.sizes(),
            next: self.next.0.is_finite().then_some(self.next.0),
        })
    }

    /// Passes all events that are due now. A condition such as `time > 1` is
    /// still false at the time that it names, so what depends on it happens a
    /// rounding error later. The other program need not know.
    fn pass_events(&mut self) -> Outcome<()> {
        let time = self.run.state.time;
        for _ in 0..=self.run.settings.micro_step_limit {
            let due = self.next.0 <= time + SAME_TIME * time.abs();
            if due {
                self.run.state.time = time.max(self.next.1);
            }
            self.pass_event()?;
            let shape = self.run.shape_horizon();
            let own = self.crossings.next_time(&self.run);
            self.next = if shape < own.0 { (shape, shape) } else { own };
            if self.next.0 > time + SAME_TIME * time.abs() {
                self.run.state.time = time;
                return Ok(());
            }
        }
        Err(vec![Diagnostic::error("never-settles", format!("events never end at {time} s"))])
    }

    fn pass_event(&mut self) -> Outcome<()> {
        let run = &mut self.run;
        run.faults.clear();
        run.check_parameters()?;
        run.state.disturbed = false;
        let result = run.handle_event(None);
        run.faults.check().and(result)?;
        run.check_now();
        super::monitor::stop(run.state.failed.clone())?;
        self.adopt()
    }

    /// Another choice of states that is clearly better here, if there is one
    /// that the other program can use.
    fn better_choice(&self) -> Outcome<Option<Arc<System>>> {
        let run = &self.run;
        let system = Arc::clone(&run.plan(run.current()).system);
        if !system.has_choice() {
            return Ok(None);
        }
        let better = run.reselect(&system, run.state.time, &run.state.values)?;
        Ok(better.filter(|other| {
            // Moving back onto constraints is not for others to do. The present
            // choice still works, except exactly at a singular point.
            matches!(other.selection(), Selection::Dummies(_)) && self.fits(other)
        }))
    }

    /// Whether the states of a system are among those that were announced.
    fn fits(&self, system: &System) -> bool {
        let states = system.states();
        if self.layout.numbered {
            return states.len() <= self.places.len();
        }
        states.iter().all(|state| self.layout.names.contains(&system.name(state.symbol)))
    }

    /// Finds out what the states are after a start or an event.
    fn adopt(&mut self) -> Outcome<()> {
        if let Some(better) = self.better_choice()? {
            let values = self.run.state.values.clone();
            let index = self.run.use_system(&better)?;
            self.run.state.values = values;
            let live = crate::plan::Context { fixed: &[], ..self.run.context() };
            self.run.state.held = live.run(&self.run.plan(index).watch, &self.run.state.values);
        }
        let system = Arc::clone(&self.run.plan(self.run.current()).system);
        if !self.fits(&system) {
            let time = self.run.state.time;
            let text = format!(
                "at {time} s the model needs other states than it had when it was exported"
            );
            return Err(vec![
                Diagnostic::error("not-exchangeable", text)
                    .help("export the model for Co-Simulation, which includes the solver"),
            ]);
        }
        self.places = self.arrange(&system);
        let values = &self.run.state.values;
        self.states =
            self.places.iter().map(|place| place.symbol.map_or(0.0, |k| values[k])).collect();
        self.accepted.clone_from(values);
        self.crossings.settle(&self.run);
        self.stale = false;
        Ok(())
    }

    fn arrange(&self, system: &System) -> Vec<Place> {
        let place = |state: &rustscape_compile::State| Place {
            symbol: Some(state.symbol.index()),
            derivative: Some(state.derivative.index()),
            independent: true,
        };
        let nowhere = Place { symbol: None, derivative: None, independent: false };
        let states = system.states();
        if self.layout.numbered {
            let mut places: Vec<Place> = states.iter().map(place).collect();
            places.resize(self.places.len(), nowhere);
            return places;
        }
        let named = |name: &String| {
            if let Some(state) = states.iter().find(|state| system.name(state.symbol) == *name) {
                return place(state);
            }
            // In this mode it follows from other states.
            let symbol = (0..system.symbol_count())
                .map(|k| system.symbol_at(k))
                .find(|id| system.name(*id) == *name);
            Place {
                symbol: symbol.map(rustscape_compile::SymbolId::index),
                derivative: symbol
                    .and_then(|id| system.derivative(id))
                    .map(rustscape_compile::SymbolId::index),
                independent: false,
            }
        };
        self.layout.names.iter().map(named).collect()
    }

    /// Saves everything that changes during a run.
    #[must_use]
    pub fn save(&self) -> SavedExchange {
        SavedExchange {
            run: self.run.snapshot(),
            places: self.places.clone(),
            states: self.states.clone(),
            inputs: self.inputs.clone(),
            accepted: self.accepted.clone(),
            offsets: self.crossings.offsets.clone(),
            next: self.next,
            stale: self.stale,
        }
    }

    /// Returns to a saved state, also one of another exchange of the same
    /// compiled model and layout.
    ///
    /// # Errors
    ///
    /// Fails if it belongs to another model.
    pub fn restore(&mut self, saved: &SavedExchange) -> Outcome<()> {
        self.run.restore(&saved.run)?;
        self.places.clone_from(&saved.places);
        self.states.clone_from(&saved.states);
        self.inputs.clone_from(&saved.inputs);
        self.accepted.clone_from(&saved.accepted);
        self.next = saved.next;
        self.stale = saved.stale;
        self.crossings.offsets.clone_from(&saved.offsets);
        Ok(())
    }
}
