//! What a repeated run shows of a span of time, for going back over it later.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_compile::{Clock, CompiledModel, Mode, Point, System};
use rustscape_ir::Diagnostic;

use super::blame::Happened;
use super::lines::{Key, Lines, key};
use crate::count::Counted;
use crate::integrate::as_float;
use crate::plan::Context;
use crate::simulator::{Glance, Outcome, Simulator, Watcher};
use crate::tape::Tape;

/// How much memory the steps of a span may use, in bytes. An engine in a browser has
/// 512 MB for everything, and says more if it is not used up.
const MOST: usize = if cfg!(target_family = "wasm") { 1 << 28 } else { 1 << 30 };

/// How many jumps are looked for in one step.
const JUMPS: usize = 32;

/// The symbol of everything that a system has.
type Places = HashMap<Key, usize>;

/// The values of a run at one moment, with the system that they belong to.
#[derive(Clone)]
pub(super) struct Instant {
    pub system: Arc<System>,
    places: Arc<Places>,
    pub values: Arc<Vec<f64>>,
    pub held: Arc<Vec<f64>>,
    pub parameters: Arc<Vec<f64>>,
}

impl Instant {
    /// The value of what a key stands for, if the system has it.
    #[inline]
    pub fn value(&self, key: Key) -> Option<f64> {
        self.symbol(key).map(|symbol| self.values[symbol])
    }

    /// The symbol that a key stands for, if the system has it.
    #[inline]
    pub fn symbol(&self, key: Key) -> Option<usize> {
        self.places.get(&key).copied()
    }
}

/// A part of a step within the span.
pub(super) struct Stretch {
    /// Its place in [`Recording::lines`].
    pub lines: usize,
    pub start: f64,
    pub end: f64,
    /// Values of the needed symbols of the lines at times with equal distances
    /// from the start to the end.
    pub nodes: Vec<Vec<f64>>,
    pub parameters: Arc<Vec<f64>>,
}

impl Stretch {
    /// The needed values at a part of the way through.
    #[inline]
    pub fn at(&self, part: f64) -> Vec<f64> {
        let last = as_float(self.nodes.len() - 1);
        let place = part * last;
        let weight = |k: usize| {
            let own = as_float(k);
            let others = (0..self.nodes.len()).filter(|other| *other != k).map(as_float);
            others.map(|other| (place - other) / (own - other)).product::<f64>()
        };
        let mut result = vec![0.0; self.nodes[0].len()];
        for (k, node) in self.nodes.iter().enumerate() {
            let weight = weight(k);
            result.iter_mut().zip(node).for_each(|(sum, value)| *sum += weight * value);
        }
        result
    }
}

/// Something at one moment that makes values jump.
pub(super) struct Jump {
    pub time: f64,
    /// The last time before it if the solver passed it within a step, so that the
    /// values of its two sides need not fulfil the equations.
    pub passed: Option<f64>,
    pub before: Instant,
    pub after: Instant,
    /// The conditions and events behind it, if there are any.
    pub sources: Happened,
    /// The mode after it, if the run knows it.
    pub mode: Option<Mode>,
}

pub(super) enum Piece {
    Stretch(Stretch),
    Jump(Jump),
}

/// The steps and events of a span.
pub(super) struct Recording {
    from: f64,
    to: f64,
    asked: Key,
    /// The model with a clock for each equation that contains the time.
    clocks: Option<(CompiledModel, Vec<Clock>)>,
    pub lines: Vec<Lines>,
    /// The symbols of the last system.
    places: Option<(Arc<System>, Arc<Places>)>,
    /// Systems of the run without a choice of states, with their lines.
    known: Vec<(Arc<System>, usize)>,
    /// The derivatives of states so far.
    rates: Vec<Key>,
    pub pieces: Vec<Piece>,
    /// Where the span begins.
    pub first: Option<Instant>,
    /// The values where the span ends within a step.
    end: Option<Instant>,
    /// The last moment that was seen, with its time.
    pub last: Option<(f64, Instant)>,
    /// What can jump within the steps of a plan.
    passed: HashMap<usize, Option<Arc<Tape>>>,
    memory: usize,
    failed: Option<Vec<Diagnostic>>,
}

impl Recording {
    #[inline]
    fn new(run: &Simulator, asked: usize, from: f64, to: f64) -> Self {
        let own = run.model.symbol_info(run.model.symbol_at(asked));
        Self {
            from,
            to,
            asked: (own.variable.index(), own.element, own.order),
            clocks: run.model.with_clocks(),
            lines: Vec::new(),
            places: None,
            known: Vec::new(),
            rates: Vec::new(),
            pieces: Vec::new(),
            first: None,
            end: None,
            last: None,
            passed: HashMap::new(),
            memory: 0,
            failed: None,
        }
    }

    #[inline]
    pub fn span(&self) -> (f64, f64) {
        (self.from, self.to)
    }

    /// The last value of the variable in the span, if it was reached.
    #[inline]
    pub fn final_values(&self) -> Option<Instant> {
        self.end.clone().or_else(|| {
            let (time, last) = self.last.as_ref()?;
            (*time >= self.to).then(|| last.clone())
        })
    }

    #[inline]
    pub fn asked(&self) -> Key {
        self.asked
    }

    /// The clock that a variable is, if it is one.
    #[inline]
    pub fn clock(&self, variable: usize) -> Option<Clock> {
        let (model, clocks) = self.clocks.as_ref()?;
        let own = |clock: &&Clock| model.symbol_info(clock.symbol).variable.index() == variable;
        clocks.iter().find(own).copied()
    }

    #[inline]
    fn present(&mut self, run: &Simulator) -> Option<Instant> {
        let system = run.state.system.as_ref()?;
        let known = self.places.take().filter(|own| Arc::ptr_eq(&own.0, system));
        let (system, places) = known.unwrap_or_else(|| {
            let places = (0..system.symbol_count()).map(|k| (key(system, k), k)).collect();
            (Arc::clone(system), Arc::new(places))
        });
        self.places = Some((Arc::clone(&system), Arc::clone(&places)));
        Some(Instant {
            system,
            places,
            values: Arc::new(run.state.values.clone()),
            held: Arc::new(run.state.held.clone()),
            parameters: Arc::new(run.state.parameters.clone()),
        })
    }

    /// Fails if something could not be recorded.
    #[inline]
    pub fn finish(&mut self) -> Outcome<()> {
        self.failed.take().map_or(Ok(()), Err)
    }

    #[inline]
    fn see(&mut self, run: &Simulator, glance: Glance) {
        if self.failed.is_some() {
            return;
        }
        let seen = match glance {
            Glance::Step { start } => self.step(run, start),
            Glance::After => self.event(run),
            Glance::Before => Ok(()),
            Glance::Back => {
                self.back(run);
                Ok(())
            }
        };
        if let Err(errors) = seen {
            // Nobody will read these, and others need the memory.
            self.pieces = Vec::new();
            self.failed = Some(errors);
        }
    }

    /// Notes the first values of the span, if it begins at the present time.
    #[inline]
    pub fn begin(&mut self, run: &Simulator) {
        if let Some(own) = self.present(run) {
            if run.time() >= self.from {
                self.first = Some(own.clone());
            }
            self.last = Some((run.time(), own));
        }
    }

    #[inline]
    fn step(&mut self, run: &Simulator, start: f64) -> Outcome<()> {
        let end = run.time();
        let Some(present) = self.present(run) else { return Ok(()) };
        self.last = Some((end, present.clone()));
        if end < self.from || start >= self.to {
            return Ok(());
        }
        self.end = None;
        if end > self.to {
            let values = Arc::new(run.values_during(self.to));
            self.end = Some(Instant { values, ..present.clone() });
        }
        let (start, stop) = (start.max(self.from), end.min(self.to));
        if self.first.is_none() {
            let values = Arc::new(run.values_during(start));
            self.first = Some(Instant { values, ..present.clone() });
        }
        if stop <= start {
            return Ok(());
        }
        let mut from = start;
        for jump in self.jumps_within(run, &present, start, stop) {
            self.part_of_step(run, &present, (from, jump.0))?;
            from = jump.1.time;
            self.jump(jump.1)?;
        }
        self.part_of_step(run, &present, (from, stop))
    }

    /// Finds what jumps within a step without an event, because the solver need not
    /// know the moment: each with the last time before it.
    #[inline]
    fn jumps_within(
        &mut self,
        run: &Simulator,
        present: &Instant,
        start: f64,
        stop: f64,
    ) -> Vec<(f64, Jump)> {
        let index = run.current();
        let tape = self.passed.entry(index).or_insert_with(|| {
            let plan = run.plan(index);
            let conditions = plan.passed_conditions();
            let (symbols, parameters) = (plan.system.symbol_count(), run.state.parameters.len());
            let tape = || Tape::new(plan.graph(), &conditions, symbols, parameters, &[]);
            (!conditions.is_empty()).then(|| Arc::new(tape()))
        });
        let Some(tape) = tape.clone() else { return Vec::new() };
        let look = |time: f64| {
            let values = run.values_during(time);
            let context = Context { fixed: &[], ..run.context_at(time) };
            (context.run(&tape, &values), values)
        };
        let mut found = Vec::new();
        let (mut left, mut before) = (start, look(start));
        let last = look(stop);
        while found.len() < JUMPS && !same(&before.0, &last.0) {
            let (mut right, mut after) = (stop, last.clone());
            loop {
                let middle = f64::midpoint(left, right);
                if middle <= left || middle >= right {
                    break;
                }
                let there = look(middle);
                if same(&before.0, &there.0) {
                    (left, before) = (middle, there);
                } else {
                    (right, after) = (middle, there);
                }
            }
            let changed = before.0.iter().zip(&after.0).enumerate();
            let changed = changed.filter(|(_, (a, b))| a.to_bits() != b.to_bits());
            let instant =
                |values: &Vec<f64>| Instant { values: Arc::new(values.clone()), ..present.clone() };
            let jump = Jump {
                time: right,
                passed: Some(left),
                before: instant(&before.1),
                after: instant(&after.1),
                sources: changed.map(|(k, _)| (Counted::Passed(index, k), 0)).collect(),
                mode: run.state.mode.clone(),
            };
            found.push((left, jump));
            (left, before) = (right, after);
        }
        found
    }

    /// Notes a part of a step in which nothing jumps.
    #[inline]
    fn part_of_step(
        &mut self,
        run: &Simulator,
        present: &Instant,
        (start, stop): (f64, f64),
    ) -> Outcome<()> {
        if stop <= start {
            return Ok(());
        }
        let middle = f64::midpoint(start, stop);
        let (lines, places) = self.lines_for(run, middle)?;
        // A polynomial of the order of the method is exact with as many places.
        let count = run.state.order.clamp(1, 5) + 1;
        let mut nodes = Vec::with_capacity(count);
        for k in 0..count {
            let part = as_float(k) / as_float(count - 1);
            let time = if k + 1 == count { stop } else { start + part * (stop - start) };
            let values = run.values_during(time);
            nodes.push(places.iter().map(|own| own.value(time, &values)).collect::<Vec<f64>>());
        }
        // The lists of a small model need more room than its numbers.
        self.keep(count * (size_of::<Vec<f64>>() + places.len() * size_of::<f64>()))?;
        let parameters = Arc::clone(&present.parameters);
        self.pieces.push(Piece::Stretch(Stretch { lines, start, end: stop, nodes, parameters }));
        Ok(())
    }

    /// Notes a jump, which keeps the values of its two sides.
    #[inline]
    fn jump(&mut self, jump: Jump) -> Outcome<()> {
        let size = |own: &Instant| own.values.len() + own.held.len();
        self.keep((size(&jump.before) + size(&jump.after)) * size_of::<f64>())?;
        self.pieces.push(Piece::Jump(jump));
        Ok(())
    }

    /// Fails if one more piece needs too much memory. `bytes` are those that it has
    /// elsewhere.
    #[inline]
    fn keep(&mut self, bytes: usize) -> Outcome<()> {
        self.memory += size_of::<Piece>() + bytes;
        if self.memory <= MOST {
            return Ok(());
        }
        let text = "this span has too many steps to explain it at once";
        Err(vec![Diagnostic::error("too-large", text).help("ask about a shorter span")])
    }

    #[inline]
    fn event(&mut self, run: &Simulator) -> Outcome<()> {
        let time = run.time();
        let last = self.last.take();
        let Some(after) = self.present(run) else { return Ok(()) };
        self.last = Some((time, after.clone()));
        let Some((_, before)) = last else { return Ok(()) };
        if time < self.from || time > self.to {
            return Ok(());
        }
        // The change includes what happens at its first moment.
        if self.first.is_none() {
            self.first = Some(before.clone());
        }
        let sources = run.present_causes();
        let mode = run.state.mode.clone();
        self.jump(Jump { time, passed: None, before, after, sources, mode })
    }

    /// Solves the equations on both sides of the jumps that the solver passed. Within
    /// such a step, it knows the states, but rates only as if nothing jumped.
    #[inline]
    pub fn settle(&mut self, run: &Simulator) {
        for place in 0..self.pieces.len() {
            let lines_of = |piece: &Piece| match piece {
                Piece::Stretch(own) => Some(own.lines),
                Piece::Jump(_) => None,
            };
            let next = self.pieces[place..].iter().find_map(lines_of);
            let lines = next.or_else(|| self.pieces[..place].iter().rev().find_map(lines_of));
            let (Piece::Jump(jump), Some(lines)) = (&mut self.pieces[place], lines) else {
                continue;
            };
            let Some(before) = jump.passed else { continue };
            let lines = &self.lines[lines];
            let sides = [(&jump.before, before), (&jump.after, jump.time)];
            if let [Some(before), Some(after)] =
                sides.map(|(side, time)| settled(run, lines, side, time))
            {
                (jump.before, jump.after) = (before, after);
            }
        }
    }

    /// Forgets what was undone.
    #[inline]
    fn back(&mut self, run: &Simulator) {
        let time = run.time();
        while let Some(piece) = self.pieces.last() {
            let undone = match piece {
                Piece::Stretch(own) => own.end > time,
                Piece::Jump(own) => {
                    own.time > time
                        || (own.time.to_bits() == time.to_bits()
                            && !same(&own.after.values, &run.state.values))
                }
            };
            if !undone {
                break;
            }
            self.pieces.pop();
        }
        if time < self.from {
            self.first = None;
        }
        if time <= self.to {
            self.end = None;
        }
        self.last = self.present(run).map(|own| (time, own));
    }

    /// The lines for the present system, and where the values come from that
    /// they need.
    #[inline]
    fn lines_for(&mut self, run: &Simulator, middle: f64) -> Outcome<(usize, Vec<Place>)> {
        let Some(own) = run.state.system.clone() else { return Ok((0, Vec::new())) };
        for state in own.states() {
            let rate = key(&own, state.derivative.index());
            if !self.rates.contains(&rate) {
                self.rates.push(rate);
            }
        }
        let known = self.known.iter().find(|other| Arc::ptr_eq(&other.0, &own));
        let known = known.map(|other| other.1);
        if let Some(place) = known {
            return Ok((place, self.places(run, place)));
        }
        let values = run.values_during(middle);
        let chosen = self.system_with_clocks(run, &own, middle, &values);
        for system in [chosen, Some(Arc::clone(&own))].into_iter().flatten() {
            let place = self.lines.iter().position(|lines| Arc::ptr_eq(&lines.system, &system));
            let place = if let Some(place) = place {
                place
            } else {
                let asked = [&self.rates[..], &[self.asked]].concat();
                let hosts = &run.model.model().hosts;
                let count = run.state.parameters.len();
                let Ok(lines) = Lines::new(&system, &asked, hosts, count) else { continue };
                self.lines.push(lines);
                self.lines.len() - 1
            };
            let places = self.places(run, place);
            if places.iter().all(|own| *own != Place::Missing) {
                if !system.has_choice() {
                    self.known.push((Arc::clone(&own), place));
                }
                return Ok((place, places));
            }
        }
        let text = "the equations do not determine how everything moves in this span";
        Err(vec![Diagnostic::error("cannot-explain", text)])
    }

    /// The system with clocks that fits a moment of the run.
    #[inline]
    fn system_with_clocks(
        &self,
        run: &Simulator,
        own: &Arc<System>,
        time: f64,
        values: &[f64],
    ) -> Option<Arc<System>> {
        let (model, _) = self.clocks.as_ref()?;
        let base = Point {
            time,
            symbols: &self.translated(
                own,
                |k| model.symbol_info(model.symbol_at(k)),
                model.symbol_count(),
                time,
                values,
            ),
            parameters: &run.state.parameters,
            host: run.context_at(time).host,
        };
        let mode: Mode = model.mode(|graph, id| graph.evaluate(id, &base) != 0.0);
        let system = model.system(&mode).ok()?;
        if !system.has_choice() {
            return Some(system);
        }
        let info = |k: usize| system.symbol(system.symbol_at(k));
        let symbols = self.translated(own, info, system.symbol_count(), time, values);
        let better = system.reselect(&Point { symbols: &symbols, ..base }).ok()?;
        Some(better.unwrap_or(system))
    }

    /// Values of the symbols of another system.
    #[inline]
    fn translated(
        &self,
        own: &System,
        info: impl Fn(usize) -> rustscape_compile::Symbol,
        count: usize,
        time: f64,
        values: &[f64],
    ) -> Vec<f64> {
        let known: HashMap<Key, f64> =
            values.iter().enumerate().map(|(k, value)| (key(own, k), *value)).collect();
        let value = |k: usize| {
            let symbol = info(k);
            let own = (symbol.variable.index(), symbol.element, symbol.order);
            known.get(&own).copied().unwrap_or_else(|| {
                match (self.clock(symbol.variable.index()), symbol.order) {
                    (Some(_), 0) => time,
                    (Some(_), 1) => 1.0,
                    _ => 0.0,
                }
            })
        };
        (0..count).map(value).collect()
    }

    /// Where the needed values of some lines are found.
    #[inline]
    fn places(&self, run: &Simulator, lines: usize) -> Vec<Place> {
        let lines = &self.lines[lines];
        let Some(own) = &run.state.system else { return Vec::new() };
        if Arc::ptr_eq(own, &lines.system) {
            return lines.needed.iter().map(|symbol| Place::Symbol(*symbol)).collect();
        }
        let known: HashMap<Key, usize> =
            (0..own.symbol_count()).map(|k| (key(own, k), k)).collect();
        let place = |symbol: &usize| {
            let symbol = key(&lines.system, *symbol);
            if let Some(place) = known.get(&symbol) {
                return Place::Symbol(*place);
            }
            match (self.clock(symbol.0), symbol.2) {
                (Some(_), 0) => Place::Time,
                (Some(_), 1) => Place::Number(1.0),
                (Some(_), _) => Place::Number(0.0),
                (None, _) => Place::Missing,
            }
        };
        lines.needed.iter().map(place).collect()
    }
}

/// A side of a jump whose values fulfil the equations.
#[inline]
fn settled(run: &Simulator, lines: &Lines, side: &Instant, time: f64) -> Option<Instant> {
    let mut values = vec![0.0; lines.system.symbol_count()];
    for symbol in &lines.needed {
        // Only the clocks are missing.
        values[*symbol] = side.value(key(&lines.system, *symbol)).unwrap_or(time);
    }
    let context = Context { parameters: &side.parameters, fixed: &[], ..run.context_at(time) };
    let mut result = side.values.to_vec();
    for (symbol, value) in lines.solved(&context, &values)? {
        if let Some(own) = side.symbol(key(&lines.system, symbol)) {
            result[own] = value;
        }
    }
    Some(Instant { values: Arc::new(result), ..side.clone() })
}

#[inline]
fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.to_bits() == b.to_bits())
}

/// Where the value of a symbol of some lines comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    /// A symbol of the system of the run.
    Symbol(usize),
    Time,
    Number(f64),
    Missing,
}

impl Place {
    #[inline]
    fn value(self, time: f64, values: &[f64]) -> f64 {
        match self {
            Self::Symbol(symbol) => values[symbol],
            Self::Time => time,
            Self::Number(value) => value,
            Self::Missing => f64::NAN,
        }
    }
}

/// Looks at a span of a run that is made again. Set its
/// [`watcher`](SpanRecorder::watcher) before the run starts, and hand it to
/// [`Simulator::explain_change`] afterwards.
pub struct SpanRecorder(pub(super) Arc<Mutex<Recording>>);

impl SpanRecorder {
    /// Prepares to look at a variable from one time to another, both in seconds.
    ///
    /// # Errors
    ///
    /// Fails if there is no such variable, or the span does not go forward or begins
    /// before the run.
    #[inline]
    pub fn new(run: &mut Simulator, name: &str, from: f64, to: f64) -> Outcome<Self> {
        let Some(symbol) = run.symbol(name) else {
            let text = format!("there is no variable `{name}`");
            return Err(vec![Diagnostic::error("unknown-name", text)]);
        };
        super::check_span(run, from, to)?;
        // Which condition comes first in an event is only noted with a profile.
        run.enable_profile();
        Ok(Self(Arc::new(Mutex::new(Recording::new(run, symbol, from, to)))))
    }

    /// Notes the values of a run that has started, before it goes on.
    #[inline]
    pub fn begin(&self, run: &Simulator) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).begin(run);
    }

    /// Whether something could not be recorded. Then
    /// [`explain_change`](Simulator::explain_change) says why, and the run need not go
    /// on for it.
    #[must_use]
    #[inline]
    pub fn has_failed(&self) -> bool {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).failed.is_some()
    }

    /// What the run has to show each step to.
    #[inline]
    pub fn watcher(&self) -> Watcher {
        let own = Arc::clone(&self.0);
        Box::new(move |run, glance| {
            own.lock().unwrap_or_else(PoisonError::into_inner).see(run, glance);
        })
    }
}
