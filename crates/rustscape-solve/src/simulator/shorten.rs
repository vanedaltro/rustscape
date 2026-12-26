//! Ends steps of a fixed length at events.
//!
//! Between the ends of a step, values are taken from a polynomial. Steps that are
//! chosen by their error are short enough for that. One of a fixed length is not:
//! its equations hold at its end, where the conditions are still those of its
//! start. Beyond an edge of a source, a ramp then goes on for the whole step, and
//! what it does there reaches back to the moment of the event through the
//! polynomial. So the step is made again with the event at its end.

use super::search::Found;
use super::{Simulator, State};

/// How far the event may be from the end, as a part of the step. The error of
/// this is as small a part of that of the step itself.
const CLOSE: f64 = 1e-3;

/// How much farther each attempt goes than the last one while the event is
/// always just missed.
const STRIDE: f64 = 8.0;

/// The most attempts. The range shrinks quickly, so that this is never reached
/// unless conditions depend on the length of the step at random.
const MOST: u32 = 60;

/// The search for the length of one step.
pub(super) struct Hunt {
    start: f64,
    /// No attempt is made shorter than this, because derivatives in it would
    /// consist of rounding.
    least: f64,
    /// The latest end without an event before it.
    low: f64,
    /// The earliest end after an event, if there is one.
    high: Option<f64>,
    /// How far beyond `low` to look next. The first guess is good, but the event
    /// can be a little later.
    ahead: f64,
    attempts: u32,
    /// What each attempt starts from, or `None` if the step stays as it is.
    before: Option<State>,
}

/// The time at which a step should end instead.
pub(super) struct Sooner(pub f64);

impl Hunt {
    /// Where the step should end instead of at `end`, or `None` if it is good as
    /// it is. `event` is the time of the first event in it.
    fn next(&mut self, end: f64, event: Option<f64>) -> Option<f64> {
        self.attempts += 1;
        let close = CLOSE * (end - self.start);
        let Some(time) = event else {
            // Without any event so far, there is nothing to look for. One that
            // comes at once is left to the next step.
            let high = self.high.filter(|high| high - end > close)?;
            self.low = end;
            self.ahead = (STRIDE * self.ahead).max(0.5 * close);
            return self.go(f64::midpoint(end, high).min(end + self.ahead));
        };
        // An event can come at once, as at an edge that takes less than `least`.
        // What follows it must not go on for the whole step either.
        let time = time.max(self.start + self.least);
        if end - time <= close {
            return None;
        }
        self.high = Some(end);
        let direct = time > self.low && !self.attempts.is_multiple_of(3);
        self.go(if direct { time } else { f64::midpoint(self.low, end) })
    }

    fn go(&self, end: f64) -> Option<f64> {
        // Two times can be so close that there is nothing between them.
        (self.attempts < MOST && end > self.low).then_some(end)
    }
}

impl Simulator {
    /// Prepares to look for the end of the next step, which is not made shorter
    /// than `least`.
    pub(super) fn hunt(&self, least: f64) -> Hunt {
        // Only a step of a fixed length can have to be repeated.
        let repeats = self.settings.fixed_step.is_some() && self.can_have_events();
        let before = repeats.then(|| self.state.clone());
        let start = self.state.time;
        Hunt { start, least, low: start, high: None, ahead: 0.0, attempts: 0, before }
    }

    /// Looks for the first event in the step just made. If it is too far from
    /// the end of a step of a fixed length, returns to the start of the step.
    pub(super) fn find_event(
        &mut self,
        start: f64,
        hunt: &mut Hunt,
    ) -> Result<Option<Found>, Sooner> {
        let end = self.state.time;
        // Conditions that become false on the way are noted.
        let mut truth = self.state.truth.clone();
        let watching = self.can_have_events();
        let found = if watching { self.first_event(start, &mut truth) } else { None };
        if hunt.before.is_some()
            && let Some(sooner) = hunt.next(end, found.as_ref().map(|(time, _)| *time))
            && let Some(before) = &hunt.before
        {
            self.state = before.clone();
            return Err(Sooner(sooner));
        }
        self.state.truth = truth;
        Ok(found)
    }
}
