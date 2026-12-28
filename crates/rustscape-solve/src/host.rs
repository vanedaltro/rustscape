//! What the host program supplies: functions in the equations, and inputs as
//! functions of time.

use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Diagnostic, HostError, HostId};

use crate::companion::Failure;
use crate::simulator::{Outcome, Simulator};

/// Evaluates the host functions of a model for some arguments at a time in
/// seconds.
///
/// If one fails, the step that needed it is taken back, and the run stops with
/// the reason. The function is not called again before the next attempt.
pub type HostFunctions = Arc<dyn Fn(HostId, &[f64], f64) -> Result<f64, HostError> + Send + Sync>;

/// A function of the time in seconds that can fail.
pub type TimeFunction = Arc<dyn Fn(f64) -> Result<f64, HostError> + Send + Sync>;

/// An input as a function of time, in SI units.
///
/// Its result must depend on nothing but the time, because the solver also asks
/// for times that it visits again or does not reach.
#[derive(Clone)]
pub struct InputFunction {
    value: TimeFunction,
    rate: Option<TimeFunction>,
    timing: Timing,
}

/// When a function is asked for a value.
#[derive(Clone)]
enum Timing {
    Continuous,
    /// At multiples of this time from the start.
    Every(f64),
    /// At the start and at these times, which increase.
    At(Arc<[f64]>),
}

impl InputFunction {
    /// Asks for a value at the start and then at multiples of `interval`, in
    /// seconds from there. The input keeps each value until the next one.
    #[must_use]
    pub fn sampled(interval: f64, value: TimeFunction) -> Self {
        Self { value, rate: None, timing: Timing::Every(interval) }
    }

    /// Asks for a value wherever the solver needs one. The function must change
    /// smoothly: a jump is not noticed as an event and costs many short steps.
    #[must_use]
    pub fn continuous(value: TimeFunction) -> Self {
        Self { value, rate: None, timing: Timing::Continuous }
    }

    /// Joins points by straight lines, as for something that was measured. Each point
    /// has a time in seconds and a value. Before the first and after the last one, the
    /// input keeps their values. Two points with the same time are a jump.
    ///
    /// Steps end at the points, so that nothing between them is missed. The rate of
    /// change is known too.
    ///
    /// # Errors
    ///
    /// Fails if there are no points, a number is not finite, or times decrease.
    pub fn through(points: &[(f64, f64)]) -> Result<Self, Diagnostic> {
        let wrong = |text: String| Err(Diagnostic::error("invalid-setting", text));
        if points.is_empty() {
            return wrong("an input needs at least one point".to_owned());
        }
        if let Some((time, value)) = points.iter().find(|(t, x)| !(t.is_finite() && x.is_finite()))
        {
            return wrong(format!("a point of an input is not finite: {value} at {time} s"));
        }
        if let Some(pair) = points.windows(2).find(|pair| pair[1].0 < pair[0].0) {
            let (time, last) = (pair[1].0, pair[0].0);
            return wrong(format!("a point of an input at {time} s follows one at {last} s"));
        }
        let corners = corners(points);
        let times: Arc<[f64]> = corners.iter().map(|corner| corner.time).collect();
        let corners: Arc<[Corner]> = corners.into();
        // The last corner that is not after a time. At a corner, rounding must not lead
        // to the line before it.
        let place = |corners: &[Corner], time: f64| {
            let after = corners.partition_point(|corner| reached(corner.time, time));
            corners[after.saturating_sub(1)]
        };
        let lines = Arc::clone(&corners);
        let value = move |time: f64| {
            let from = place(&lines, time);
            Ok(from.value + from.rate * (time - from.time).max(0.0))
        };
        let rate = move |time: f64| {
            let from = place(&corners, time);
            Ok(if reached(from.time, time) { from.rate } else { 0.0 })
        };
        Ok(Self { value: Arc::new(value), rate: Some(Arc::new(rate)), timing: Timing::At(times) })
    }

    /// The time between samples, if they are regular.
    fn interval(&self) -> Option<f64> {
        match self.timing {
            Timing::Every(interval) => Some(interval),
            _ => None,
        }
    }

    fn is_continuous(&self) -> bool {
        matches!(self.timing, Timing::Continuous)
    }

    /// Supplies the rate of change for each second. A sampled input then grows
    /// at this rate from its last value.
    #[must_use]
    pub fn with_rate(mut self, rate: TimeFunction) -> Self {
        self.rate = Some(rate);
        self
    }

    /// The same input moved by a constant amount.
    #[must_use]
    pub fn shifted(mut self, amount: f64) -> Self {
        let value = self.value;
        self.value = Arc::new(move |time| Ok(value(time)? + amount));
        self
    }
}

impl fmt::Debug for InputFunction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let points = match &self.timing {
            Timing::At(times) => Some(times.len()),
            _ => None,
        };
        f.debug_struct("InputFunction")
            .field("interval", &self.interval())
            .field("points", &points)
            .field("has_rate", &self.rate.is_some())
            .finish_non_exhaustive()
    }
}

/// A point from which an input grows at a constant rate.
#[derive(Debug, Clone, Copy)]
struct Corner {
    time: f64,
    value: f64,
    rate: f64,
}

/// The points at which the rate or the value of a line through points changes.
fn corners(points: &[(f64, f64)]) -> Vec<Corner> {
    let mut found: Vec<Corner> = Vec::new();
    for (k, &(time, value)) in points.iter().enumerate() {
        let next = points.get(k + 1);
        // Of several points with one time, the last one counts from there on.
        if next.is_some_and(|next| next.0 <= time) {
            continue;
        }
        let rate = next.map_or(0.0, |next| (next.1 - value) / (next.0 - time));
        // So close together that the rate has no number: this is a jump.
        let rate = if rate.is_finite() { rate } else { 0.0 };
        let goes_on = found.last().is_some_and(|last| {
            // Exactly the same value for a while, as sensors often give.
            last.rate == 0.0 && rate == 0.0 && last.value.to_bits() == value.to_bits()
        });
        if !goes_on {
            found.push(Corner { time, value, rate });
        }
    }
    found
}

/// Remembers the first failure of something that the host supplies. From then
/// on nothing is asked of it, and results are not numbers.
#[derive(Debug, Default)]
pub(crate) struct Faults {
    failed: AtomicBool,
    first: Mutex<Option<Diagnostic>>,
}

impl Faults {
    fn record(&self, message: Diagnostic) {
        let mut first = self.first.lock().unwrap_or_else(PoisonError::into_inner);
        first.get_or_insert(message);
        self.failed.store(true, Ordering::Relaxed);
    }

    fn ask(&self, name: &str, time: f64, call: impl FnOnce() -> Result<f64, HostError>) -> f64 {
        if self.failed.load(Ordering::Relaxed) {
            return f64::NAN;
        }
        call().unwrap_or_else(|error| {
            let complete = Failure::within(&error).map(|own| own.caused_by(error.clone(), time));
            if let Some(message) = complete {
                self.record(message);
                return f64::NAN;
            }
            let text = format!("the function `{name}` failed at {time} s: {}", error.message());
            self.record(Diagnostic::error("host-function-failed", text).caused_by(error, time));
            f64::NAN
        })
    }

    /// Like `ask`, for a function that must give a finite number.
    fn ask_number(&self, name: &str, time: f64, function: &TimeFunction) -> f64 {
        let value = self.ask(name, time, || function(time));
        self.expect_finite(name, time, value);
        value
    }

    fn expect_finite(&self, name: &str, time: f64, value: f64) {
        if !value.is_finite() && !self.failed.load(Ordering::Relaxed) {
            let text =
                format!("the function `{name}` gave {value} at {time} s, not a finite number");
            self.record(Diagnostic::error("invalid-value", text));
        }
    }

    pub fn clear(&self) {
        let _ = self.check();
    }

    /// Fails with the first failure since the last call.
    pub fn check(&self) -> Outcome<()> {
        if !self.failed.swap(false, Ordering::Relaxed) {
            return Ok(());
        }
        let first = self.first.lock().unwrap_or_else(PoisonError::into_inner).take();
        first.map_or(Ok(()), |message| Err(vec![message]))
    }
}

/// Evaluates host functions in the form that the equations need.
type Evaluate = Box<dyn Fn(HostId, &[f64]) -> f64 + Send + Sync>;

/// The host functions of one run.
pub(crate) struct Caller {
    evaluate: Evaluate,
    /// The time that is being computed, as bits.
    time: Arc<AtomicU64>,
}

impl Caller {
    pub fn new(functions: HostFunctions, names: Vec<String>, faults: Arc<Faults>) -> Self {
        let time = Arc::new(AtomicU64::new(0));
        let own = Arc::clone(&time);
        let evaluate = move |id: HostId, arguments: &[f64]| {
            let time = f64::from_bits(own.load(Ordering::Relaxed));
            let name = names.get(id.index()).map_or("?", String::as_str);
            let value = faults.ask(name, time, || functions(id, arguments, time));
            // Without good arguments, the equations have failed and not the function.
            // What serves a unit or device of others has `#` in its name, and says
            // with such a value that it knows none for this place.
            if !name.contains('#') && arguments.iter().all(|own| own.is_finite()) {
                faults.expect_finite(name, time, value);
            }
            value
        };
        Self { evaluate: Box::new(evaluate), time }
    }

    /// The functions for a time. Only one time is computed at once.
    pub fn at(&self, time: f64) -> rustscape_compile::Host<'_> {
        self.time.store(time.to_bits(), Ordering::Relaxed);
        &*self.evaluate
    }
}

/// The value of an input as a function of time.
#[derive(Debug, Clone)]
pub(crate) struct Given {
    symbol: usize,
    value: f64,
    rate: f64,
    since: f64,
    function: Option<InputFunction>,
    /// The number of the next sample, as a whole number, or its time if samples are
    /// not regular. `None` if one is due now.
    next: Option<f64>,
}

impl Given {
    pub fn new(symbol: usize, value: f64) -> Self {
        Self { symbol, value, rate: 0.0, since: 0.0, function: None, next: None }
    }

    pub fn is(&self, symbol: usize) -> bool {
        self.symbol == symbol
    }

    pub fn symbol(&self) -> usize {
        self.symbol
    }

    pub fn follows_function(&self) -> bool {
        self.function.is_some()
    }

    /// Changes it to a value that grows at a constant rate from a time on.
    /// Returns whether this is a change.
    pub fn grow(&mut self, value: f64, rate: f64, time: f64) -> bool {
        let before = (self.value, self.rate, self.since);
        let was_driven = self.function.take().is_some();
        (self.value, self.rate, self.since) = (value, rate, time);
        was_driven || before != (value, rate, time)
    }

    /// The value at a time, if no function is involved.
    fn line(&self, time: f64) -> f64 {
        self.value + self.rate * (time - self.since)
    }

    fn continuous(&self) -> Option<&InputFunction> {
        self.function.as_ref().filter(|function| function.is_continuous())
    }

    /// A function that was set but not asked for its first sample yet.
    fn unasked(&self) -> Option<&InputFunction> {
        self.function.as_ref().filter(|own| !own.is_continuous() && self.next.is_none())
    }

    /// When the next sample is due.
    fn due(&self, begin: f64, now: f64) -> f64 {
        let Some(function) = &self.function else { return f64::INFINITY };
        match &function.timing {
            Timing::Continuous => f64::INFINITY,
            Timing::Every(interval) => self.next.map_or(now, |next| begin + next * interval),
            Timing::At(_) => self.next.unwrap_or(now),
        }
    }
}

/// The number of the first sample after a time.
fn number_after(begin: f64, now: f64, interval: f64) -> f64 {
    let mut number = ((now - begin) / interval).floor().max(0.0);
    while reached(begin + number * interval, now) {
        number = next_number(number);
    }
    number
}

/// The next whole number, or a higher one where numbers are no longer exact.
pub(crate) fn next_number(number: f64) -> f64 {
    (number + 1.0).max(number.next_up())
}

/// Whether a time has come, apart from rounding.
fn reached(time: f64, now: f64) -> bool {
    time - now <= 4.0 * f64::EPSILON * time.abs()
}

impl Simulator {
    /// Lets a function of time supply an input, until the input is set again.
    /// During a run it applies from the current time on.
    ///
    /// Snapshots contain the functions of their time.
    ///
    /// # Errors
    ///
    /// Fails if there is no such input or the interval is not positive.
    pub fn set_input_function(
        &mut self,
        name: &str,
        function: InputFunction,
    ) -> Result<(), Diagnostic> {
        if function.interval().is_some_and(|interval| !(interval.is_finite() && interval > 0.0)) {
            let text = format!("the time between samples of `{name}` must be positive");
            return Err(Diagnostic::error("invalid-setting", text));
        }
        let given = self.given_mut(name)?;
        given.next = None;
        given.function = Some(function);
        self.state.disturbed = true;
        Ok(())
    }

    /// Fails if a function of the host program failed while something was
    /// computed from the current values, such as [`Simulator::input`] or
    /// [`Moment::evaluate`](crate::Moment::evaluate). Runs check this by
    /// themselves.
    ///
    /// # Errors
    ///
    /// Returns the first failure since the last call.
    pub fn check_host(&self) -> Outcome<()> {
        self.faults.check()
    }

    /// The function that supplies an input, if there is one.
    #[must_use]
    pub fn input_function(&self, name: &str) -> Option<&InputFunction> {
        let symbol = self.model.runtime().inputs.get(name)?.index();
        self.state.inputs.iter().find(|given| given.is(symbol))?.function.as_ref()
    }

    pub(crate) fn given_mut(&mut self, name: &str) -> Result<&mut Given, Diagnostic> {
        let symbol = self.model.runtime().inputs.get(name).map(|symbol| symbol.index());
        let mut inputs = self.state.inputs.iter_mut();
        inputs
            .find(|given| Some(given.symbol) == symbol)
            .ok_or_else(|| Diagnostic::error("unknown-name", format!("there is no input `{name}`")))
    }

    fn input_name(&self, given: &Given) -> String {
        self.model.name(self.model.symbol_at(given.symbol))
    }

    /// The value of an input at a time.
    pub(crate) fn given_at(&self, given: &Given, time: f64) -> f64 {
        match given.continuous() {
            Some(function) => {
                self.faults.ask_number(&self.input_name(given), time, &function.value)
            }
            None => given.line(time),
        }
    }

    /// The value of an input at the current time, also if its function was set
    /// since the last step.
    pub(crate) fn given_now(&self, given: &Given) -> f64 {
        let time = self.state.time;
        match given.unasked() {
            Some(own) => self.faults.ask_number(&self.input_name(given), time, &own.value),
            None => self.given_at(given, time),
        }
    }

    /// The rate of change of an input that the equations need.
    pub(crate) fn given_rate(&self, given: &Given, time: f64) -> f64 {
        let Some(function) = given.continuous() else { return given.rate };
        let name = self.input_name(given);
        if let Some(rate) = &function.rate {
            return self.faults.ask_number(&name, time, rate);
        }
        let text = format!("the model needs the rate of change of the input `{name}`");
        self.faults.record(
            Diagnostic::error("missing-host-function", text)
                .help("supply a function for the rate too, or let the compiler filter the input"),
        );
        f64::NAN
    }

    /// The rate of change of an input where an approximate one will do.
    pub(crate) fn given_slope(&self, given: &Given, time: f64) -> f64 {
        match given.continuous() {
            Some(function) if function.rate.is_none() => {
                // Balances the errors of rounding and of the difference.
                let size = time.abs().max(1e-3 * (time - self.state.begin).abs()).max(1e-9);
                let change = f64::EPSILON.cbrt() * size;
                let (high, low) = (time + change, time - change);
                (self.given_at(given, high) - self.given_at(given, low)) / (high - low)
            }
            _ => self.given_rate(given, time),
        }
    }

    /// The inputs that are sampled, with the time between samples.
    pub(crate) fn input_intervals(&self) -> impl Iterator<Item = (String, f64)> + '_ {
        let interval = |given: &Given| given.function.as_ref()?.interval();
        let inputs = self.state.inputs.iter();
        inputs.filter_map(move |given| Some((self.input_name(given), interval(given)?)))
    }

    /// Asks for a sample of every input before a run starts.
    pub(crate) fn restart_samples(&mut self) {
        self.state.inputs.iter_mut().for_each(|given| given.next = None);
        self.take_samples();
    }

    /// When the first of the next samples is due.
    pub(crate) fn sample_horizon(&self) -> f64 {
        let (begin, now) = (self.state.begin, self.state.time);
        self.state.inputs.iter().map(|given| given.due(begin, now)).fold(f64::INFINITY, f64::min)
    }

    /// Asks for the samples that are due at the current time.
    pub(crate) fn take_samples(&mut self) {
        let (begin, now) = (self.state.begin, self.state.time);
        for k in 0..self.state.inputs.len() {
            let given = &self.state.inputs[k];
            let Some(function) = given.function.clone() else { continue };
            let due = given.due(begin, now);
            if due == f64::INFINITY || !reached(due, now) {
                continue;
            }
            let name = self.input_name(given);
            let value = self.faults.ask_number(&name, now, &function.value);
            let rate = function.rate.as_ref();
            let rate = rate.map_or(0.0, |rate| self.faults.ask_number(&name, now, rate));
            let given = &mut self.state.inputs[k];
            let changed = given.line(now) != value || given.rate != rate;
            given.grow(value, rate, now);
            given.next = Some(match &function.timing {
                Timing::Every(interval) => number_after(begin, now, *interval),
                Timing::At(times) => {
                    let after = times.partition_point(|time| reached(*time, now));
                    times.get(after).copied().unwrap_or(f64::INFINITY)
                }
                Timing::Continuous => f64::INFINITY,
            });
            given.function = Some(function);
            self.state.disturbed |= changed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::number_after;

    #[test]
    fn samples_are_counted_from_the_start() {
        for (begin, now, interval, expected) in [
            (0.0, 0.0, 0.1, 1.0),
            (0.0, 0.05, 0.1, 1.0),
            (0.0, 0.1, 0.1, 2.0),
            // Three times 0.1 is a little more than 0.3.
            (0.0, 0.3, 0.1, 4.0),
            (2.0, 2.5, 0.25, 3.0),
        ] {
            assert_eq!(number_after(begin, now, interval), expected, "{now} of {interval}");
        }
        // Even where the interval disappears next to the time.
        assert!(number_after(0.0, 1e6, 1e-12).is_finite());
    }
}
