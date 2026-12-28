//! What happens at an instant.
//!
//! Events at one instant happen in micro-steps. In each of them, everything
//! that is due computes its new values from those before, and all of them take
//! effect together. Then the equations are solved again. This repeats until
//! nothing is due any more.

use std::sync::Arc;

use rustscape_compile::{Mode, Stage, SymbolId, System};
use rustscape_ir::{Diagnostic, ExprId, ModeId, Op, Origin, Stop, Trigger, UnaryOp};

use crate::analog::End;
use crate::count::Counted;
use crate::delay::REPEATS;
use crate::impulse::{Balance, Landing, Passage, reach};
use crate::integrate::as_float;
use crate::plan::same_held;
use crate::simulator::{Glance, Outcome, ROUNDS, Simulator, State};
use crate::start::{Rules, Saved, Wish};
use crate::times::{Activity, during};
use crate::trace::ModeChange;

fn mode_at(index: usize) -> ModeId {
    ModeId::from_index(u32::try_from(index).unwrap_or(0))
}

/// How many micro-steps are remembered for messages.
const REMEMBERED: usize = 64;

/// How many causes a message lists.
const LISTED: usize = 8;

/// How the warning about a jump without a balance begins.
const GUESSED: &str = "impulses are not balanced in the jump at";

/// Why something happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Cause {
    /// An event of the model.
    Event(usize),
    /// A transition of a chart.
    Transition(usize, usize),
    /// The reset of an integral.
    Reset(usize),
}

/// A chart on its way through a mode that is active for one micro-step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Passing {
    to: ModeId,
    transition: usize,
}

/// Assignments that are made together.
#[derive(Debug, Default)]
struct Batch {
    updates: Vec<(SymbolId, ExprId)>,
    /// The events and modes that they belong to.
    stages: Vec<Stage>,
}

/// Everything due in one micro-step.
#[derive(Debug, Default)]
struct Due {
    /// Assignments. Those of a batch are computed from the values that the
    /// batches before it leave.
    batches: Vec<Batch>,
    /// How the model stops the run.
    stop: Option<Stop>,
    /// New modes of charts.
    modes: Vec<(usize, ModeId)>,
    /// Integrals and their values, computed after the updates.
    resets: Vec<(SymbolId, ExprId)>,
    causes: Vec<Cause>,
}

/// What is special about a moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moment {
    Start,
    End,
    /// All that happens at this time is over.
    Point,
    /// Anything else.
    Event,
}

/// Whether a trigger is caused. `rising` and `now` tell which conditions became
/// true and which are true, from the position of the first one on.
pub(crate) fn caused(
    trigger: &Trigger,
    position: &mut usize,
    (rising, now): (&[bool], &[bool]),
    moment: Moment,
) -> bool {
    let mut next = |trigger| caused(trigger, position, (rising, now), moment);
    match trigger {
        Trigger::Start => moment == Moment::Start,
        Trigger::End => moment == Moment::End,
        Trigger::Point => moment == Moment::Point,
        Trigger::Timer(..) => {
            // Noted under the first operand.
            let first = *position;
            *position += trigger.operands().len();
            rising[first]
        }
        Trigger::Crosses(_) => {
            let first = *position;
            *position += trigger.operands().len();
            rising[first] && now[first + 2] || rising[first + 1] && now[first + 3]
        }
        Trigger::BecomesTrue(_) => {
            *position += 1;
            rising[*position - 1]
        }
        // Every part is visited, because each uses up its conditions.
        Trigger::Any(items) => items.iter().map(next).fold(false, |a, b| a | b),
        Trigger::All(items) => items.iter().map(next).fold(!items.is_empty(), |a, b| a & b),
        Trigger::While(trigger, _) => {
            let happens = next(trigger);
            *position += 1;
            happens && now[*position - 1]
        }
        Trigger::Unless(yes, no) => {
            let (yes, no) = (next(yes), next(no));
            yes && !no
        }
    }
}

impl Simulator {
    /// Finds what is due with the current values. Conditions that became true
    /// are used up by this.
    fn due(&mut self, starting: bool) -> Due {
        let model = Arc::clone(&self.model);
        let runtime = model.runtime();
        let now = self.read_signals(self.state.time, &self.state.values);
        let mut rising: Vec<bool> =
            now.iter().zip(&self.state.truth).map(|(now, before)| *now && !before).collect();
        let timers = self.take_timers();
        for (position, fired) in self.signals.timers.iter().zip(timers) {
            rising[*position] = fired;
        }
        let mut moment = if starting { Moment::Start } else { Moment::Event };
        if self.state.end == End::Now {
            self.state.end = End::Over;
            moment = Moment::End;
        }
        // Whatever is not in a sequence belongs to the first batch.
        let mut due = Due { batches: vec![Batch::default()], ..Due::default() };
        let mut done = false;
        for (k, (event, first)) in runtime.events.iter().zip(&self.signals.events).enumerate() {
            let mut position = *first;
            let happens = caused(&event.trigger, &mut position, (&rising, &now), moment);
            done &= event.otherwise;
            if happens && !done && !event.initial {
                done = true;
                if event.then {
                    due.batches.push(Batch::default());
                }
                let place = if event.then { due.batches.len() - 1 } else { 0 };
                due.batches[place].updates.extend(event.updates.iter().copied());
                due.batches[place].stages.push(Stage::Event(k));
                due.stop = match (due.stop, event.stop) {
                    (Some(Stop::Finish), _) | (_, None) => due.stop,
                    (_, stop) => stop,
                };
                due.causes.push(Cause::Event(k));
            }
        }
        for (k, chart) in runtime.charts.iter().enumerate() {
            if let Some(passing) = self.state.passing[k].take() {
                self.enter(k, passing.to, passing.transition, &mut due);
                continue;
            }
            let active = self.active(k);
            let enabled = chart.transitions.iter().zip(&now[self.signals.charts[k]..]);
            let taken = enabled.enumerate().find(|(_, (t, now))| t.from == active && **now);
            if let Some((transition, _)) = taken {
                self.take(k, transition, &mut due);
            }
        }
        for (position, k) in &self.signals.resets {
            if rising[*position] {
                let integral = &runtime.integrals[*k];
                let value = integral.restart.unwrap_or(integral.initial);
                due.resets.push((integral.output, value));
                due.causes.push(Cause::Reset(*k));
            }
        }
        self.state.truth =
            (0..now.len()).map(|k| self.signals.remembered(k, &now, &self.state.truth)).collect();
        due
    }

    /// The active mode of a chart.
    fn active(&self, chart: usize) -> ModeId {
        let symbol = self.model.runtime().charts[chart].active.index();
        let value = self.state.values[symbol];
        let count = self.model.model().charts[chart].modes.len();
        let known = (0..count).find(|mode| as_float(*mode).to_bits() == value.to_bits());
        mode_at(known.unwrap_or(0))
    }

    /// The name of the active mode of a mode chart.
    #[must_use]
    pub fn active_mode(&self, chart: &str) -> Option<&str> {
        let model = self.model.model();
        let mut charts = model.charts.iter();
        let k = charts.position(|c| model.variables[c.active.index()].name == chart)?;
        Some(&model.charts[k].modes[self.active(k).index()].name)
    }

    /// Makes all changes of a micro-step.
    fn commit(&mut self, due: &Due) -> Outcome<()> {
        for batch in &due.batches {
            self.check_updates(&batch.stages)?;
            for stage in &batch.stages {
                if let Stage::Event(k) = stage {
                    self.write_messages(*k);
                }
            }
            self.assign(&batch.updates);
        }
        if let Some(stop) = due.stop {
            self.ask_to_stop(stop);
        }
        for (chart, mode) in &due.modes {
            let from = self.active(*chart);
            self.set_mode(*chart, *mode);
            if from != *mode {
                self.record_change(*chart, Some(from), *mode);
            }
        }
        // Integrals start again from the new values of discrete variables.
        let resets = due.causes.iter().filter_map(|cause| match cause {
            Cause::Reset(k) => Some(Stage::Reset(*k)),
            _ => None,
        });
        let stages: Vec<Stage> = resets.collect();
        self.check_updates(&stages)?;
        self.assign(&due.resets);
        for cause in &due.causes {
            self.counts.add(Counted::Cause(*cause));
        }
        if let Some(shared) = &mut self.counts.shared {
            shared.end_round();
        }
        self.recent.extend(due.causes.iter().copied());
        while self.recent.len() > REMEMBERED {
            self.recent.pop_front();
        }
        Ok(())
    }

    fn set_mode(&mut self, chart: usize, mode: ModeId) {
        let symbol = self.model.runtime().charts[chart].active.index();
        self.state.values[symbol] = as_float(mode.index());
    }

    fn record_change(&mut self, chart: usize, from: Option<ModeId>, to: ModeId) {
        let model = self.model.model();
        let chart = &model.charts[chart];
        let name = |mode: ModeId| chart.modes[mode.index()].name.clone();
        self.trace.changes.push(ModeChange {
            time: self.state.time,
            chart: model.variables[chart.active.index()].name.clone(),
            from: from.map(name),
            to: name(to),
        });
    }

    /// Makes assignments computed from the values before any of them.
    pub(crate) fn assign(&mut self, updates: &[(SymbolId, ExprId)]) {
        if updates.is_empty() {
            return;
        }
        let roots: Vec<ExprId> = updates.iter().map(|(_, value)| *value).collect();
        let slopes = self.base_slopes(&roots);
        for ((id, _), value) in updates.iter().zip(self.evaluate_base(&roots)) {
            self.state.values[id.index()] = value;
        }
        let targets: Vec<SymbolId> = updates.iter().map(|(id, _)| *id).collect();
        self.assign_slopes(&targets, &slopes);
    }

    // --- Start

    /// Chooses the modes that charts start in.
    pub(crate) fn start_charts(&mut self, saved: &Saved) {
        let model = Arc::clone(&self.model);
        self.state.passing = vec![None; model.runtime().charts.len()];
        for (k, chart) in model.runtime().charts.iter().enumerate() {
            let conditions: Vec<ExprId> = chart.initial.iter().map(|(_, id)| *id).collect();
            let truth = self.evaluate_base(&conditions);
            let first = chart.initial.iter().zip(truth).find(|(_, truth)| *truth != 0.0);
            let mut mode = first.map_or(mode_at(0), |((mode, _), _)| *mode);
            if let Some(value) = saved.get(&chart.active) {
                let known = (0..chart.entry.len()).find(|k| (as_float(*k) - value).abs() < 0.5);
                mode = known.map_or(mode, mode_at);
            }
            self.set_mode(k, mode);
        }
    }

    /// Handles what happens at the start, after the first consistent values
    /// were found: the start event, transitions, and what follows from them.
    pub(crate) fn start_events(
        &mut self,
        targets: &[Wish],
        saved: &Saved,
        rules: Rules,
    ) -> Outcome<()> {
        if rules != Rules::Saved && self.set_initially()? {
            self.find_start(targets, saved, rules)?;
        }
        // What is true from the beginning did not become true.
        self.state.truth = self.read_signals(self.state.time, &self.state.values);
        for place in &self.signals.crossings {
            // A value of zero has not come from any side.
            let empty = !self.state.truth[place.above] && !self.state.truth[place.above + 1];
            if place.seen && empty {
                self.state.truth[place.above] = true;
                self.state.truth[place.above + 1] = true;
            }
        }
        self.set_timers(true);
        self.recent.clear();
        let mut again = true;
        let mut starting = rules != Rules::Saved;
        for _ in 0..=self.settings.micro_step_limit {
            let due = self.due(starting);
            starting = false;
            if due.causes.is_empty() {
                return Ok(());
            }
            self.commit(&due)?;
            // A mode that lasts for one micro-step gives states new values,
            // which must not be replaced by the initial ones.
            again &= self.state.passing.iter().all(Option::is_none);
            if again {
                self.find_start(targets, saved, rules)?;
            } else {
                self.follow_event()?;
            }
        }
        Err(vec![self.endless()])
    }

    /// Gives discrete variables the values of the initial equations. Returns
    /// whether there are any.
    fn set_initially(&mut self) -> Outcome<bool> {
        let model = Arc::clone(&self.model);
        let mut batch = Batch::default();
        let mut due = Due::default();
        for (k, event) in model.runtime().events.iter().enumerate().filter(|(_, e)| e.initial) {
            batch.updates.extend(event.updates.iter().copied());
            batch.stages.push(Stage::Event(k));
            due.causes.push(Cause::Event(k));
        }
        due.batches.push(batch);
        let any = !due.causes.is_empty();
        if any {
            self.commit(&due)?;
        }
        Ok(any)
    }

    /// Notes the modes in which the run starts.
    pub(crate) fn record_first_modes(&mut self) {
        for chart in 0..self.model.model().charts.len() {
            self.record_change(chart, None, self.active(chart));
        }
    }

    // --- During the run

    /// Handles an event at the current time and restarts from consistent
    /// values. `level` tells which derivative of a delayed signal jumps, if
    /// nothing else is known to have happened.
    pub(crate) fn handle_event(&mut self, level: Option<u8>) -> Outcome<()> {
        self.counts.events += 1;
        let result = during(Activity::Events, || self.happen(level));
        if let Some(shared) = &mut self.counts.shared {
            shared.end_event();
        }
        result
    }

    fn happen(&mut self, level: Option<u8>) -> Outcome<()> {
        let mut slopes = self.slopes(self.state.time, &self.state.values);
        let mut level = level;
        let mut first = true;
        // Whether the active modes are not in the results yet.
        let mut unseen = false;
        // Shaped signals follow events; they do not count as events themselves.
        let (mut events, mut shaped) = (0, 0);
        while events.max(shaped) <= self.settings.micro_step_limit {
            let due = self.due(false);
            if !due.causes.is_empty() || first {
                if unseen && self.sampling.has_events() {
                    self.record_row();
                }
                unseen = !due.modes.is_empty();
                self.hold_slews();
                if first {
                    self.move_cursors()?;
                }
                events += usize::from(!due.causes.is_empty());
                self.commit(&due)?;
                let changed = self.follow_event()?;
                if changed || !due.causes.is_empty() {
                    level = None;
                }
                first = false;
            } else if self.shape(&slopes)? {
                shaped += 1;
                level = None;
                slopes.clear();
                self.follow_event()?;
            } else {
                self.split_past(level)?;
                self.show(Glance::After);
                self.end_event()?;
                self.restart();
                if self.sampling.has_events() {
                    self.record_row();
                }
                return Ok(());
            }
        }
        Err(vec![self.endless()])
    }

    /// Finds the values after an event and adds what a jump of the states
    /// contributes to the tally. Returns whether the mode changed.
    ///
    /// A jump needs forces without limit. If a chart leaves its mode when a
    /// force becomes too large, as dry friction does, it cannot bear them. It
    /// changes its mode first, and the jump is computed again from the start.
    fn follow_event(&mut self) -> Outcome<bool> {
        let count = self.model.symbol_count();
        let mut before = self.state.values.clone();
        self.fill_known(&mut before);
        before.truncate(count);
        let mut changed = false;
        for _ in 0..=self.settings.micro_step_limit {
            let State { system, mode, values, held, slopes, .. } = &self.state;
            let old = (system.clone(), mode.clone(), values.clone(), held.clone(), slopes.clone());
            changed |= self.reconcile(self.settings.conserve_impulses)?;
            let states = self.moved_states(&before);
            if states.is_empty() {
                return Ok(changed);
            }
            let passage = self.passage(&before);
            let due = passage.as_ref().map(|passage| self.overloaded(&before, passage));
            if let Some(due) = due.filter(|due| !due.causes.is_empty()) {
                // Everything returns, also variables that only the system has.
                let state = &mut self.state;
                (state.system, state.mode, state.values, state.held, state.slopes) = old;
                self.commit(&due)?;
                before.copy_from_slice(&self.state.values[..count]);
                continue;
            }
            if let Some(passage) = passage.filter(|passage| self.explains(&before, passage)) {
                self.tally_jump(&before, passage);
            } else if let (Some(system), _, values, ..) = &old {
                self.warn_guessed(&before, &states, (system, values));
            }
            return Ok(changed);
        }
        Err(vec![self.endless()])
    }

    /// The transitions that forces acting during a jump cause, although the
    /// values after it do not.
    fn overloaded(&mut self, before: &[f64], passage: &Passage) -> Due {
        let model = Arc::clone(&self.model);
        let mut due = Due::default();
        if model.runtime().charts.is_empty() {
            return due;
        }
        // The impulse, spread over a time that is longer than the error with
        // which events are found. Parts that merely passed the point where they
        // meet by this error do not count as an impact.
        let share = passage.length / (10.0 * self.settings.event_tolerance);
        let mut finite = vec![false; before.len()];
        passage.landings.iter().for_each(|new| finite[new.symbol] = true);
        let mut during = self.state.values.clone();
        for (k, before) in before.iter().enumerate().filter(|(k, _)| !finite[*k]) {
            let sudden = passage.values[k] - before;
            if sudden != 0.0 {
                during[k] = before + sudden * share;
            }
        }
        let then = self.read_signals(self.state.time, &during);
        let after = self.read_signals(self.state.time, &self.state.values);
        for (k, chart) in model.runtime().charts.iter().enumerate() {
            let first = self.signals.charts[k];
            if self.state.passing[k].is_some() {
                continue;
            }
            let active = self.active(k);
            let mut own = chart.transitions.iter().enumerate();
            let taken = own.find(|(n, t)| t.from == active && then[first + n]);
            if let Some((transition, _)) = taken.filter(|(n, _)| !after[first + n]) {
                self.take(k, transition, &mut due);
            }
        }
        due
    }

    /// Adds a transition of a chart to what is due.
    fn take(&mut self, chart: usize, transition: usize, due: &mut Due) {
        let taken = self.model.runtime().charts[chart].transitions[transition];
        let to = taken.to;
        self.state.passing[chart] = taken.through.map(|_| Passing { to, transition });
        self.enter(chart, taken.through.unwrap_or(to), transition, due);
    }

    fn enter(&self, chart: usize, mode: ModeId, transition: usize, due: &mut Due) {
        let entry = &self.model.runtime().charts[chart].entry[mode.index()];
        if due.batches.is_empty() {
            due.batches.push(Batch::default());
        }
        due.batches[0].updates.extend(entry.iter().copied());
        due.batches[0].stages.push(Stage::Entry(chart, mode.index()));
        due.modes.push((chart, mode));
        due.causes.push(Cause::Transition(chart, transition));
    }

    /// Alternates between choosing the mode and solving until both agree.
    /// Returns whether the mode changed.
    fn reconcile(&mut self, conserve: bool) -> Outcome<bool> {
        let mut seen: Vec<(Mode, Vec<f64>, Vec<f64>)> = Vec::new();
        let mut before = self.state.values.clone();
        self.fill_known(&mut before);
        self.state.values.clone_from(&before);
        let slopes = self.state.slopes.clone();
        let mut moved = false;
        for round in 0..ROUNDS {
            let changed = self.choose_mode()?;
            if round > 0 && !changed {
                return Ok(moved);
            }
            moved |= changed;
            let mut index = self.current();
            if changed {
                // The first states of a new system may not suit this place.
                index = self.suit_states(index)?;
            }
            let mode = self.state.mode.clone().expect("the mode was just chosen");
            if conserve && (changed || round == 0) {
                self.jump(index, &mode, (&before, &slopes))?;
            } else {
                self.settle(index)?;
            }
            self.settle_delays(index)?;
            let values = &self.state.values;
            let plan = self.plan(index);
            // Exactly at a threshold, rounding can make a condition alternate
            // although nothing else changes. Either choice is right then.
            let same = |(other, held, old): &(Mode, Vec<f64>, Vec<f64>)| {
                *other == mode
                    && same_held(held, &self.state.held)
                    && plan
                        .known()
                        .all(|k| (values[k] - old[k]).abs() <= self.tolerance(plan, k, values[k]))
            };
            if seen.iter().any(same) {
                let first = seen.first().is_some_and(|(_, _, old)| {
                    let base = 0..self.model.symbol_count();
                    base.into_iter().all(|k| {
                        let size = self.model.scaling(self.model.symbol_at(k)).0;
                        let allowed = self.settings.relative_tolerance * values[k].abs()
                            + self.settings.absolute_tolerance * size;
                        (values[k] - old[k]).abs() <= allowed
                    })
                });
                return if first { Ok(moved) } else { Err(vec![self.undecided()]) };
            }
            seen.push((mode, self.state.held.clone(), self.state.values.clone()));
        }
        Err(vec![self.undecided()])
    }

    /// Solves again as long as a delay that jumped reads another part of the
    /// past than before.
    fn settle_delays(&mut self, index: usize) -> Outcome<()> {
        for _ in 0..REPEATS {
            if !self.move_cursors()? {
                return Ok(());
            }
            let mut values = std::mem::take(&mut self.state.values);
            self.fill_known(&mut values);
            self.state.values = values;
            self.settle(index)?;
        }
        Err(vec![self.undecided()])
    }

    /// Solves in a new mode. If states have to jump, they do so in a way that
    /// balances impulses.
    fn jump(
        &mut self,
        index: usize,
        mode: &Mode,
        (before, slopes): (&[f64], &[Vec<f64>]),
    ) -> Outcome<()> {
        // Another mode may have moved the states already on the way here.
        let system: Arc<System> = Arc::clone(&self.plan(index).system);
        let count = self.model.symbol_count();
        self.state.values[..count].copy_from_slice(&before[..count]);
        for (own, slopes) in self.state.slopes.iter_mut().zip(slopes) {
            own[..count].copy_from_slice(&slopes[..count]);
        }
        self.settle(index)?;
        if !system.constraints().is_empty() {
            // Otherwise these states would only move later, without a balance.
            self.project(index)?;
        }
        let position = self.balance(mode);
        let jumped = |k: usize| {
            let size = self.model.scaling(self.model.symbol_at(k)).0;
            let allowed = 1e-12 * (before[k].abs() + size);
            (self.state.values[k] - before[k]).abs() > allowed
        };
        let states: Vec<usize> = match &self.balances[position].1 {
            Some(balance) => balance.states().collect(),
            None => {
                (0..count).filter(|k| system.derivative(system.symbol_at(*k)).is_some()).collect()
            }
        };
        let moved: Vec<usize> = states.into_iter().filter(|k| jumped(*k)).collect();
        if moved.is_empty() {
            return Ok(());
        }
        let mut balance = self.balances[position].1.take();
        let found = balance.as_mut().and_then(|balance| {
            let context = crate::plan::Context { fixed: &[], ..self.context() };
            balance.solve(&context, &before[..count], 2.0 * self.settings.event_tolerance)
        });
        let landed = found
            .as_ref()
            .zip(balance.as_mut())
            .and_then(|(found, balance)| self.landing_slopes(balance, (before, slopes), found));
        self.balances[position].1 = balance;
        if let Some(found) = found {
            let fallback = (self.state.values.clone(), self.state.slopes.clone());
            let targets: Vec<SymbolId> =
                found.iter().map(|new| self.model.symbol_at(new.symbol)).collect();
            match landed {
                Some(landed) => self.assign_slopes(&targets, &landed),
                None => self.warn_insensitive(),
            }
            for new in &found {
                self.state.values[new.symbol] = new.value;
            }
            self.settle(index)?;
            if self.landed(&found, &moved) {
                return Ok(());
            }
            // The solver may integrate other variables than the model does.
            let states: Vec<Landing> =
                found.iter().filter(|new| self.is_state(new.symbol)).copied().collect();
            let hosts = &self.model.model().hosts;
            let (plan, context) = (self.plan(index), self.context());
            if let Some(values) = reach(plan, hosts, &context, &self.state.values, (&states, count))
            {
                self.state.values = values;
                self.settle(index)?;
                if self.landed(&found, &moved) {
                    if !self.state.slopes.is_empty() {
                        self.warn_insensitive();
                    }
                    return Ok(());
                }
            }
            (self.state.values, self.state.slopes) = fallback;
        }
        self.warn_unbalanced(mode, &moved);
        Ok(())
    }

    /// Whether the states that moved are where the balance wants them.
    fn landed(&self, found: &[Landing], moved: &[usize]) -> bool {
        found.iter().all(|new| {
            !moved.contains(&new.symbol)
                || (self.state.values[new.symbol] - new.value).abs() <= new.tolerance
        })
    }

    /// The position of the balance of impulses for a mode.
    fn balance(&mut self, mode: &Mode) -> usize {
        let known = self.balances.iter().position(|(other, _)| other == mode);
        known.unwrap_or_else(|| {
            let parameters = self.state.parameters.len();
            let balance = Balance::new(&self.model, mode, parameters);
            self.balances.push((mode.clone(), balance));
            self.balances.len() - 1
        })
    }

    /// Whether a symbol is integrated.
    fn is_state(&self, symbol: usize) -> bool {
        self.rate_of(symbol).is_some()
    }

    fn rate_of(&self, symbol: usize) -> Option<usize> {
        let system = &self.plan(self.current()).system;
        system.derivative(system.symbol_at(symbol)).map(SymbolId::index)
    }

    /// The integrated symbols that differ from the values before an event. What
    /// only the reduced equations differentiate, such as the current `s*i` of a
    /// switch, may jump without an impulse.
    fn moved_states(&mut self, before: &[f64]) -> Vec<usize> {
        let jumped = |k: &usize| {
            let size = self.model.scaling(self.model.symbol_at(*k)).0;
            (self.state.values[*k] - before[*k]).abs() > 1e-12 * (before[*k].abs() + size)
        };
        let system = &self.plan(self.current()).system;
        let state = |k: &usize| system.derivative(system.symbol_at(*k)).is_some();
        let mut moved: Vec<usize> = (0..before.len()).filter(|k| state(k) && jumped(k)).collect();
        if !moved.is_empty()
            && let Some(mode) = self.state.mode.clone()
        {
            let position = self.balance(&mode);
            if let Some(balance) = &self.balances[position].1 {
                let free: Vec<usize> = balance.highest().collect();
                moved.retain(|k| !free.contains(k));
            }
        }
        moved
    }

    /// What acts during a jump from the given values in the current mode, or
    /// `None` if the equations do not determine it.
    fn passage(&mut self, before: &[f64]) -> Option<Passage> {
        let mode = self.state.mode.clone()?;
        let position = self.balance(&mode);
        let mut balance = self.balances[position].1.take()?;
        let context = crate::plan::Context { fixed: &[], ..self.context() };
        let passage = balance.pass(&context, before, 2.0 * self.settings.event_tolerance);
        self.balances[position].1 = Some(balance);
        passage
    }

    /// Whether impulses explain where the states are now.
    fn explains(&self, before: &[f64], passage: &Passage) -> bool {
        passage.landings.iter().filter(|new| self.is_state(new.symbol)).all(|new| {
            let size = 1e-9 * (new.value - before[new.symbol]).abs();
            (self.state.values[new.symbol] - new.value).abs() <= new.tolerance.max(size)
        })
    }

    /// Whether states jumped only because the event was found a little late:
    /// had they moved at their old rates for this much less time, their jumps
    /// would have changed by more than themselves. This finds what the
    /// rates of the states that jumped do not show, such as a part that comes to
    /// meet them fast and that the equations hold on to.
    fn is_late(
        &mut self,
        (before, states): (&[f64], &[usize]),
        (system, values): (&System, &[f64]),
        late: f64,
    ) -> bool {
        let jumps: Vec<f64> = states.iter().map(|k| self.state.values[*k] - before[*k]).collect();
        let mut earlier = before.to_vec();
        for (k, value) in earlier.iter_mut().enumerate() {
            let rate = system.derivative(system.symbol_at(k));
            *value -= late * rate.and_then(|rate| values.get(rate.index())).unwrap_or(&0.0);
        }
        let saved = self.state.clone();
        self.state.values[..before.len()].copy_from_slice(&earlier);
        let solved = self.settle(self.current()).is_ok();
        let reached = std::mem::replace(&mut self.state, saved).values;
        solved
            && states
                .iter()
                .zip(jumps)
                .all(|(k, jump)| (jump - (reached[*k] - earlier[*k])).abs() >= jump.abs())
    }

    /// States jumped to values that no impulse explains. `old` is the system
    /// before the jump with its values.
    fn warn_guessed(&mut self, before: &[f64], states: &[usize], old: (&System, &[f64])) {
        // Small changes only correct the error with which the event was found:
        // until then a state moved at the old rate, although the new one counts.
        let late = 10.0 * self.settings.event_tolerance;
        let sudden = |k: &usize| {
            let rate = self.rate_of(*k);
            let old = rate.and_then(|rate| before.get(rate)).map_or(0.0, |rate| rate.abs());
            let new = rate.and_then(|rate| self.state.values.get(rate));
            let fastest = new.map_or(old, |rate| old.max(rate.abs()));
            (self.state.values[*k] - before[*k]).abs() > late * fastest
        };
        if !states.iter().any(sudden) {
            return;
        }
        // Once is enough for a run with many jumps.
        if self.warnings().iter().any(|warning| warning.message.starts_with(GUESSED))
            || self.is_late((before, states), old, late)
        {
            return;
        }
        let message = format!(
            "{GUESSED} {} s, so the values after it can be wrong, and the energy exchanged is not \
             known",
            self.state.time
        );
        let message = Diagnostic::warning("unbalanced-impulse", message);
        self.warn(if self.settings.conserve_impulses {
            message
        } else {
            message.help("switch on `conserve_impulses` in the settings")
        });
    }

    fn warn_insensitive(&mut self) {
        let time = self.state.time;
        self.warn(Diagnostic::warning(
            "uncertain-sensitivity",
            format!("sensitivities do not follow the jump at {time} s correctly"),
        ));
    }

    fn warn_unbalanced(&mut self, mode: &Mode, moved: &[usize]) {
        let time = self.state.time;
        let name = |k: &usize| format!("`{}`", self.model.name(self.model.symbol_at(*k)));
        let names: Vec<String> = moved.iter().take(LISTED).map(name).collect();
        let mut message = Diagnostic::warning(
            "unbalanced-impulse",
            format!(
                "impulses could not be balanced at {time} s, so {} jumped to values that only \
                 satisfy the equations",
                names.join(", ")
            ),
        );
        for (label, origin) in self.mode_origins(mode) {
            message = message.at(&origin, label);
        }
        self.warn(message);
    }

    /// The active modes of all charts and where they were declared.
    fn mode_origins(&self, mode: &Mode) -> Vec<(String, Origin)> {
        let model = self.model.model();
        let active = self.model.active_modes(mode);
        let describe = |(chart, mode): (&rustscape_ir::ModeChart, usize)| {
            let name = &model.variables[chart.active.index()].name;
            let mode = &chart.modes[mode];
            (format!("`{name}` is in mode `{}`", mode.name), mode.origin.clone())
        };
        model.charts.iter().zip(active).map(describe).take(LISTED).collect()
    }

    // --- Messages

    /// What was involved in the last `count` things that happened, each once
    /// and in the order of the model.
    fn causes(&self, count: usize) -> Vec<(String, Origin)> {
        let mut causes: Vec<Cause> = self.recent.iter().rev().take(count).copied().collect();
        causes.sort_unstable();
        causes.dedup();
        causes.into_iter().map(|cause| self.describe_cause(cause)).take(LISTED).collect()
    }

    /// The name of a variable that something changes.
    pub(crate) fn name_of_cause(&self, cause: Cause) -> String {
        let runtime = self.model.runtime();
        let symbol = match cause {
            Cause::Event(k) => runtime.events[k].updates.first().map(|(symbol, _)| *symbol),
            Cause::Transition(k, _) => Some(runtime.charts[k].active),
            Cause::Reset(k) => Some(runtime.integrals[k].output),
        };
        symbol.map_or_else(String::new, |symbol| self.model.name(symbol))
    }

    /// Describes a cause and says where it was written.
    pub(crate) fn describe_cause(&self, cause: Cause) -> (String, Origin) {
        let model = self.model.model();
        let text = |id: ExprId| model.expression_text(id).unwrap_or_else(|| "...".to_owned());
        match cause {
            Cause::Event(k) => {
                let event = &model.events[k];
                if let Trigger::Crosses(crossing) = &event.trigger {
                    let value = match model.graph.op(crossing.size) {
                        Op::Unary(UnaryOp::Abs, value) => *value,
                        _ => crossing.size,
                    };
                    let label = format!("the event where `{}` crosses zero", text(value));
                    return (label, event.origin.clone());
                }
                let conditions: Vec<String> =
                    event.trigger.operands().into_iter().map(|id| text(*id)).collect();
                let label = if conditions.is_empty() {
                    "the start event".to_owned()
                } else {
                    format!("the event on `{}`", conditions.join("`, `"))
                };
                (label, event.origin.clone())
            }
            Cause::Transition(k, transition) => {
                let chart = &model.charts[k];
                let transition = &chart.transitions[transition];
                let name = &model.variables[chart.active.index()].name;
                let path = chart.transition_text(transition);
                let condition = text(transition.condition);
                (format!("`{path}` of `{name}` on `{condition}`"), transition.origin.clone())
            }
            Cause::Reset(k) => {
                let integral = &self.model.runtime().integrals[k];
                let name = self.model.name(integral.output);
                (format!("the reset of {}", model.in_words(&name)), integral.origin.clone())
            }
        }
    }

    /// The limit of micro-steps was reached.
    fn endless(&self) -> Diagnostic {
        let (time, limit) = (self.state.time, self.settings.micro_step_limit);
        let mut message = Diagnostic::error("endless-events", format!(
            "the events of this model never settle at {time} s; more than {limit} followed each \
             other without any time passing"
        ))
        .help(
            "an event must make its own condition false; also ask for the direction of movement, \
             or add hysteresis",
        );
        // Each micro-step has a cause, so older ones belong to earlier moments.
        for (label, origin) in self.causes(limit) {
            message = message.at(&origin, label);
        }
        message
    }

    /// Many events in a row that are hardly apart. If time passes between them,
    /// they need not come from conditions that depend on themselves.
    pub(crate) fn too_rapid(&self, time: f64) -> Diagnostic {
        let mut message = self.undecided();
        let (count, since) = (self.state.crowded, self.state.crowded_since);
        #[allow(clippy::cast_precision_loss)]
        let mean = (time - since) / count as f64;
        // Events that are closer than their times are known may be one and the same.
        if self.state.stalled == 0 && mean > self.settings.event_tolerance {
            message.message = format!(
                "the conditions of this model change too fast at {time} s: {count} events came \
                 one after another, on average {mean:.1e} s apart"
            );
            message = message.help(
                "if this is a fast signal, set `event_tolerance` in the settings of the solver \
                 to less than a hundredth of this distance, or find the number of its periods \
                 without events; if a condition hovers at its limit, add hysteresis",
            );
        }
        message
    }

    pub(crate) fn undecided(&self) -> Diagnostic {
        let time = self.state.time;
        let mut message = Diagnostic::error(
            "never-settles",
            format!("the conditions of this model never settle at {time} s"),
        )
        .help("a condition may depend on the result of its own choice; add hysteresis");
        for (label, origin) in self.causes(REMEMBERED) {
            message = message.at(&origin, label);
        }
        let plan = self.plan(self.current());
        let system = &plan.system;
        for (k, equation) in system.equations().iter().enumerate().take(200) {
            let uses = system.graph().reachable(&[*equation]);
            if uses.iter().any(|id| plan.conditions.contains(id))
                && let Some(source) = system.source(k)
            {
                message = message.at(
                    &source.origin,
                    format!("{} has a condition", self.model.model().in_words(&source.owner)),
                );
            }
        }
        message
    }
}
