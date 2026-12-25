//! What models ask of a run: timers, the kind of analysis, bounds on steps,
//! and its end.

use rustscape_compile::CompiledModel;
use rustscape_ir::{Diagnostic, ExprId, Origin, Phase, Stop, Trigger};

use crate::simulator::{Outcome, Simulator};
use crate::tape::Tape;

/// What a run is for. Models can ask for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Analysis {
    /// Only an operating point.
    OperatingPoint,
    /// A simulation in time.
    #[default]
    Transient,
    /// A small-signal analysis around an operating point.
    Frequency,
    /// A noise analysis around an operating point.
    Noise,
}

impl Analysis {
    /// The phase while the start is searched for.
    fn first(self) -> Phase {
        match self {
            Self::OperatingPoint => Phase::OperatingPoint,
            Self::Transient => Phase::TransientStart,
            Self::Frequency => Phase::FrequencyPoint,
            Self::Noise => Phase::NoisePoint,
        }
    }

    /// The phase after the start.
    fn second(self) -> Phase {
        match self {
            Self::OperatingPoint => Phase::OperatingPoint,
            Self::Transient => Phase::Transient,
            Self::Frequency => Phase::Frequency,
            Self::Noise => Phase::Noise,
        }
    }
}

/// How a run stands to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// It goes on.
    Ahead,
    /// The end is about to be handled.
    Now,
    /// It is over.
    Over,
}

/// Times and spans that models give.
pub(crate) struct Clocks {
    /// First time and period of each timer. The period is zero if there is
    /// none.
    timers: Tape,
    /// Where each timer was written.
    places: Vec<Origin>,
    bounds: Tape,
}

impl Clocks {
    pub fn new(model: &CompiledModel) -> Self {
        let runtime = model.runtime();
        let mut graph = model.graph().clone();
        let zero = graph.constant(0.0);
        let (mut timers, mut places) = (Vec::new(), Vec::new());
        for event in &runtime.events {
            timers_in(&event.trigger, zero, &mut timers);
            places.resize(timers.len() / 2, event.origin.clone());
        }
        let bounds: Vec<ExprId> = runtime.step_bounds.iter().map(|(bound, _)| *bound).collect();
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        let tape = |roots: &[ExprId]| Tape::new(&graph, roots, symbols, parameters, &[]);
        Self { timers: tape(&timers), places, bounds: tape(&bounds) }
    }
}

fn timers_in(trigger: &Trigger, zero: ExprId, list: &mut Vec<ExprId>) {
    match trigger {
        Trigger::Timer(first, period) => list.extend([*first, period.unwrap_or(zero)]),
        Trigger::Any(items) | Trigger::All(items) => {
            for item in items {
                timers_in(item, zero, list);
            }
        }
        Trigger::While(trigger, _) => timers_in(trigger, zero, list),
        Trigger::Unless(yes, no) => {
            timers_in(yes, zero, list);
            timers_in(no, zero, list);
        }
        Trigger::Start
        | Trigger::BecomesTrue(_)
        | Trigger::Crosses(_)
        | Trigger::End
        | Trigger::Point => {}
    }
}

/// How far apart two times are that count as the same.
fn slack(time: f64) -> f64 {
    8.0 * f64::EPSILON * time.abs()
}

/// The next time of a timer, not before `now`, or after it unless `inclusive`.
fn next_time(first: f64, period: f64, now: f64, inclusive: bool) -> f64 {
    let late = |time: f64| {
        if inclusive { time >= now - slack(now) } else { time > now + slack(now) }
    };
    if late(first) {
        return first;
    }
    if !(first.is_finite() && period > 0.0 && period.is_finite()) {
        return f64::INFINITY;
    }
    let mut count = ((now - first) / period).floor().max(0.0);
    // At most two more, unless the period is lost in rounding.
    for _ in 0..4 {
        let time = first + count * period;
        if late(time) {
            return time;
        }
        count += 1.0;
    }
    f64::INFINITY
}

impl Simulator {
    /// Says what the run is for, so that the model can ask. It takes effect at
    /// the next start. Without this, it is a simulation in time.
    pub fn set_analysis(&mut self, analysis: Analysis) {
        self.analysis = analysis;
    }

    fn set_phase(&mut self, phase: Phase) {
        for symbol in &self.model.runtime().phases {
            self.state.values[symbol.index()] = phase.code();
        }
    }

    pub(crate) fn begin_phase(&mut self) {
        self.set_phase(self.analysis.first());
    }

    /// After the start of a simulation in time, conditions may change that only
    /// hold for its operating point.
    pub(crate) fn end_start_phase(&mut self) {
        if self.analysis == Analysis::Transient && !self.model.runtime().phases.is_empty() {
            self.set_phase(self.analysis.second());
            self.state.disturbed = true;
        }
    }

    /// Goes on from an operating point to the small-signal analysis that was
    /// set with [`Simulator::set_analysis`]. This matters only for models that
    /// ask for the kind of analysis. States keep their values.
    ///
    /// # Errors
    ///
    /// Fails if the run has not started, or no solution can be found.
    pub fn enter_small_signals(&mut self) -> Outcome<()> {
        if !self.state.started {
            let text = "a small-signal analysis needs an operating point first";
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        }
        if self.model.runtime().phases.is_empty() {
            return Ok(());
        }
        self.set_phase(self.analysis.second());
        self.handle_event(None)
    }

    // --- Timers

    /// Looks up when timers are due next.
    pub(crate) fn set_timers(&mut self, inclusive: bool) {
        if self.clocks.timers.is_empty() {
            return;
        }
        let now = self.state.time;
        let times = self.run_base(&self.clocks.timers, now, &self.state.values);
        let next = |[first, period]: &[f64; 2]| next_time(*first, *period, now, inclusive);
        self.state.timers = times.as_chunks().0.iter().map(next).collect();
    }

    /// The next time at which a timer is due.
    pub(crate) fn timer_horizon(&mut self) -> Outcome<f64> {
        if self.clocks.timers.is_empty() {
            return Ok(f64::INFINITY);
        }
        self.set_timers(false);
        let now = self.state.time;
        let times = self.run_base(&self.clocks.timers, now, &self.state.values);
        for ([first, period], origin) in times.as_chunks().0.iter().zip(&self.clocks.places) {
            let short = *period > 0.0 && *period <= 4.0 * slack(now).max(slack(*first));
            if first.is_nan() || period.is_nan() || short {
                let text = format!(
                    "a timer that begins at {first} s with a period of {period} s cannot go on at \
                     {now} s"
                );
                return Err(vec![
                    Diagnostic::error("invalid-timer", text)
                        .at(origin, "this event")
                        .help("the period must be long enough to change the time"),
                ]);
            }
        }
        Ok(self.state.timers.iter().copied().fold(f64::INFINITY, f64::min))
    }

    pub(crate) fn timer_is_due(&self) -> bool {
        let now = self.state.time;
        self.state.timers.iter().any(|time| *time <= now + slack(now))
    }

    /// Which timers are due now. They are used up by this.
    pub(crate) fn take_timers(&mut self) -> Vec<bool> {
        let now = self.state.time;
        let take = |time: &mut f64| {
            let due = *time <= now + slack(now);
            if due {
                *time = f64::INFINITY;
            }
            due
        };
        self.state.timers.iter_mut().map(take).collect()
    }

    // --- Steps

    /// The smallest bound on the step now, and where it was written.
    pub(crate) fn least_bound(&self) -> Option<(f64, Origin)> {
        let values = self.run_base(&self.clocks.bounds, self.state.time, &self.state.values);
        let bounds = values.into_iter().zip(&self.model.runtime().step_bounds);
        let least = bounds.min_by(|(a, _), (b, _)| a.total_cmp(b))?;
        Some((least.0, least.1.1.clone()))
    }

    /// The longest step that the model allows now.
    pub(crate) fn step_bound(&self) -> Outcome<f64> {
        if self.clocks.bounds.is_empty() {
            return Ok(f64::INFINITY);
        }
        let values = self.run_base(&self.clocks.bounds, self.state.time, &self.state.values);
        let mut least = f64::INFINITY;
        for (value, (_, origin)) in values.into_iter().zip(&self.model.runtime().step_bounds) {
            if value.is_nan() || value < 0.0 {
                let time = self.state.time;
                let text = format!("the bound on the step is {value} s at {time} s");
                return Err(vec![
                    Diagnostic::error("invalid-step", text)
                        .at(origin, "asked for here")
                        .help("a bound must be zero or more"),
                ]);
            }
            least = least.min(value);
        }
        Ok(least)
    }

    // --- The end

    /// Lets everything happen that the model does at the end. The run is over
    /// then, and advances no further. Calling this again does nothing.
    ///
    /// # Errors
    ///
    /// Fails if the run has not started, or the values after the end events cannot be found.
    pub fn finish(&mut self) -> Outcome<()> {
        if !self.state.started {
            let text = "a run that has not started cannot end";
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        }
        if self.state.end == End::Over {
            return Ok(());
        }
        if self.model.runtime().events.iter().any(|event| has_end(&event.trigger)) {
            self.state.end = End::Now;
            self.handle_event(None)?;
            self.check_now();
        }
        self.state.end = End::Over;
        // What the end events ask for comes too late.
        self.state.stop = None;
        Ok(())
    }

    /// Ends the run if the model wants that.
    pub(crate) fn finish_if_asked(&mut self) -> Outcome<()> {
        if self.state.stop == Some(Stop::Finish) { self.finish() } else { Ok(()) }
    }

    /// Whether the run is over: the model stopped it, or it was finished.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.state.end == End::Over
    }
}

fn has_end(trigger: &Trigger) -> bool {
    match trigger {
        Trigger::End => true,
        Trigger::Any(items) | Trigger::All(items) => items.iter().any(has_end),
        Trigger::While(trigger, _) => has_end(trigger),
        Trigger::Unless(yes, no) => has_end(yes) || has_end(no),
        Trigger::Start
        | Trigger::BecomesTrue(_)
        | Trigger::Crosses(_)
        | Trigger::Timer(..)
        | Trigger::Point => false,
    }
}

#[cfg(test)]
mod tests {
    use super::next_time;

    #[test]
    fn timers_never_repeat_a_moment() {
        assert_eq!(next_time(0.5, 0.0, 0.0, false).to_bits(), 0.5_f64.to_bits());
        assert!(next_time(0.5, 0.0, 0.5, false).is_infinite());
        assert_eq!(next_time(0.5, 0.0, 0.5, true).to_bits(), 0.5_f64.to_bits());
        let (mut now, mut count) = (0.0, 0);
        while now < 1.0 - 1e-12 {
            let next = next_time(0.0, 0.1, now, false);
            assert!(next > now && next - now < 0.1 + 1e-12);
            now = next;
            count += 1;
        }
        assert_eq!(count, 10);
        // A period far below the resolution of time ends the timer.
        assert!(next_time(0.0, 1e-30, 1.0, false).is_infinite());
        assert!(next_time(f64::NAN, 1.0, 1.0, false).is_infinite());
    }
}
