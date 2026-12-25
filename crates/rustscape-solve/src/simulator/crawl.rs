//! Finds out that a run would never end.
//!
//! A source with a tiny period, or a bound of zero for the step, needs so many
//! steps that nobody can wait for them. Each of them succeeds, so only their
//! number shows it.

use std::collections::BTreeMap;

use rustscape_compile::SymbolId;
use rustscape_ir::Diagnostic;

use super::{Outcome, Simulator};
use crate::count::Counted;
use crate::diagnose::{blame_symbols, largest};
use crate::integrate::interpolation;

/// How many steps are looked at together. The short ones after a start or an
/// event are far fewer.
const WINDOW: u32 = 10_000;

/// Steps with fewer digits than this many times the shortest one lead nowhere,
/// wherever the run ends.
const DIGITS: f64 = 4.0;

/// A run that needs more steps than this does not end while somebody waits.
const PATIENCE: f64 = 1e11;

/// How many groups of steps in a row must be too short. Something quick may well
/// happen once in a long run.
const REPEATS: u32 = 10;

/// A run is given up if the product of the short steps in a row and of those
/// still needed is above this. Many steps for a tiny part of the run can be a
/// quick beginning of something slow, such as a converter that runs for a second
/// before days of rest. The more of them follow each other, the less likely.
const HOPELESS: f64 = 1e19;

/// Where the last steps began.
#[derive(Debug, Default)]
pub(super) struct Crawl {
    time: f64,
    steps: u64,
    events: u64,
    sources: BTreeMap<Counted, u64>,
    /// Whether the run is meant to reach the time that steps are asked for, and
    /// nothing in the model can end it earlier.
    pub aims: bool,
    /// How many groups of steps in a row were too short for this.
    short: u32,
    /// How many were at the limit of what changes the time.
    lost: u32,
}

impl Simulator {
    /// Whether only its time ends a run.
    pub(super) fn cannot_stop(&self) -> bool {
        !self.companion.as_ref().is_some_and(|companion| companion.can_stop())
            && self.model.runtime().events.iter().all(|event| event.stop.is_none())
    }

    fn mark_progress(&mut self) {
        self.crawl.time = self.state.time;
        self.crawl.steps = self.counts.steps;
        self.crawl.events = self.counts.events;
        self.crawl.sources.clone_from(&self.counts.sources);
    }

    /// Fails if the last steps were so short that a run up to `limit` has no end.
    pub(super) fn check_progress(&mut self, limit: f64) -> Outcome<()> {
        let now = self.state.time;
        if self.counts.steps < self.crawl.steps || now < self.crawl.time {
            // The run began again or went back.
            self.mark_progress();
            (self.crawl.short, self.crawl.lost) = (0, 0);
        }
        if self.counts.steps - self.crawl.steps < u64::from(WINDOW)
            || self.settings.fixed_step.is_some()
        {
            return Ok(());
        }
        let mean = (now - self.crawl.time) / f64::from(WINDOW);
        let needed = (limit - now) / mean;
        let count = |yes: bool, before: u32| if yes { before.saturating_add(1) } else { 0 };
        let smallest = self.smallest_step(limit);
        let lost = mean < DIGITS * smallest && needed > f64::from(WINDOW);
        self.crawl.lost = count(lost, self.crawl.lost);
        self.crawl.short = count(self.crawl.aims && needed > PATIENCE, self.crawl.short);
        // Nothing gets better while the model asks for no progress at all.
        let refused = lost && self.least_bound().is_some_and(|(bound, _)| bound <= smallest);
        let made = f64::from(self.crawl.short) * f64::from(WINDOW);
        let short = self.crawl.short >= REPEATS && made * needed > HOPELESS;
        if !refused && self.crawl.lost < REPEATS && !short {
            self.mark_progress();
            return Ok(());
        }
        let text = format!(
            "the simulation cannot reach {limit:?} s; at {now:e} s its steps are only {mean:.1e} s \
             long, and about {needed:.0e} more would be needed"
        );
        let message = self.blame_crawl(Diagnostic::error("too-many-steps", text), mean);
        // Whoever removes the cause can go on.
        self.mark_progress();
        (self.crawl.short, self.crawl.lost) = (0, 0);
        Err(vec![message])
    }

    /// Names what keeps the steps so short.
    fn blame_crawl(&self, message: Diagnostic, mean: f64) -> Diagnostic {
        if let Some((bound, origin)) = self.least_bound().filter(|(bound, _)| *bound <= 2.0 * mean)
        {
            return message
                .at(&origin, format!("the model allows no step above {bound:?} s here"))
                .help("a bound on the step must leave some progress");
        }
        let events = self.counts.events - self.crawl.events;
        if events > u64::from(WINDOW / 50) {
            let before = |source: &Counted| self.crawl.sources.get(source).copied().unwrap_or(0);
            let new = self.counts.sources.iter();
            let new = new.map(|(source, count)| (*source, count.saturating_sub(before(source))));
            let most = new.max_by_key(|(source, count)| (*count, std::cmp::Reverse(*source)));
            let message = message.help(
                "something that repeats so quickly needs an average instead, or a much shorter run",
            );
            let Some((source, count)) = most.filter(|(_, count)| *count > 0) else {
                return message;
            };
            let (description, component, origin) = self.describe_source(source);
            let label =
                format!("{description} in `{component}` changed {count} times in {WINDOW} steps");
            return message.at(&origin, label);
        }
        let system = &self.plan(self.current()).system;
        blame_symbols(message, self.model.model(), system, &self.restless())
            .help("simulate a shorter time, or replace what changes so quickly by its average")
    }

    /// The symbols that bent the most in the last steps.
    fn restless(&self) -> Vec<SymbolId> {
        let plan = self.plan(self.current());
        let history = &self.state.history;
        let Some(last) = history.points.front() else { return Vec::new() };
        let times: Vec<f64> = history.points.iter().skip(1).take(2).map(|past| past.time).collect();
        let (guess, _) = interpolation(&times, last.time);
        let bends = plan.controlled.iter().map(|&(symbol, _)| {
            let earlier = guess.iter().zip(history.points.iter().skip(1));
            let expected: f64 = earlier.map(|(weight, past)| weight * past.values[symbol]).sum();
            let value = last.values[symbol];
            (value - expected) / self.tolerance(plan, symbol, value)
        });
        let found = largest(bends);
        found.into_iter().map(|k| plan.system.symbol_at(plan.controlled[k].0)).collect()
    }
}
