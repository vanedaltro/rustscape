//! What a change over a span of time comes from.
//!
//! Between events, the rates of a run follow from three things: how fast its
//! states moved already when the span began, how its inputs move, and what
//! events added. Each of them has a share in the rate of every state from then
//! on, and shares pass from one state to another as the slopes of the equations
//! say. What a share in the rates adds up to over the span is its contribution
//! to the change. This is the linear model of the run at each of its steps, added
//! up, so what is left over says how far it can be trusted.
//!
//! After an event, a state goes on with the shares that it had, but not faster
//! than before: if a switch opens and a current stops, the event does not have to
//! cancel for ever what came before it.
//!
//! One variable is asked about, and there can be many causes. So this goes back in
//! time once instead of forward for each cause. The steps are divided more and
//! more finely with a method of first order that damps whatever is fast, and the
//! results are extrapolated.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::PoisonError;

use rustscape_compile::SymbolKind;
use rustscape_ir::{Diagnostic, Origin, VariableKind};

use super::blame::{Blame, Blamed};
use super::lines::{Effects, Key, Lines, key};
use super::record::{Instant, Jump, Piece, Recording, SpanRecorder, Stretch};
use super::{AskedVariable, largest_first, magnitude, number};
use crate::integrate::as_float;
use crate::plan::Context;
use crate::simulator::{Outcome, Simulator};

/// How finely steps are divided at most, as a power of two.
const LEVELS: usize = 6;

/// How well two divisions of the steps must agree, relative to the largest
/// contribution.
const AGREED: f64 = 1e-5;

/// A remainder above this part of the change is said before the causes.
const DOUBTFUL: f64 = 0.1;

/// What kind of cause contributes to a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CauseKind {
    /// A state that was changing already when the span began.
    State,
    /// An input that changes.
    Input,
    /// An adjustable parameter that was changed during the run.
    Parameter,
    /// An event of the model.
    Event,
    /// A signal made from the past, such as a delayed one or a ramp.
    Signal,
    /// An equation that contains the time, such as that of a source.
    Time,
}

impl CauseKind {
    /// The name of the kind in all languages.
    #[must_use]
    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            Self::State => "state",
            Self::Input => "input",
            Self::Parameter => "parameter",
            Self::Event => "event",
            Self::Signal => "signal",
            Self::Time => "time",
        }
    }
}

/// One cause of a change.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeCause {
    /// What kind of cause it is.
    pub kind: CauseKind,
    /// The variable, input or parameter to ask about next, or what happened in
    /// an event, such as `the event on ...`.
    pub name: String,
    /// The component that it belongs to; the name of the model for the outermost.
    pub component: String,
    /// Where it was written.
    pub origin: Origin,
    /// What it adds to the change, in SI units.
    pub contribution: f64,
    /// When it happened first, in seconds, if it happens at moments.
    pub time: Option<f64>,
    /// How often it happened, if it happens at moments.
    pub count: u64,
}

/// What a change over a span of time comes from. Numbers are in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct ExplainedChange {
    /// The variable, with its unit.
    pub quantity: AskedVariable,
    /// When the span begins, in seconds. Events at this moment count.
    pub from: f64,
    /// When the span ends, in seconds. Events at this moment count.
    pub to: f64,
    /// The value at the beginning, before any event.
    pub before: f64,
    /// The value at the end, after all events.
    pub after: f64,
    /// The causes, the largest contribution first.
    pub causes: Vec<ChangeCause>,
    /// What the contributions leave of the change.
    pub remainder: f64,
    /// Whether the remainder is more than a tenth of the change, so that the
    /// causes do not explain it.
    pub doubtful: bool,
}

impl ExplainedChange {
    /// How much the variable changed.
    #[must_use]
    #[inline]
    pub fn change(&self) -> f64 {
        self.after - self.before
    }
}

/// How many causes are written out.
const LISTED: usize = 12;

/// Writes one line for each cause. A large remainder comes first.
impl fmt::Display for ExplainedChange {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let own = &self.quantity;
        writeln!(
            f,
            "`{}` changes by {} from {} s to {} s, from {} to {}",
            own.name,
            own.difference(self.change()),
            number(self.from),
            number(self.to),
            own.shown(self.before),
            own.shown(self.after)
        )?;
        let rest = own.difference(self.remainder);
        if self.doubtful {
            writeln!(f, "  {rest} of it are not explained: the causes below are not enough")?;
        }
        for cause in self.causes.iter().take(LISTED) {
            let amount = own.difference(cause.contribution);
            let place = format!("in `{}` ({})", cause.component, cause.origin);
            let time = cause.time.map_or_else(String::new, number);
            let text = match (cause.kind, cause.count) {
                (CauseKind::State, _) => {
                    format!("`{}`, which was changing already, {place}", cause.name)
                }
                (CauseKind::Time, _) => format!("the time in {} {place}", cause.name),
                (CauseKind::Event, 0 | 1) => format!("{} at {time} s {place}", cause.name),
                (CauseKind::Event, count) => {
                    format!("{}, {count} times from {time} s on, {place}", cause.name)
                }
                (kind, _) => format!("the {} `{}` {place}", kind.name(), cause.name),
            };
            writeln!(f, "  {amount:>16}  {text}")?;
        }
        if self.causes.len() > LISTED {
            let more = &self.causes[LISTED..];
            let sum = own.difference(more.iter().map(|cause| cause.contribution).sum());
            writeln!(f, "  {sum:>16}  {} more causes", more.len())?;
        }
        if !self.doubtful {
            writeln!(f, "  {rest:>16}  not explained")?;
        }
        Ok(())
    }
}

/// Whether a symbol is an input or a signal made from the past.
#[inline]
fn is_given(run: &Simulator, symbol: usize) -> bool {
    let kind = run.model.symbol_info(run.model.symbol_at(symbol)).kind;
    matches!(kind, SymbolKind::Input | SymbolKind::External)
}

/// What contributions are added up for.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    /// A state, by its derivative.
    State(Key),
    /// An input, a signal or a clock.
    Given(Key),
    Parameter(usize),
    Event(Vec<Blamed>),
    /// Several things that the program changed at once.
    Together(Vec<String>),
    /// The time in equations that have no clock.
    Time,
}

type Shares = BTreeMap<Cause, f64>;

/// How strongly the rates at one moment act on the final value, by what they
/// stand for.
type Pull = BTreeMap<Key, f64>;

/// The part of a rate that goes on after an event.
#[inline]
fn kept(before: f64, after: f64) -> f64 {
    if before == 0.0 { 0.0 } else { (after / before).clamp(0.0, 1.0) }
}

struct Sweep<'a> {
    run: &'a Simulator,
    asked: Key,
    /// The largest that a share ever was while it was added up.
    largest: Cell<f64>,
}

impl Sweep<'_> {
    #[inline]
    fn add(&self, shares: &mut Shares, cause: Cause, amount: f64) {
        let share = shares.entry(cause).or_insert(0.0);
        *share += amount;
        self.largest.set(self.largest.get().max(share.abs()));
    }

    /// Goes back over a step in some equal parts.
    #[inline]
    fn stretch(
        &self,
        lines: &mut Lines,
        stretch: &Stretch,
        parts: usize,
        pull: &mut Pull,
        shares: &mut Shares,
    ) -> Outcome<()> {
        let count = lines.system.symbol_count();
        let length = (stretch.end - stretch.start) / as_float(parts);
        let asked = lines.places.get(&self.asked).copied();
        let mut end = stretch.at(1.0);
        for part in (0..parts).rev() {
            let place = as_float(part) / as_float(parts);
            let half = 0.5 / as_float(parts);
            let (start, middle) = (stretch.at(place), stretch.at(place + half));
            let mut values = vec![0.0; count];
            for (symbol, value) in lines.needed.iter().zip(&middle) {
                values[*symbol] = *value;
            }
            let mut changes: BTreeMap<usize, f64> = BTreeMap::new();
            for ((symbol, a), b) in lines.needed.iter().zip(&start).zip(&end) {
                changes.insert(*symbol, b - a);
            }
            let mut weights: Vec<(usize, f64)> = pull
                .iter()
                .filter_map(|(key, weight)| Some((*lines.places.get(key)?, *weight)))
                .collect();
            weights.extend(asked.map(|symbol| (symbol, 1.0)));
            let time = stretch.start + (place + half) * (stretch.end - stretch.start);
            let context = Context {
                parameters: &stretch.parameters,
                fixed: &[],
                ..self.run.context_at(time)
            };
            let mut rates = vec![0.0; count];
            let change = |symbol: usize| changes.get(&symbol).copied().unwrap_or(0.0);
            let Effects { given, time } = lines
                .back(&context, &values, length, &weights, change, &mut rates)
                .map_err(|error| vec![error])?;
            for (symbol, amount) in given {
                self.add(shares, Cause::Given(key(&lines.system, symbol)), amount);
            }
            if time != 0.0 {
                self.add(shares, Cause::Time, time);
            }
            let derivatives: Vec<usize> = lines.derivatives().collect();
            for symbol in derivatives {
                if rates[symbol] != 0.0 {
                    *pull.entry(key(&lines.system, symbol)).or_insert(0.0) += rates[symbol];
                }
            }
            end = start;
        }
        Ok(())
    }

    /// Goes back over a moment at which something jumps.
    #[inline]
    fn jump(
        &self,
        lines: Option<&mut Lines>,
        jump: &Jump,
        cause: &What,
        pull: &mut Pull,
        shares: &mut Shares,
    ) {
        let value = |instant: &Instant, key| instant.value(key);
        let (before, after) = (&jump.before, &jump.after);
        let of_asked =
            value(after, self.asked).unwrap_or(0.0) - value(before, self.asked).unwrap_or(0.0);
        // What the program changes adds to what was there, if the same equations
        // go on to hold.
        let adds = !matches!(cause, What::Is(Cause::Event(_) | Cause::Together(_)))
            && std::sync::Arc::ptr_eq(&before.system, &after.system)
            && crate::plan::same_held(&before.held, &after.held);
        let old = pull.clone();
        let mut total = of_asked;
        for (key, weight) in pull.iter_mut() {
            let now = value(after, *key).unwrap_or(0.0);
            let then = value(before, *key);
            let part = match then {
                Some(_) if adds => 1.0,
                Some(then) => kept(then, now),
                None => 0.0,
            };
            total += *weight * (now - part * then.unwrap_or(0.0));
            *weight *= part;
        }
        let several = match cause {
            What::Is(own) => {
                self.add(shares, own.clone(), total);
                return;
            }
            What::Several(list) => list,
            What::Open => return,
        };
        let names = || several.iter().map(|own| own.1.clone()).collect();
        let split =
            lines.filter(|_| adds).and_then(|lines| self.divided(lines, jump, several, &old));
        match split {
            Some(list) => {
                for (cause, amount) in list {
                    self.add(shares, cause, amount);
                }
            }
            None => self.add(shares, Cause::Together(names()), total),
        }
    }

    /// The shares of several inputs in a jump, from the slopes in the middle of
    /// it. The states do not move in it.
    #[inline]
    fn divided(
        &self,
        lines: &mut Lines,
        jump: &Jump,
        several: &[(Cause, String)],
        pull: &Pull,
    ) -> Option<Vec<(Cause, f64)>> {
        let count = lines.system.symbol_count();
        let mut values = vec![0.0; count];
        let mut changes = vec![0.0; count];
        for symbol in &lines.needed {
            let key = key(&lines.system, *symbol);
            // The clocks do not jump, but the slopes may depend on them.
            let after = jump.after.value(key).unwrap_or(jump.time);
            let before = jump.before.value(key).unwrap_or(jump.time);
            values[*symbol] = f64::midpoint(before, after);
            changes[*symbol] = after - before;
        }
        let mut weights: Vec<(usize, f64)> = pull
            .iter()
            .filter_map(|(key, weight)| Some((*lines.places.get(key)?, *weight)))
            .collect();
        weights.push((*lines.places.get(&self.asked)?, 1.0));
        let context = Context {
            parameters: &jump.after.parameters,
            fixed: &[],
            ..self.run.context_at(jump.time)
        };
        let mut rates = vec![0.0; count];
        let found =
            lines.back(&context, &values, 0.0, &weights, |k| changes[k], &mut rates).ok()?;
        let mut list = Vec::new();
        for (symbol, amount) in found.given {
            let (variable, element, _) = key(&lines.system, symbol);
            let own = Cause::Given((variable, element, 0));
            if !several.iter().any(|other| other.0 == own) {
                return None;
            }
            list.push((own, amount));
        }
        Some(list)
    }

    #[inline]
    fn total(
        &self,
        recording: &mut Recording,
        whats: &mut [Option<What>],
        parts: usize,
        blame: &mut Blame,
    ) -> Outcome<Shares> {
        let mut shares = Shares::new();
        let mut pull = Pull::new();
        let Recording { pieces, lines, first, .. } = recording;
        for (place, piece) in pieces.iter().enumerate().rev() {
            if let (Piece::Jump(jump), Some(what @ What::Open)) = (piece, &mut whats[place]) {
                let keys = pull.iter().filter(|own| *own.1 != 0.0).map(|own| own.0);
                let keys = keys.chain([&self.asked]);
                let symbols = keys.filter_map(|key| jump.after.symbol(*key)).collect();
                *what = What::Is(Cause::Event(blame.of_jump(self.run, jump, symbols)));
            }
            match (piece, &whats[place]) {
                (Piece::Stretch(own), _) => {
                    let lines = &mut lines[own.lines];
                    self.stretch(lines, own, parts, &mut pull, &mut shares)?;
                }
                (Piece::Jump(own), Some(what)) => {
                    let lines_of = |piece: &Piece| match piece {
                        Piece::Stretch(own) => Some(own.lines),
                        Piece::Jump(_) => None,
                    };
                    let next = pieces[place..].iter().find_map(lines_of);
                    let next = next.or_else(|| pieces[..place].iter().rev().find_map(lines_of));
                    let lines = next.map(|next| &mut lines[next]);
                    self.jump(lines, own, what, &mut pull, &mut shares);
                }
                (Piece::Jump(_), None) => {}
            }
        }
        if let Some(first) = first {
            for (key, weight) in &pull {
                let rate = first.value(*key).unwrap_or(0.0);
                if weight * rate != 0.0 {
                    self.add(&mut shares, Cause::State(*key), weight * rate);
                }
            }
        }
        Ok(shares)
    }
}

/// What makes values jump.
enum What {
    /// An event, whose causes that matter are still to be found.
    Open,
    Is(Cause),
    /// Inputs that change at once, with their names.
    Several(Vec<(Cause, String)>),
}

/// The largest difference between two lists of shares.
#[inline]
fn distance(a: &Shares, b: &Shares) -> f64 {
    let far = |a: &Shares, b: &Shares| {
        let differences = a.iter().map(|(cause, own)| (own - b.get(cause).unwrap_or(&0.0)).abs());
        differences.fold(0.0, f64::max)
    };
    far(a, b).max(far(b, a))
}

/// Improves a result with that of steps that are twice as long. `power` is the
/// order of the error that this removes.
#[inline]
fn extrapolated(fine: &Shares, coarse: &Shares, power: i32) -> Shares {
    let factor = 1.0 / (2.0_f64.powi(power) - 1.0);
    let mut result = fine.clone();
    for (cause, own) in &mut result {
        *own += factor * (*own - coarse.get(cause).unwrap_or(&0.0));
    }
    for (cause, coarse) in coarse {
        result.entry(cause.clone()).or_insert(-factor * coarse);
    }
    result
}

impl Simulator {
    /// Says what a change over a span of time comes from. This is asked of a run
    /// that was made for it, with [`SpanRecorder::watcher`], and has gone through
    /// the whole span.
    ///
    /// # Errors
    ///
    /// Fails if the run did not reach the end of the span, or the equations do not
    /// determine how everything moves.
    #[inline]
    pub fn explain_change(&self, recorder: &SpanRecorder) -> Outcome<ExplainedChange> {
        let mut recording = recorder.0.lock().unwrap_or_else(PoisonError::into_inner);
        let recording = &mut *recording;
        recording.finish()?;
        recording.settle(self);
        let (from, to) = recording.span();
        let after = recording.final_values();
        let (Some(first), Some(after)) = (recording.first.clone(), after) else {
            let text = format!("the run did not go from {} s to {} s", number(from), number(to));
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        };
        let asked = recording.asked();
        let quantity = AskedVariable::of(self, asked);
        let value = |instant: &Instant| {
            instant.value(asked).ok_or_else(|| {
                let text = format!("`{}` has no value in this span", quantity.name);
                vec![Diagnostic::error("cannot-explain", text)]
            })
        };
        let (before, after) = (value(&first)?, value(&after)?);
        let whats = recording.pieces.iter().map(|piece| match piece {
            Piece::Stretch(_) => None,
            Piece::Jump(jump) => Some(self.what(jump)),
        });
        let mut whats: Vec<Option<What>> = whats.collect();

        let sweep = Sweep { run: self, asked, largest: Cell::new(0.0) };
        let mut table: Vec<Shares> = Vec::new();
        let mut blame = Blame::default();
        for level in 0..LEVELS {
            let mut row = vec![sweep.total(recording, &mut whats, 1 << level, &mut blame)?];
            for (power, coarse) in (1..).zip(&table) {
                let better = extrapolated(&row[row.len() - 1], coarse, power);
                row.push(better);
            }
            let (best, last) = (&row[row.len() - 1], table.last());
            let size = best.values().fold((after - before).abs(), |size, own| size.max(own.abs()));
            let done = last.is_some_and(|last| distance(best, last) <= AGREED * size);
            table = row;
            if done && level > 1 {
                break;
            }
        }
        let shares = table.pop().unwrap_or_default();
        let change = after - before;
        let mut causes = self.described_causes(recording, &whats, shares);
        largest_first(&mut causes, |own| magnitude(own.contribution));
        // What large causes leave by rounding when they cancel, such as those of pulses
        // that came and went, is neither a cause nor a doubt.
        let largest = sweep.largest.get();
        causes.retain(|cause| cause.contribution.abs() > 1e-12 * largest);
        let remainder = change - causes.iter().map(|cause| cause.contribution).sum::<f64>();
        let accurate = self.settings.relative_tolerance * before.abs().max(after.abs())
            + self.settings.absolute_tolerance * quantity.size;
        let doubtful = !remainder.is_finite()
            || remainder.abs() > (DOUBTFUL * change.abs()).max(10.0 * accurate);
        Ok(ExplainedChange { quantity, from, to, before, after, causes, remainder, doubtful })
    }

    /// What a jump belongs to.
    #[inline]
    fn what(&self, jump: &Jump) -> What {
        let mut changed: Vec<(Cause, String)> = Vec::new();
        let mut signals = Vec::new();
        for k in 0..self.model.symbol_count() {
            let id = self.model.symbol_at(k);
            let own = self.model.symbol_info(id);
            if own.order > 0
                || !is_given(self, k)
                || jump.before.values[k].to_bits() == jump.after.values[k].to_bits()
            {
                continue;
            }
            let cause = Cause::Given((own.variable.index(), own.element, 0));
            let list = match own.kind {
                SymbolKind::Input => &mut changed,
                _ => &mut signals,
            };
            list.push((cause, self.model.name(id)));
        }
        let parameters = jump.before.parameters.iter().zip(jump.after.parameters.iter());
        for (k, _) in parameters.enumerate().filter(|(_, (a, b))| a.to_bits() != b.to_bits()) {
            changed.push((Cause::Parameter(k), self.model.adjustable()[k].0.clone()));
        }
        // What the program changes comes before the events that this causes.
        if changed.is_empty() && !jump.sources.is_empty() {
            return What::Open;
        }
        // Signals only follow what the program changes at the same time.
        let mut list = if changed.is_empty() { signals } else { changed };
        match list.len() {
            0 => What::Is(Cause::Event(Vec::new())),
            1 => What::Is(list.remove(0).0),
            _ => What::Several(list),
        }
    }

    /// Describes the causes.
    #[inline]
    fn described_causes(
        &self,
        recording: &Recording,
        whats: &[Option<What>],
        shares: Shares,
    ) -> Vec<ChangeCause> {
        let mut moments: BTreeMap<Cause, (f64, u64)> = BTreeMap::new();
        for (piece, what) in recording.pieces.iter().zip(whats) {
            let (Piece::Jump(jump), Some(what)) = (piece, what) else { continue };
            let list = match what {
                What::Open => continue,
                What::Is(cause) => vec![cause.clone()],
                What::Several(list) => {
                    let names = list.iter().map(|own| own.1.clone()).collect();
                    let causes = list.iter().map(|own| own.0.clone());
                    causes.chain([Cause::Together(names)]).collect()
                }
            };
            for cause in list {
                moments.entry(cause).or_insert((jump.time, 0)).1 += 1;
            }
        }
        let mut found: Vec<ChangeCause> = Vec::new();
        for (cause, contribution) in shares {
            let (time, count) = match moments.get(&cause) {
                Some((time, count)) => (Some(*time), *count),
                None => (None, 0),
            };
            let (kind, name, component, origin) = self.described(recording, &cause);
            let own = ChangeCause { kind, name, component, origin, contribution, time, count };
            let same = |other: &&mut ChangeCause| {
                (other.kind, &other.name, &other.component, &other.origin)
                    == (own.kind, &own.name, &own.component, &own.origin)
            };
            // Conditions of several systems can be the same one of the model.
            match found.iter_mut().find(same) {
                Some(known) => {
                    known.contribution += own.contribution;
                    known.count += own.count;
                    known.time = match (known.time, own.time) {
                        (Some(a), Some(b)) => Some(a.min(b)),
                        (a, b) => a.or(b),
                    };
                }
                None => found.push(own),
            }
        }
        found
    }

    #[inline]
    fn described(
        &self,
        recording: &Recording,
        cause: &Cause,
    ) -> (CauseKind, String, String, Origin) {
        let model = self.model.model();
        let outside = |reason: &str| Origin::Generated {
            reason: reason.to_owned(),
            from: vec![model.name.clone()],
        };
        let variable = |kind: CauseKind, (variable, element, order): Key| {
            let own = &model.variables[variable];
            let base = self.model.symbol(&own.name, element);
            let name = base.map_or_else(|| own.name.clone(), |symbol| self.model.name(symbol));
            let name = (0..order).fold(name, |name, _| format!("der({name})"));
            (kind, name.clone(), model.component_of(&own.name), own.origin.clone())
        };
        match cause {
            Cause::State((k, element, order)) => {
                variable(CauseKind::State, (*k, *element, order.saturating_sub(1)))
            }
            Cause::Given(own) => {
                if let Some(clock) = recording.clock(own.0) {
                    let equation = &model.equations[clock.equation];
                    let text = model.equation_text(equation).filter(|text| !text.contains('#'));
                    let name = text.map_or_else(|| "an equation".to_owned(), |t| format!("`{t}`"));
                    let owner = super::owner(model, &equation.owner);
                    return (CauseKind::Time, name, owner, equation.origin.clone());
                }
                let kind = match model.variables[own.0].kind {
                    VariableKind::Input => CauseKind::Input,
                    _ => CauseKind::Signal,
                };
                variable(kind, *own)
            }
            Cause::Parameter(k) => {
                let name = self.model.adjustable()[*k].0.clone();
                let own = model.parameter(&name).map(|id| &model.parameters[id.index()].origin);
                let origin = own.cloned().unwrap_or_else(|| outside("parameters"));
                (CauseKind::Parameter, name.clone(), model.component_of(&name), origin)
            }
            Cause::Event(list) => {
                let (text, component, origin) = self.describe_blamed(list).unwrap_or_else(|| {
                    let text = "a jump without a condition of its own".to_owned();
                    (text, model.name.clone(), outside("equations"))
                });
                (CauseKind::Event, text, component, origin)
            }
            Cause::Together(names) => {
                let text = format!("a change of `{}` at once", names.join("`, `"));
                (CauseKind::Event, text, model.name.clone(), outside("changes by the program"))
            }
            Cause::Time => {
                let text = "equations".to_owned();
                (CauseKind::Time, text, model.name.clone(), outside("equations"))
            }
        }
    }
}
