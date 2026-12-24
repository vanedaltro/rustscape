//! Follows one instance of a unit through a run.
//!
//! The solver looks at a unit through functions, which must give the same
//! results for the same arguments. A unit, however, has a state that moves on.
//! Two terms bring this together:
//!
//! - An [`Epoch`] is the time from one event to the next, or from one
//!   communication point to the next. Its number stands for everything in the
//!   unit that no argument shows.
//! - A [`Condition`] is what the instance itself has reached. Whatever cannot
//!   be undone, such as an event, leads to a new one. Before this happens, the
//!   state of the instance is saved, because the solver may return.
//!
//! A unit that cannot save its state only moves on. A run needs to return only
//! if something fails after an event, or if somebody asks for it. This is then
//! an error, never a wrong result.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use rustscape_ir::Diagnostic;

use super::document::Change;
use super::driver::{Point, Reply, Request, Values, Worker};
use super::native::Trouble;
use super::plan::{Plan, Port};
use super::text::{Function, state_name};
use super::{Imported, Kind};

type Outcome<T> = Result<T, Diagnostic>;

/// How often a unit is initialized again because its inputs were not known at
/// first.
const MOST_STARTS: u32 = 12;

/// Differences between inputs of the last initialization and now, relative to
/// their size, that do not matter, and that are accepted after many attempts.
const SAME_INPUT: f64 = 1e-9;
const NEAR_INPUT: f64 = 1e-5;

/// Numbers that are kept to avoid calculating them again.
const MOST_NUMBERS: usize = 32 << 20;

/// An instance in this or another process. Runs that began with the same
/// snapshot share it.
struct Cell {
    state: Mutex<CellState>,
}

struct CellState {
    worker: Box<dyn Worker>,
    /// The number of the condition that it is in.
    present: u64,
    /// This condition, if anyone still needs it.
    holder: Weak<Condition>,
    /// How many conditions there were. The runs that share the cell must not use
    /// a number twice.
    count: u64,
    /// Whether nothing happened yet that cannot be undone.
    untouched: bool,
    /// Saved states that nobody needs any more.
    unused: Vec<u64>,
}

impl Cell {
    fn lock(&self) -> MutexGuard<'_, CellState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How to begin.
#[derive(Debug, Clone)]
struct Start {
    time: f64,
    values: Values,
}

/// What an instance has reached.
struct Condition {
    number: u64,
    cell: Arc<Cell>,
    /// The state of the instance, if it was saved.
    saved: Mutex<Option<u64>>,
    /// How to get there again without a saved state.
    start: Option<Start>,
}

impl Condition {
    fn saved(&self) -> MutexGuard<'_, Option<u64>> {
        self.saved.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Saves the state of an instance that is in this condition.
fn save(cell: &mut CellState, condition: &Condition) -> Result<(), Trouble> {
    let mut saved = condition.saved();
    if saved.is_none() {
        *saved = Some(cell.worker.ask(&Request::Save)?.saved);
    }
    Ok(())
}

impl Drop for Condition {
    fn drop(&mut self) {
        if let Some(saved) = self.saved().take() {
            self.cell.lock().unused.push(saved);
        }
    }
}

/// What does not change between two events.
#[derive(Debug, Clone, Default)]
struct Epoch {
    time: f64,
    /// The beginning of the run.
    begin: f64,
    /// The states at the beginning in SI units.
    states: Vec<f64>,
    /// Outputs that change only at events, in SI units.
    held: Vec<f64>,
    /// When the next event happens that the unit announced.
    next: f64,
    /// The inputs and parameters that the instance got last, in its own units.
    inputs: Vec<f64>,
    parameters: Vec<f64>,
    /// How often the unit was initialized, if nothing happened since.
    starts: Option<u32>,
    /// Which event indicators were positive at the beginning.
    signs: Vec<bool>,
    /// How many steps of Co-Simulation were made, a whole number. A `u32` would
    /// be full after 72 minutes with steps of 1 us.
    steps: f64,
    /// Whether a step was made and the inputs at its end are not set yet.
    stepped: bool,
}

/// An epoch and what the instance has reached in it.
#[derive(Clone)]
struct Held {
    epoch: Arc<Epoch>,
    condition: Arc<Condition>,
    /// The arguments that led to it.
    cause: Arc<[f64]>,
    /// The end of the last completed step.
    completed: f64,
    /// Whether the unit asked for an event after a step.
    asked: bool,
    /// Whether the unit wants to end the run.
    terminate: bool,
}

/// Where a runner is. Epochs that the solver may still ask for are in it.
#[derive(Clone, Default)]
pub struct Mark {
    epochs: BTreeMap<u64, Held>,
}

/// Results for points that were asked for.
#[derive(Default)]
struct Known {
    /// Where the results for some arguments of a function are.
    places: HashMap<u128, u64>,
    /// The results, with the arguments that lead to them.
    results: VecDeque<(Vec<u128>, Arc<Reply>)>,
    first: u64,
}

/// One instance of a unit in one run.
pub struct Runner {
    unit: Arc<Imported>,
    /// Its place in the model, for messages.
    name: String,
    now: Mark,
    epochs: u64,
    known: Known,
    /// Fills in what a function does not depend on.
    last: Point,
}

fn number<const SEED: u64>(epoch: u64, condition: u64, group: usize, values: &[f64]) -> u64 {
    let mut hasher = DefaultHasher::new();
    (SEED, epoch, condition, group).hash(&mut hasher);
    for value in values {
        value.to_bits().hash(&mut hasher);
    }
    hasher.finish()
}

/// Identifies arguments. Two different ones never meet in practice.
fn key(epoch: u64, condition: u64, group: usize, values: &[f64]) -> u128 {
    let one = number::<1>(epoch, condition, group, values);
    let two = number::<2>(epoch, condition, group, values);
    u128::from(one) << 64 | u128::from(two)
}

/// Whether two values are the same but for rounding.
fn same(a: f64, b: f64) -> bool {
    let size = a.abs().max(b.abs());
    a == b || size.is_finite() && (a - b).abs() <= 8.0 * f64::EPSILON * size
}

/// The largest difference relative to the size of the values.
fn difference<'a>(ports: impl IntoIterator<Item = &'a Port>, old: &[f64], new: &[f64]) -> f64 {
    let each = ports.into_iter().zip(old.iter().zip(new));
    each.map(|(port, (old, new))| {
        let scale = port.scale / port.unit.factor.abs().max(f64::MIN_POSITIVE);
        (old - new).abs() / scale.max(old.abs()).max(new.abs())
    })
    .fold(0.0, f64::max)
}

/// The arguments of `due#` and `event#` in the units of the unit, except for
/// the states, which are in SI units.
struct Given {
    time: f64,
    states: Vec<f64>,
    inputs: Vec<f64>,
    parameters: Vec<f64>,
}

impl Runner {
    pub fn new(unit: Arc<Imported>, name: String) -> Self {
        Self {
            unit,
            name,
            now: Mark::default(),
            epochs: 0,
            known: Known::default(),
            last: Point::default(),
        }
    }

    fn plan(&self) -> &Plan {
        &self.unit.plan
    }

    /// A message that names the unit, its place in the model and its file.
    fn fail(&self, code: &'static str, time: f64, text: &str) -> Diagnostic {
        let place = if self.name.is_empty() { String::new() } else { format!(" `{}`", self.name) };
        let file = self.unit.path.display();
        Diagnostic::error(code, format!("the unit{place} of `{file}` failed at {time} s: {text}"))
    }

    fn trouble(&self, time: f64, trouble: &Trouble) -> Diagnostic {
        let (Trouble::Discard(text) | Trouble::Broken(text)) = trouble;
        self.fail("unit-failed", time, text)
    }

    // --- Going back

    pub fn begin(&mut self) {
        self.now = Mark::default();
        self.known = Known::default();
    }

    pub fn mark(&self) -> Mark {
        self.now.clone()
    }

    /// Finds whether the instance can return, which would otherwise be seen
    /// only in the middle of the next step.
    pub fn can_rewind(&self, mark: &Mark) -> Outcome<()> {
        if let Some((_, held)) = mark.epochs.last_key_value() {
            let condition = &held.condition;
            let cell = condition.cell.lock();
            let there = cell.present == condition.number;
            let fresh = condition.start.is_some() && cell.untouched;
            drop(cell);
            if !there && !fresh && condition.saved().is_none() {
                return Err(self.cannot_return(held.epoch.time));
            }
        }
        Ok(())
    }

    pub fn rewind(&mut self, mark: &Mark) {
        self.now = mark.clone();
        self.epochs = self.epochs.max(mark.epochs.keys().last().copied().unwrap_or(0));
        // Another runner may have used the same numbers for something else.
        self.known = Known::default();
    }

    fn cannot_return(&self, time: f64) -> Diagnostic {
        let text = if self.plan().interface.can_save {
            "it cannot return to an earlier time, because the earlier run ended"
        } else {
            "it cannot return to an earlier time, because it cannot save its state"
        };
        self.fail("unit-cannot-return", time, text)
    }

    /// Brings the instance to a condition. Returns the one that it leaves, which
    /// must be dropped only after the cell is free, because it needs the cell
    /// if nobody else has it.
    fn bring(
        &self,
        cell: &mut CellState,
        condition: &Arc<Condition>,
        time: f64,
    ) -> Outcome<Option<Arc<Condition>>> {
        let failed = |trouble| self.trouble(time, &trouble);
        let unused = std::mem::take(&mut cell.unused);
        if !unused.is_empty() {
            cell.worker.ask(&Request::Free(unused)).map_err(failed)?;
        }
        if cell.present == condition.number {
            return Ok(None);
        }
        // Another run may be there.
        let left = cell.holder.upgrade();
        if let Some(left) = &left
            && self.plan().interface.can_save
        {
            save(cell, left).map_err(failed)?;
        }
        let request = match (*condition.saved(), &condition.start) {
            (Some(saved), _) => Request::Load(saved),
            (None, Some(start)) if cell.untouched => self.start_request(start),
            _ => return Err(self.cannot_return(time)),
        };
        cell.worker.ask(&request).map_err(failed)?;
        cell.present = condition.number;
        cell.holder = Arc::downgrade(condition);
        Ok(left)
    }

    /// Asks for something that changes nothing for good.
    fn ask(
        &self,
        condition: &Arc<Condition>,
        time: f64,
        request: &Request,
    ) -> Outcome<Result<Reply, Trouble>> {
        let _left;
        let mut cell = condition.cell.lock();
        _left = self.bring(&mut cell, condition, time)?;
        match cell.worker.ask(request) {
            Err(trouble @ Trouble::Broken(_)) => Err(self.trouble(time, &trouble)),
            other => Ok(other),
        }
    }

    /// Asks for something that cannot be undone. Returns the new condition.
    fn act(
        &mut self,
        condition: &Arc<Condition>,
        time: f64,
        request: &Request,
    ) -> Outcome<(Reply, Arc<Condition>)> {
        let _left;
        let mut cell = condition.cell.lock();
        _left = self.bring(&mut cell, condition, time)?;
        cell.count += 1;
        let number = cell.count;
        if self.plan().interface.can_save {
            save(&mut cell, condition).map_err(|trouble| self.trouble(time, &trouble))?;
        }
        cell.untouched = false;
        // If it fails, nobody knows what it has reached.
        cell.present = u64::MAX;
        let reply = cell.worker.ask(request).map_err(|trouble| self.trouble(time, &trouble))?;
        cell.present = number;
        let own = Arc::clone(&condition.cell);
        let made = Condition { number, cell: own, saved: Mutex::default(), start: None };
        let made = Arc::new(made);
        cell.holder = Arc::downgrade(&made);
        Ok((reply, made))
    }

    // --- The beginning

    fn start_request(&self, start: &Start) -> Request {
        Request::Start {
            time: start.time,
            stop: None,
            tolerance: self.unit.tolerance,
            values: start.values.clone(),
        }
    }

    /// Makes an instance and its first epoch.
    fn start(
        &mut self,
        start: Start,
        starts: u32,
        old: Option<&Arc<Cell>>,
    ) -> Outcome<(Held, u64)> {
        let time = start.time;
        let request = self.start_request(&start);
        // An instance that has done nothing yet can make room for the new one.
        let old = old.filter(|cell| cell.lock().untouched).map(Arc::clone);
        let cell = if let Some(cell) = old {
            cell
        } else {
            let worker = self.unit.worker(&self.name);
            let worker = worker.map_err(|trouble| self.trouble(time, &trouble))?;
            let state = CellState {
                worker,
                present: 0,
                holder: Weak::new(),
                count: 0,
                untouched: true,
                unused: Vec::new(),
            };
            Arc::new(Cell { state: Mutex::new(state) })
        };
        let mut state = cell.lock();
        state.count += 1;
        let number = state.count;
        state.present = u64::MAX;
        let reply = state.worker.ask(&request).map_err(|trouble| self.trouble(time, &trouble))?;
        state.present = number;
        drop(state);
        let Start { values, .. } = start.clone();
        let condition = Condition { number, cell, saved: Mutex::default(), start: Some(start) };
        let condition = Arc::new(condition);
        condition.cell.lock().holder = Arc::downgrade(&condition);
        let states = self.plan().states.iter().zip(&reply.states);
        let epoch = Epoch {
            time,
            begin: time,
            states: states.map(|(port, own)| port.unit.to_si(*own)).collect(),
            inputs: values.inputs,
            parameters: values.parameters,
            starts: Some(starts),
            ..Epoch::default()
        };
        self.enter(epoch, condition, &reply, reply.states.clone())
    }

    /// Completes an epoch and gives it a number.
    fn enter(
        &mut self,
        mut epoch: Epoch,
        condition: Arc<Condition>,
        reply: &Reply,
        states: Vec<f64>,
    ) -> Outcome<(Held, u64)> {
        let unit = Arc::clone(&self.unit);
        let plan = &unit.plan;
        let held = plan.outputs.iter().filter_map(|output| match output.source {
            super::plan::Source::Held(k) => Some(output.port.unit.to_si(*reply.held.get(k)?)),
            _ => None,
        });
        epoch.held = held.collect();
        epoch.next = reply.next.unwrap_or(f64::INFINITY);
        self.epochs += 1;
        let number = self.epochs;
        if plan.indicators > 0 {
            let inputs = epoch.inputs[..plan.continuous_inputs].to_vec();
            let point = Point { time: epoch.time, states, inputs };
            let reply = self.evaluate(number, &condition, point)?;
            epoch.signs = reply.indicators.iter().map(|value| *value > 0.0).collect();
        }
        let held = Held {
            completed: epoch.time,
            epoch: Arc::new(epoch),
            condition,
            cause: Arc::default(),
            asked: false,
            terminate: reply.terminate,
        };
        Ok((held, number))
    }

    // --- Values at a point

    /// Finds derivatives, indicators and outputs, or remembers them.
    fn evaluate(
        &mut self,
        epoch: u64,
        condition: &Arc<Condition>,
        point: Point,
    ) -> Outcome<Arc<Reply>> {
        let reply = self.ask(condition, point.time, &Request::Evaluate(point.clone()))?;
        // Without a result, the solver tries a shorter step.
        let reply = Arc::new(reply.unwrap_or_else(|_| self.nothing()));
        let mut values = Vec::new();
        let keys: Vec<u128> = self
            .unit
            .groups
            .iter()
            .enumerate()
            .map(|(k, group)| {
                values.clear();
                values.push(point.time);
                values.extend(group.states.iter().map(|k| point.states[*k]));
                values.extend(group.inputs.iter().map(|k| point.inputs[*k]));
                key(epoch, condition.number, k, &values)
            })
            .collect();
        self.last = point;
        let known = &mut self.known;
        let place = known.first + known.results.len() as u64;
        for key in &keys {
            known.places.insert(*key, place);
        }
        let size = 8
            + 2 * keys.len()
            + reply.derivatives.len()
            + reply.outputs.len()
            + reply.indicators.len();
        known.results.push_back((keys, Arc::clone(&reply)));
        let plan = &self.unit.plan;
        let wanted = 4 * (plan.states.len() + plan.continuous_inputs) + 16;
        if known.results.len() > wanted.min(MOST_NUMBERS / size).max(4) {
            if let Some((keys, _)) = known.results.pop_front() {
                for key in keys {
                    if known.places.get(&key) == Some(&known.first) {
                        known.places.remove(&key);
                    }
                }
            }
            known.first += 1;
        }
        Ok(reply)
    }

    /// A derivative or output from the values that it depends on.
    fn smooth(&mut self, function: Function, arguments: &[f64]) -> Outcome<f64> {
        let unit = Arc::clone(&self.unit);
        let plan = &unit.plan;
        let (group, port) = match function {
            Function::Slope(k) => (unit.slopes[k], &plan.states[k]),
            Function::Smooth(k) => (unit.smooths[k].0, &plan.outputs[unit.smooths[k].1].port),
            _ => return Ok(f64::NAN),
        };
        let dependence = &unit.groups[group];
        let [epoch, time, rest @ ..] = arguments else { return Ok(f64::NAN) };
        let time = time * plan.time_scale;
        let Some((number, held)) = self.epoch(*epoch) else { return Ok(f64::NAN) };
        let (states, inputs) = rest.split_at(dependence.states.len().min(rest.len()));
        let mut values = vec![time];
        let own = |port: &Port, value: &f64| port.unit.of_si(value * port.scale);
        values.extend(dependence.states.iter().zip(states).map(|(k, v)| own(&plan.states[*k], v)));
        values.extend(dependence.inputs.iter().zip(inputs).map(|(k, v)| own(&plan.inputs[*k], v)));
        let reply = self.look(number, &held, group, &values)?;
        Ok(match function {
            Function::Slope(k) => reply.derivatives[k] * port.unit.factor,
            Function::Smooth(k) => port.unit.to_si(reply.outputs[k]),
            _ => f64::NAN,
        })
    }

    /// The results for the time and the values of a group, as remembered or
    /// calculated now.
    fn look(
        &mut self,
        number: u64,
        held: &Held,
        group: usize,
        values: &[f64],
    ) -> Outcome<Arc<Reply>> {
        let unit = Arc::clone(&self.unit);
        let (plan, dependence) = (&unit.plan, &unit.groups[group]);
        if values.iter().any(|value| !value.is_finite()) {
            return Ok(Arc::new(self.nothing()));
        }
        let place = self.known.places.get(&key(number, held.condition.number, group, values));
        let known = place.and_then(|place| {
            let index = usize::try_from(place - self.known.first).ok()?;
            self.known.results.get(index).map(|(_, reply)| Arc::clone(reply))
        });
        if let Some(reply) = known {
            return Ok(reply);
        }
        let mut point = std::mem::take(&mut self.last);
        if point.states.len() != plan.states.len() || point.inputs.len() != plan.continuous_inputs {
            let states = plan.states.iter().zip(&held.epoch.states);
            point.states = states.map(|(port, own)| port.unit.of_si(*own)).collect();
            point.inputs = held.epoch.inputs[..plan.continuous_inputs].to_vec();
        }
        point.time = values[0];
        let (states, inputs) = values[1..].split_at(dependence.states.len());
        dependence.states.iter().zip(states).for_each(|(k, own)| point.states[*k] = *own);
        dependence.inputs.iter().zip(inputs).for_each(|(k, own)| point.inputs[*k] = *own);
        self.evaluate(number, &held.condition, point)
    }

    /// Results where the unit gives none.
    fn nothing(&self) -> Reply {
        let nothing = |count| vec![f64::NAN; count];
        let plan = self.plan();
        Reply {
            derivatives: nothing(plan.states.len()),
            indicators: nothing(plan.indicators),
            outputs: nothing(self.unit.smooths.len()),
            ..Reply::default()
        }
    }

    /// An epoch by its number.
    fn epoch(&self, number: f64) -> Option<(u64, Held)> {
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "it is a small count"
        )]
        let number = number as u64;
        self.now.epochs.get(&number).map(|held| (number, held.clone()))
    }

    // --- Events

    fn given(&self, arguments: &[f64]) -> Option<Given> {
        let plan = self.plan();
        let (time, rest) = arguments.split_first()?;
        let (states, rest) = rest.split_at_checked(plan.states.len())?;
        let (inputs, parameters) = rest.split_at_checked(plan.inputs.len())?;
        let states = plan.states.iter().zip(states);
        Some(Given {
            time: time * plan.time_scale,
            states: states.map(|(port, own)| own * port.scale).collect(),
            inputs: converted(&plan.inputs, inputs),
            parameters: converted(&plan.parameters, parameters),
        })
    }

    /// The slots of parameters that changed.
    fn changed(&self, epoch: &Epoch, given: &Given) -> Vec<usize> {
        let mut place = 0;
        let mut list = Vec::new();
        for (k, slot) in self.plan().parameter_slots.iter().enumerate() {
            let range = place..place + slot.count;
            place = range.end;
            let mut pairs = epoch.parameters[range.clone()].iter().zip(&given.parameters[range]);
            if pairs.any(|(old, new)| !same(*old, *new)) {
                list.push(k);
            }
        }
        list
    }

    /// The parameters that changed, which must be allowed to.
    fn tuned(&self, epoch: &Epoch, given: &Given) -> Outcome<Vec<usize>> {
        let changed = self.changed(epoch, given);
        let mut place = 0;
        for (k, slot) in self.plan().parameter_slots.iter().enumerate() {
            let port = &self.plan().parameters[place];
            place += slot.count;
            if port.change != Change::Tunable && changed.contains(&k) {
                let name = &port.name;
                let text = format!("its parameter `{name}` cannot change during a run");
                return Err(self.fail("unit-failed", given.time, &text));
            }
        }
        Ok(changed)
    }

    /// Whether the unit was initialized with other inputs than it has now, and
    /// everything else is as it was then.
    fn must_start_again(&self, epoch: &Epoch, given: &Given) -> Outcome<bool> {
        let Some(starts) = epoch.starts.filter(|_| same(given.time, epoch.time)) else {
            return Ok(false);
        };
        let kept = |((old, new), port): ((&f64, &f64), &Port)| {
            (old - new).abs() <= 1e-9 * port.scale.max(old.abs())
        };
        let mut states = epoch.states.iter().zip(&given.states).zip(&self.plan().states);
        let own = difference(&self.plan().inputs, &epoch.inputs, &given.inputs);
        if own <= SAME_INPUT || !states.all(kept) {
            return Ok(false);
        }
        if starts < MOST_STARTS {
            return Ok(true);
        }
        if own <= NEAR_INPUT {
            return Ok(false);
        }
        let text = format!(
            "its inputs at the start depend on its outputs, and {MOST_STARTS} attempts to find \
             values that fit together did not succeed"
        );
        Err(self.fail("unit-failed", given.time, &text))
    }

    /// The time of a communication point.
    fn point(&self, epoch: &Epoch, steps: f64) -> f64 {
        epoch.begin + steps * self.plan().step
    }

    fn due(&mut self, arguments: &[f64]) -> Outcome<bool> {
        let [epoch, rest @ ..] = arguments else { return Ok(false) };
        let (Some((number, held)), Some(given)) = (self.epoch(*epoch), self.given(rest)) else {
            return Ok(false);
        };
        let epoch = &held.epoch;
        let finite = given.states.iter().chain(&given.inputs).all(|value| value.is_finite());
        if !finite || held.terminate {
            return Ok(false);
        }
        if self.must_start_again(epoch, &given)? {
            return Ok(true);
        }
        let tuned = !self.tuned(epoch, &given)?.is_empty();
        let reached = |time: f64| given.time >= time || same(given.time, time);
        if self.plan().kind == Kind::CoSimulation {
            let differs =
                tuned || epoch.inputs.iter().zip(&given.inputs).any(|(a, b)| !same(*a, *b));
            return Ok(reached(self.point(epoch, epoch.steps + 1.0))
                || epoch.stepped && differs && same(given.time, epoch.time));
        }
        let smooth = self.plan().continuous_inputs;
        let mut discrete = epoch.inputs[smooth..].iter().zip(&given.inputs[smooth..]);
        if tuned || held.asked || reached(epoch.next) || discrete.any(|(a, b)| !same(*a, *b)) {
            return Ok(true);
        }
        if epoch.signs.is_empty() {
            return Ok(false);
        }
        let point = self.unit_point(&given);
        let mut values = vec![point.time];
        values.extend(point.states.iter().chain(&point.inputs));
        // The first group has everything.
        let reply = self.look(number, &held, 0, &values)?;
        let mut pairs = reply.indicators.iter().zip(&epoch.signs);
        Ok(pairs.any(|(value, sign)| !value.is_nan() && (*value > 0.0) != *sign))
    }

    fn unit_point(&self, given: &Given) -> Point {
        let states = self.plan().states.iter().zip(&given.states);
        Point {
            time: given.time,
            states: states.map(|(port, own)| port.unit.of_si(*own)).collect(),
            inputs: given.inputs[..self.plan().continuous_inputs].to_vec(),
        }
    }

    fn open(&mut self, parameters: &[f64], time: f64) -> Outcome<f64> {
        if let Some(number) = self.caused_by(parameters) {
            return Ok(number);
        }
        let plan = &self.unit.plan;
        let given = converted(&plan.parameters, parameters);
        if given.iter().any(|value| !value.is_finite()) {
            return Ok(f64::NAN);
        }
        let defaults: Vec<f64> = plan.parameters.iter().map(|own| own.start).collect();
        // Values that nobody changed are exact.
        let values = given.iter().zip(&defaults);
        let values = values.map(|(new, old)| if same(*new, *old) { *old } else { *new }).collect();
        let changed = {
            let epoch = Epoch { parameters: defaults, ..Epoch::default() };
            let (states, inputs) = (Vec::new(), Vec::new());
            self.changed(&epoch, &Given { time, states, inputs, parameters: given })
        };
        let inputs = plan.inputs.iter().map(|own| own.start).collect();
        let values = Values { inputs, parameters: values, changed };
        let old = self.now.epochs.values().next_back().map(|held| Arc::clone(&held.condition.cell));
        let (held, number) = self.start(Start { time, values }, 1, old.as_ref())?;
        Ok(self.keep(number, held, parameters))
    }

    /// The epoch that these arguments led to before.
    fn caused_by(&self, arguments: &[f64]) -> Option<f64> {
        let equal = |cause: &[f64]| {
            cause.len() == arguments.len()
                && cause.iter().zip(arguments).all(|(a, b)| a.to_bits() == b.to_bits())
        };
        let found = self.now.epochs.iter().find(|(_, held)| equal(&held.cause));
        #[allow(clippy::cast_precision_loss, reason = "it is a small count")]
        found.map(|(number, _)| *number as f64)
    }

    fn keep(&mut self, number: u64, held: Held, cause: &[f64]) -> f64 {
        self.now.epochs.insert(number, Held { cause: cause.into(), ..held });
        #[allow(clippy::cast_precision_loss, reason = "it is a small count")]
        let number = number as f64;
        number
    }

    fn event(&mut self, arguments: &[f64]) -> Outcome<f64> {
        if let Some(number) = self.caused_by(arguments) {
            return Ok(number);
        }
        let [epoch, rest @ ..] = arguments else { return Ok(f64::NAN) };
        let (Some((_, held)), Some(given)) = (self.epoch(*epoch), self.given(rest)) else {
            return Ok(f64::NAN);
        };
        let epoch = &held.epoch;
        let (held, number) = if self.must_start_again(epoch, &given)? {
            let old = held.condition.start.clone();
            let changed = old.map(|start| start.values.changed).unwrap_or_default();
            let parameters = epoch.parameters.clone();
            let values = Values { inputs: given.inputs, parameters, changed };
            let starts = epoch.starts.unwrap_or(0) + 1;
            let start = Start { time: epoch.time, values };
            self.start(start, starts, Some(&held.condition.cell))?
        } else if self.plan().kind == Kind::CoSimulation {
            self.communicate(&held, given)?
        } else {
            self.exchange(&held, given)?
        };
        Ok(self.keep(number, held, arguments))
    }

    /// An event of Model Exchange.
    fn exchange(&mut self, held: &Held, given: Given) -> Outcome<(Held, u64)> {
        let changed = self.tuned(&held.epoch, &given)?;
        let mut point = self.unit_point(&given);
        // Something else can happen a rounding error before the time that the
        // unit announced. It would do nothing yet and announce the same again.
        if same(point.time, held.epoch.next) {
            point.time = point.time.max(held.epoch.next);
        }
        let Given { time, states, inputs, parameters } = given;
        let values = Values { inputs, parameters, changed };
        let request = Request::Event(point.clone(), values.clone());
        let (reply, condition) = self.act(&held.condition, time, &request)?;
        // States that stay keep their value to the last digit.
        let own =
            self.plan().states.iter().zip(&reply.states).zip(point.states.iter().zip(&states));
        let states = own.map(
            |((port, new), (old, exact))| {
                if new == old { *exact } else { port.unit.to_si(*new) }
            },
        );
        let epoch = Epoch {
            time,
            states: states.collect(),
            inputs: values.inputs,
            parameters: values.parameters,
            ..Epoch::default()
        };
        self.enter(epoch, condition, &reply, reply.states.clone())
    }

    /// A step of Co-Simulation, or new inputs after it.
    fn communicate(&mut self, held: &Held, given: Given) -> Outcome<(Held, u64)> {
        let old = &held.epoch;
        let next = self.point(old, old.steps + 1.0);
        let step = given.time >= next || same(given.time, next);
        let mut epoch = Epoch { starts: None, ..Epoch::clone(old) };
        let request = if step {
            epoch.time = next;
            epoch.steps += 1.0;
            epoch.stepped = true;
            Request::Step { time: self.point(old, old.steps), step: self.plan().step }
        } else {
            let changed = self.tuned(old, &given)?;
            // New inputs arrive once, or two units whose outputs follow at once
            // could go on forever. Parameters do not depend on outputs, and the
            // solver may show them before inputs that changed with them.
            let mut inputs = old.inputs.iter().zip(&given.inputs);
            epoch.stepped = inputs.all(|(a, b)| same(*a, *b));
            epoch.inputs = given.inputs;
            epoch.parameters = given.parameters;
            let (inputs, parameters) = (epoch.inputs.clone(), epoch.parameters.clone());
            Request::Latch(Values { inputs, parameters, changed })
        };
        let (reply, condition) = self.act(&held.condition, given.time, &request)?;
        self.enter(epoch, condition, &reply, Vec::new())
    }

    // --- What the solver asks and tells

    /// Calculates a function of the component.
    pub fn call(&mut self, function: Function, arguments: &[f64], time: f64) -> Outcome<f64> {
        let first = arguments.first().copied().unwrap_or(f64::NAN);
        let of = |own: &dyn Fn(&Epoch) -> Option<f64>| {
            let value = self.epoch(first).and_then(|(_, held)| own(&held.epoch));
            Ok(value.unwrap_or(f64::NAN))
        };
        match function {
            Function::Begin(k) => of(&|epoch| epoch.states.get(k).copied()),
            Function::Held(k) => of(&|epoch| epoch.held.get(k).copied()),
            Function::Slope(_) | Function::Smooth(_) => self.smooth(function, arguments),
            Function::Open => self.open(arguments, time),
            Function::Due => self.due(arguments).map(|due| f64::from(u8::from(due))),
            Function::Event => self.event(arguments),
            Function::Constant => Ok(0.0),
        }
    }

    /// The next time at which something happens.
    pub fn horizon(&self, time: f64, epoch: f64) -> Outcome<f64> {
        let Some((_, held)) = self.epoch(epoch) else { return Ok(f64::INFINITY) };
        if held.terminate {
            let place =
                if self.name.is_empty() { String::new() } else { format!(" `{}`", self.name) };
            let file = self.unit.path.display();
            let text = format!("the unit{place} of `{file}` ended the run at {time} s");
            return Err(Diagnostic::error("unit-ended", text)
                .help("a run that stops at this time succeeds"));
        }
        let next = match self.plan().kind {
            Kind::ModelExchange => held.epoch.next,
            Kind::CoSimulation => self.point(&held.epoch, held.epoch.steps + 1.0),
        };
        Ok(if next > time && !same(next, time) { next } else { f64::INFINITY })
    }

    /// The solver completed a step. Returns whether an event follows.
    pub fn accept(&mut self, time: f64, epoch: f64, read: &dyn Fn(&str) -> f64) -> Outcome<bool> {
        let Some((number, held)) = self.epoch(epoch) else { return Ok(false) };
        self.now.epochs.retain(|own, _| *own == number);
        let plan = &self.unit.plan;
        let needed = plan.kind == Kind::ModelExchange && plan.interface.needs_completed_step;
        if !needed || time <= held.completed {
            return Ok(held.asked);
        }
        let states = plan.states.iter().enumerate();
        let states = states.map(|(k, port)| port.unit.of_si(read(&state_name(plan, k))));
        let inputs = plan.inputs[..plan.continuous_inputs].iter();
        let inputs = inputs.map(|port| port.unit.of_si(read(&port.name)));
        let point = Point { time, states: states.collect(), inputs: inputs.collect() };
        let (reply, condition) = self.act(&held.condition, time, &Request::Complete(point))?;
        let held = Held {
            condition,
            completed: time,
            asked: reply.event,
            terminate: held.terminate || reply.terminate,
            ..held
        };
        self.now.epochs.insert(number, held);
        Ok(reply.event)
    }
}

/// Arguments in the units of the unit.
fn converted(ports: &[Port], values: &[f64]) -> Vec<f64> {
    ports.iter().zip(values).map(|(port, own)| port.unit.of_si(own * port.scale)).collect()
}
