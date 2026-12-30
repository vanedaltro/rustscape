//! Which components a run spends its work on.
//!
//! Each step, iteration and event is counted once, for the component that is
//! most to blame for it:
//!
//! - An event belongs to the condition that caused it, the first one if there
//!   are several.
//! - A step that an event ends belongs to that event. So do the short steps
//!   after an event, as long as errors would allow longer ones.
//! - Any other step belongs to the variable with the largest error, because it
//!   decides the length, and so does a step that is thrown away.
//! - An iteration belongs to the unknown that changes most in it, relative to
//!   the error allowed for it.
//!
//! What remains belongs to no component: steps cut short by the longest step,
//! by the end of the run or by a jump that is known beforehand, and events that
//! come from outside, such as a changed input.

use std::collections::BTreeMap;
use std::fmt;

use rustscape_compile::SymbolId;
use rustscape_ir::VariableId;

use crate::count::{Counted, EventSource};
use crate::plan::Diverged;
use crate::simulator::Simulator;
use crate::why::{Failures, largest_first};

/// Whom a count belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Culprit {
    Source(Counted),
    /// A variable of the model.
    Variable(usize),
}

type Shares = BTreeMap<Culprit, u64>;

fn add(shares: &mut Shares, culprit: Option<Culprit>, number: u64) {
    if let Some(culprit) = culprit {
        *shares.entry(culprit).or_insert(0) += number;
    }
}

/// Counts without those of an earlier time.
#[inline]
fn less<K: Ord + Clone>(now: &BTreeMap<K, u64>, earlier: &BTreeMap<K, u64>) -> BTreeMap<K, u64> {
    let mut left = BTreeMap::new();
    for (own, count) in now {
        let count = count.saturating_sub(earlier.get(own).copied().unwrap_or(0));
        if count > 0 {
            left.insert(own.clone(), count);
        }
    }
    left
}

/// What was counted up to a moment.
#[derive(Debug, Clone)]
pub(crate) struct Ledger {
    pub shared: Shared,
    iterations: Shares,
    pub sources: BTreeMap<Counted, u64>,
    pub failures: Failures,
    pub total: Work,
}

impl Ledger {
    /// What was counted after another moment.
    #[inline]
    pub fn without(&self, earlier: &Self) -> Self {
        Self {
            shared: self.shared.without(&earlier.shared),
            iterations: less(&self.iterations, &earlier.iterations),
            sources: less(&self.sources, &earlier.sources),
            failures: less(&self.failures, &earlier.failures),
            total: self.total.without(&earlier.total),
        }
    }
}

/// What is counted during a run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shared {
    steps: Shares,
    rejected: Shares,
    events: Shares,
    /// The first cause of the event being handled.
    present: Option<Counted>,
    /// The cause of the last event.
    last: Option<Counted>,
    /// All causes of the event being handled, each with its micro-step: what a
    /// change of the first ones brings about comes later.
    causes: Vec<(Counted, u32)>,
    /// The present micro-step.
    round: u32,
}

impl Shared {
    /// Notes a cause of the present event, or of one that is about to be handled.
    pub fn cause(&mut self, source: Counted) {
        self.present.get_or_insert(source);
        self.causes.push((source, self.round));
    }

    /// The changes of a micro-step have been made.
    pub fn end_round(&mut self) {
        self.round += 1;
    }

    /// The run has started. Whatever happened until then causes no later event.
    pub fn end_start(&mut self) {
        self.present = None;
        self.causes.clear();
        self.round = 0;
    }

    /// An event has been handled.
    pub fn end_event(&mut self) {
        self.last = self.present.take();
        self.causes.clear();
        self.round = 0;
        add(&mut self.events, self.last.map(Culprit::Source), 1);
    }

    pub fn reject(&mut self, culprit: Option<Culprit>) {
        add(&mut self.rejected, culprit, 1);
    }

    /// A step is over. Without a culprit, its length had another reason than
    /// errors or the last event, or an event ended it.
    pub fn end_step(&mut self, culprit: Option<Culprit>, event: bool) {
        let step = if event { self.last.map(Culprit::Source) } else { culprit };
        add(&mut self.steps, step, 1);
    }

    /// The causes of the event that is being handled, each with its micro-step.
    #[inline]
    pub fn causes(&self) -> &[(Counted, u32)] {
        &self.causes
    }

    /// The variables whose errors decided about steps, with how many.
    #[inline]
    pub fn limits(&self) -> impl Iterator<Item = (usize, u64)> {
        let all = self.steps.iter().chain(&self.rejected);
        all.filter_map(|(culprit, count)| match culprit {
            Culprit::Variable(variable) => Some((*variable, *count)),
            Culprit::Source(_) => None,
        })
    }

    /// What is left of this without what was counted before.
    #[inline]
    fn without(&self, earlier: &Self) -> Self {
        Self {
            steps: less(&self.steps, &earlier.steps),
            rejected: less(&self.rejected, &earlier.rejected),
            events: less(&self.events, &earlier.events),
            ..Self::default()
        }
    }

    /// The step length still recovers from the last event.
    pub fn recovering(&self) -> Option<Culprit> {
        self.last.map(Culprit::Source)
    }
}

/// Work that belongs together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Work {
    /// Accepted steps.
    pub steps: u64,
    /// Steps that were thrown away.
    pub rejected_steps: u64,
    /// Iterations of Newton's method.
    pub newton_iterations: u64,
    /// Events.
    pub events: u64,
}

impl Work {
    /// All steps that were computed.
    #[must_use]
    #[inline]
    pub fn attempts(&self) -> u64 {
        self.steps + self.rejected_steps
    }

    #[inline]
    fn change(&mut self, kind: Kind, number: u64) {
        match kind {
            Kind::Steps => self.steps += number,
            Kind::Rejected => self.rejected_steps += number,
            Kind::Iterations => self.newton_iterations += number,
            Kind::Events => self.events += number,
        }
    }

    /// What is left of this without the other.
    #[inline]
    fn without(&self, other: &Self) -> Self {
        Self {
            steps: self.steps.saturating_sub(other.steps),
            rejected_steps: self.rejected_steps.saturating_sub(other.rejected_steps),
            newton_iterations: self.newton_iterations.saturating_sub(other.newton_iterations),
            events: self.events.saturating_sub(other.events),
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Steps,
    Rejected,
    Iterations,
    Events,
}

/// What a run did because of one component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentProfile {
    /// The component; the name of the model for the outermost.
    pub component: String,
    /// The work it is to blame for.
    pub work: Work,
    /// Its conditions that caused events, the most frequent first. Several can
    /// be involved in one event.
    pub conditions: Vec<EventSource>,
    /// Its variables whose errors decided the length of steps or that kept
    /// Newton's method busy, with the number of times, the most frequent first.
    pub variables: Vec<(String, u64)>,
}

/// Which components a run spent its work on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunProfile {
    /// Every component that is to blame for something. The one behind the most
    /// steps comes first.
    pub components: Vec<ComponentProfile>,
    /// What belongs to no component: limits of steps and events from outside.
    pub other: Work,
}

impl RunProfile {
    /// The components that caused events, the one behind the most first.
    #[must_use]
    #[inline]
    pub fn by_events(&self) -> Vec<&ComponentProfile> {
        let mut list: Vec<&ComponentProfile> =
            self.components.iter().filter(|own| own.work.events > 0).collect();
        list.sort_by_key(|own| std::cmp::Reverse(own.work.events));
        list
    }
}

/// How many components and conditions are written out.
const LISTED: usize = 10;

impl RunProfile {
    /// Writes a line for each of the ten components behind the most steps.
    #[inline]
    pub(crate) fn write_work(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let row = |name: &str, work: &Work| {
            let Work { steps, rejected_steps, newton_iterations, events } = work;
            format!("{steps:>10}{rejected_steps:>10}{newton_iterations:>12}{events:>10}  {name}")
        };
        writeln!(
            f,
            "{:>10}{:>10}{:>12}{:>10}  component",
            "steps", "rejected", "iterations", "events"
        )?;
        for own in self.components.iter().take(LISTED) {
            writeln!(f, "{}", row(&format!("`{}`", own.component), &own.work))?;
        }
        if self.components.len() > LISTED {
            let mut rest = Work::default();
            for own in &self.components[LISTED..] {
                rest.steps += own.work.steps;
                rest.rejected_steps += own.work.rejected_steps;
                rest.newton_iterations += own.work.newton_iterations;
                rest.events += own.work.events;
            }
            let name = format!("{} more components", self.components.len() - LISTED);
            writeln!(f, "{}", row(&name, &rest))?;
        }
        writeln!(f, "{}", row("limits, and events from outside", &self.other))
    }
}

/// Writes a table with the ten components behind the most steps, and the ten
/// conditions behind the most events, those of the component with the most
/// events first.
impl fmt::Display for RunProfile {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write_work(f)?;
        let conditions: Vec<&EventSource> =
            self.by_events().into_iter().flat_map(|own| &own.conditions).collect();
        if !conditions.is_empty() {
            writeln!(f, "causes of events:")?;
        }
        for EventSource { description, component, origin, count } in
            conditions.into_iter().take(LISTED)
        {
            writeln!(f, "  {count} x {description} in `{component}` ({origin})")?;
        }
        Ok(())
    }
}

impl Simulator {
    /// Notes from now on which components the work belongs to. This costs a
    /// little time and does not change results.
    pub fn enable_profile(&mut self) {
        self.counts.shared.get_or_insert_default();
        for (plan, factors) in &mut self.plans {
            factors.blame.get_or_insert_with(|| vec![0; plan.unknowns.len()]);
        }
    }

    pub(crate) fn culprit(&self, symbol: Option<&SymbolId>) -> Option<Culprit> {
        let system = self.state.system.as_ref()?;
        symbol.map(|id| Culprit::Variable(system.symbol(*id).variable.index()))
    }

    /// Notes a step that was thrown away.
    pub(crate) fn count_rejected(&mut self, problem: &Diverged) {
        let culprit = self.culprit(problem.unknowns.first());
        if let Some(shared) = &mut self.counts.shared {
            shared.reject(culprit);
        }
    }

    /// Whom a step belongs to unless a limit has cut it short. `values` are its
    /// result, which is not part of the history yet, and `error` is the part
    /// of the allowed error that it made.
    pub(crate) fn step_culprit(
        &self,
        limited: bool,
        end: f64,
        values: &[f64],
        error: f64,
    ) -> Option<Culprit> {
        let shared = self.counts.shared.as_ref().filter(|_| !limited)?;
        // Twice the length would do as well, so the length still recovers.
        let power = i32::try_from(self.state.order + 1).unwrap_or(i32::MAX);
        let easy = self.state.hold == 0 && 2.0 * error < 0.5_f64.powi(power);
        if self.state.growing || easy {
            return shared.recovering();
        }
        self.culprit(self.worst(end, values).first())
    }

    /// The name of a variable, or that of the wave it is a part of.
    #[inline]
    pub(crate) fn profiled(&self, variable: usize) -> String {
        let name = &self.model.model().variables[variable].name;
        let id = VariableId::from_index(u32::try_from(variable).unwrap_or(u32::MAX));
        let wave = self.model.phasors().and_then(|phasors| phasors.original_name(id, name));
        wave.unwrap_or_else(|| name.clone())
    }

    /// Which components the work since the start belongs to, or `None` unless
    /// [`enable_profile`](Self::enable_profile) was called before.
    #[must_use]
    #[inline]
    pub fn profile(&self) -> Option<RunProfile> {
        self.counts.shared.as_ref()?;
        Some(self.profile_of(&self.ledger()))
    }

    /// What was counted so far. It only has shares if somebody asked for a
    /// profile.
    #[inline]
    pub(crate) fn ledger(&self) -> Ledger {
        let mut iterations = Shares::new();
        for (plan, factors) in &self.plans {
            for (id, count) in plan.unknowns.iter().zip(factors.blame.iter().flatten()) {
                if *count > 0 {
                    let variable = plan.system.symbol(*id).variable.index();
                    add(&mut iterations, Some(Culprit::Variable(variable)), *count);
                }
            }
        }
        let total = self.statistics();
        Ledger {
            shared: self.counts.shared.clone().unwrap_or_default(),
            iterations,
            sources: self.counts.sources.clone(),
            failures: self.counts.failures.clone(),
            total: Work {
                steps: total.steps,
                rejected_steps: total.rejected_steps,
                newton_iterations: total.newton_iterations,
                events: total.events,
            },
        }
    }

    #[inline]
    pub(crate) fn profile_of(&self, ledger: &Ledger) -> RunProfile {
        let model = self.model.model();
        let shared = &ledger.shared;
        let mut found: BTreeMap<String, ComponentProfile> = BTreeMap::new();
        let mut all = Work::default();
        for (kind, shares) in [
            (Kind::Steps, &shared.steps),
            (Kind::Rejected, &shared.rejected),
            (Kind::Iterations, &ledger.iterations),
            (Kind::Events, &shared.events),
        ] {
            for (culprit, number) in shares {
                let variable = match culprit {
                    Culprit::Source(_) => None,
                    Culprit::Variable(k) => Some(self.profiled(*k)),
                };
                let owner = match culprit {
                    Culprit::Source(source) => self.describe_source(*source).1,
                    Culprit::Variable(k) => model.component_of(&self.profiled(*k)),
                };
                let own = entry(&mut found, &owner);
                own.work.change(kind, *number);
                all.change(kind, *number);
                if let Some(name) = variable {
                    match own.variables.iter_mut().find(|(other, _)| *other == name) {
                        Some((_, count)) => *count += number,
                        None => own.variables.push((name, *number)),
                    }
                }
            }
        }
        for source in self.sources_of(&ledger.sources) {
            entry(&mut found, &source.component).conditions.push(source);
        }
        let mut components: Vec<ComponentProfile> = found.into_values().collect();
        for own in &mut components {
            for (name, _) in own.variables.iter_mut().filter(|(name, _)| name.contains('#')) {
                *name = model.in_words(name).replace('`', "");
            }
            largest_first(&mut own.variables, |(_, count)| *count);
        }
        let rank = |own: &ComponentProfile| {
            (own.work.attempts(), own.work.events, own.work.newton_iterations)
        };
        components.sort_by_key(|own| std::cmp::Reverse(rank(own)));
        RunProfile { components, other: ledger.total.without(&all) }
    }
}

#[inline]
fn entry<'a>(
    found: &'a mut BTreeMap<String, ComponentProfile>,
    name: &str,
) -> &'a mut ComponentProfile {
    found.entry(name.to_owned()).or_insert_with(|| ComponentProfile {
        component: name.to_owned(),
        work: Work::default(),
        conditions: Vec::new(),
        variables: Vec::new(),
    })
}
