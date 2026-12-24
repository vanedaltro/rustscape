//! Signals that follow others in ramps or with a limited rate.

use std::collections::VecDeque;

use rustscape_compile::Runtime;
use rustscape_ir::{Diagnostic, Graph, Origin};

use crate::simulator::{Outcome, Simulator};
use crate::tape::Tape;

/// Computes the operands of ramps and rate limits.
pub(crate) struct Shapes {
    /// Input, delay, rise time and fall time of each ramp.
    ramps: Tape,
    /// Input, largest rise and largest fall of each rate limit.
    slews: Tape,
}

impl Shapes {
    pub fn new(graph: &Graph, runtime: &Runtime, symbols: usize, parameters: usize) -> Self {
        let ramps: Vec<_> =
            runtime.ramps.iter().flat_map(|r| [r.input, r.delay, r.rise, r.fall]).collect();
        let slews: Vec<_> = runtime.slews.iter().flat_map(|s| [s.input, s.rise, s.fall]).collect();
        let tape = |roots: &[_]| Tape::new(graph, roots, symbols, parameters, &[]);
        Self { ramps: tape(&ramps), slews: tape(&slews) }
    }
}

/// Values of the operands of ramps and of rate limits.
type Operands = (Vec<[f64; 4]>, Vec<[f64; 3]>);

/// A step of the input that has not taken effect yet.
#[derive(Debug, Clone, PartialEq)]
struct Waiting {
    start: f64,
    target: f64,
    rise: f64,
    fall: f64,
}

/// A value that moves on straight lines.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Ramp {
    start: f64,
    end: f64,
    from: f64,
    to: f64,
    /// Where the present ramp would have begun without interruptions.
    origin: f64,
    /// Whether turning back takes only a part of the time.
    proportional: bool,
    waiting: VecDeque<Waiting>,
    /// The input when it was last looked at.
    input: f64,
}

impl Ramp {
    fn value(&self, time: f64) -> f64 {
        if time >= self.end {
            return self.to;
        }
        self.from + (self.to - self.from) * (time - self.start) / (self.end - self.start)
    }

    /// The next time at which the slope changes.
    fn corner(&self, time: f64) -> f64 {
        let end = if self.end > time { self.end } else { f64::INFINITY };
        self.waiting.front().map_or(end, |waiting| waiting.start.min(end))
    }

    /// Takes over the steps that are due.
    fn follow(&mut self, time: f64) {
        while let Some(next) = self.waiting.pop_front_if(|next| next.start <= time) {
            let (from, moving) = (self.value(time), time < self.end);
            let length = if next.target > from { next.rise } else { next.fall };
            let part = if self.proportional && moving {
                // The slope is that of a whole ramp from the last target if it
                // turns back, or else from the origin of the present one.
                if (next.target > from) != (self.to > self.from) {
                    self.origin = self.to;
                }
                let part = (next.target - from) / (next.target - self.origin);
                if part.is_finite() { part.clamp(0.0, 1.0) } else { 0.0 }
            } else {
                self.origin = from;
                1.0
            };
            let length = length * part;
            (self.from, self.to) = (from, next.target);
            (self.start, self.end) = (time, time + length);
        }
    }
}

/// How a value with a limited rate relates to its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pace {
    /// It is equal to the input.
    Free,
    /// It is kept while an event is handled.
    Held,
    /// It rises at the limit.
    Up,
    /// It falls at the limit.
    Down,
}

/// A value with a limited rate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Slew {
    pace: Pace,
    since: f64,
    level: f64,
    rate: f64,
}

impl Slew {
    fn value(&self, time: f64) -> f64 {
        self.level + self.rate * (time - self.since)
    }
}

fn negative(what: &str, name: &str, value: f64, origin: &Origin) -> Diagnostic {
    Diagnostic::error(
        "invalid-shape",
        format!("the {what} of `{name}` is {value} but must be finite and not negative"),
    )
    .at(origin, "defined here")
}

impl Simulator {
    pub(crate) fn has_shapes(&self) -> bool {
        !self.shapes.ramps.is_empty() || !self.shapes.slews.is_empty()
    }

    /// Puts the shaped signals for a time into a list of values.
    pub(crate) fn fill_shapes(&self, time: f64, values: &mut [f64]) {
        let runtime = self.model.runtime();
        // At the start they are found together with all other variables.
        for (plan, ramp) in runtime.ramps.iter().zip(&self.state.ramps) {
            values[plan.output.index()] = ramp.value(time);
        }
        for (plan, slew) in runtime.slews.iter().zip(&self.state.slews) {
            values[plan.limited.index()] = if slew.pace == Pace::Free { 0.0 } else { 1.0 };
            values[plan.level.index()] = slew.value(time);
        }
    }

    /// Begins with every shaped signal equal to its input.
    pub(crate) fn start_shapes(&mut self) -> Outcome<()> {
        let (time, values) = (self.state.time, &self.state.values);
        let runtime = self.model.runtime();
        let ramps = runtime.ramps.iter().map(|plan| {
            let value = values[plan.output.index()];
            let waiting = VecDeque::new();
            let proportional = plan.proportional;
            Ramp {
                start: time,
                end: time,
                from: value,
                to: value,
                origin: value,
                proportional,
                waiting,
                input: value,
            }
        });
        self.state.ramps = ramps.collect();
        let slews = runtime.slews.iter().map(|plan| {
            let level = values[plan.output.index()];
            Slew { pace: Pace::Free, since: time, level, rate: 0.0 }
        });
        self.state.slews = slews.collect();
        self.read_shapes(time, &self.state.values).map(|_| ())
    }

    /// Operands of ramps and rate limits, checked.
    fn read_shapes(&self, time: f64, values: &[f64]) -> Outcome<Operands> {
        let ramps = self.run_base(&self.shapes.ramps, time, values);
        let slews = self.run_base(&self.shapes.slews, time, values);
        let ramps: Vec<[f64; 4]> = ramps.as_chunks().0.to_vec();
        let slews: Vec<[f64; 3]> = slews.as_chunks().0.to_vec();
        let mut errors = Vec::new();
        let mut check = |list: &[(&str, f64)], output, origin| {
            for (what, value) in list {
                if !(value.is_finite() && *value >= 0.0) {
                    errors.push(negative(what, &self.model.name(output), *value, origin));
                }
            }
        };
        let runtime = self.model.runtime();
        for (plan, [_, delay, rise, fall]) in runtime.ramps.iter().zip(&ramps) {
            let list = [("delay", *delay), ("rise time", *rise), ("fall time", *fall)];
            check(&list, plan.output, &plan.origin);
        }
        for (plan, [_, rise, fall]) in runtime.slews.iter().zip(&slews) {
            check(&[("rising rate", *rise), ("falling rate", *fall)], plan.output, &plan.origin);
        }
        if errors.is_empty() { Ok((ramps, slews)) } else { Err(errors) }
    }

    /// The next time after now at which a ramp begins or ends.
    pub(crate) fn shape_horizon(&self) -> f64 {
        let corners = self.state.ramps.iter().map(|ramp| ramp.corner(self.state.time));
        corners.fold(f64::INFINITY, f64::min)
    }

    /// The change of a signal that is too small to matter.
    fn small(&self, symbol: rustscape_compile::SymbolId, value: f64) -> f64 {
        let size = self.model.scaling(symbol).0;
        self.settings.relative_tolerance * value.abs() + self.settings.absolute_tolerance * size
    }

    /// Whether ramps need attention after a step without events that began at
    /// `start`.
    pub(crate) fn ramp_is_due(&mut self, start: f64) -> bool {
        if self.state.ramps.is_empty() {
            return false;
        }
        let time = self.state.time;
        let operands = self.run_base(&self.shapes.ramps, time, &self.state.values);
        let model = std::sync::Arc::clone(&self.model);
        let mut due = false;
        for (k, plan) in model.runtime().ramps.iter().enumerate() {
            let ramp = &self.state.ramps[k];
            let input = operands[4 * k];
            if (input - ramp.input).abs() > self.small(plan.output, input) {
                due = true;
                let name = self.model.name(plan.output);
                let text = format!(
                    "`{name}` makes ramps from the steps of a signal, but this signal changes \
                     gradually"
                );
                self.warn(
                    Diagnostic::warning("gradual-ramp", text)
                        .at(&plan.origin, "defined here")
                        .help("limit its rate instead"),
                );
            }
            let ramp = &self.state.ramps[k];
            due |= ramp.waiting.front().is_some_and(|next| next.start <= time);
            due |= ramp.end > start && ramp.end <= time;
        }
        due
    }

    /// Whether the relation of a rate-limited signal to its input changes
    /// before the time of the given values.
    pub(crate) fn slew_is_due(&self, time: f64, values: &[f64]) -> bool {
        if self.state.slews.is_empty() {
            return false;
        }
        let operands = self.run_base(&self.shapes.slews, time, values);
        let slopes = self.slopes(time, values);
        let plans = &self.model.runtime().slews;
        self.state.slews.iter().enumerate().any(|(k, slew)| {
            let [input, rise, fall] = [0, 1, 2].map(|part| operands[3 * k + part]);
            let margin = 0.01 * self.small(plans[k].output, input);
            match slew.pace {
                Pace::Free => Self::exceeded(slopes[k], rise, fall) != Pace::Free,
                Pace::Up => input < slew.value(time) - margin,
                Pace::Down => input > slew.value(time) + margin,
                Pace::Held => false,
            }
        })
    }

    fn exceeded(slope: f64, rise: f64, fall: f64) -> Pace {
        let above = |limit: f64| 1e-6 * limit + f64::MIN_POSITIVE;
        if slope > rise + above(rise) {
            Pace::Up
        } else if slope < -fall - above(fall) {
            Pace::Down
        } else {
            Pace::Free
        }
    }

    /// Slopes of the inputs of rate limits at a time within the last step.
    pub(crate) fn slopes(&self, time: f64, values: &[f64]) -> Vec<f64> {
        let points = &self.state.history.points;
        if self.state.slews.is_empty() || points.len() < 2 {
            return vec![0.0; self.state.slews.len()];
        }
        let width = 1e-3 * (points[0].time - points[1].time);
        let now = self.run_base(&self.shapes.slews, time, values);
        let before = self.interpolate(time - width);
        let before = self.run_base(&self.shapes.slews, time - width, &before);
        now.chunks(3).zip(before.chunks(3)).map(|(now, old)| (now[0] - old[0]) / width).collect()
    }

    /// Reads the limits of the rates again after a step.
    pub(crate) fn refresh_rates(&mut self) -> Outcome<()> {
        if self.state.slews.is_empty() {
            return Ok(());
        }
        let time = self.state.time;
        let (_, operands) = self.read_shapes(time, &self.state.values)?;
        for (slew, [_, rise, fall]) in self.state.slews.iter_mut().zip(operands) {
            let rate = match slew.pace {
                Pace::Up => rise,
                Pace::Down => -fall,
                Pace::Free | Pace::Held => continue,
            };
            if rate.to_bits() != slew.rate.to_bits() {
                (slew.level, slew.since, slew.rate) = (slew.value(time), time, rate);
            }
        }
        Ok(())
    }

    /// Keeps rate-limited signals while others jump.
    pub(crate) fn hold_slews(&mut self) {
        let time = self.state.time;
        for (plan, slew) in self.model.runtime().slews.iter().zip(&mut self.state.slews) {
            if slew.pace == Pace::Free {
                let level = self.state.values[plan.output.index()];
                *slew = Slew { pace: Pace::Held, since: time, level, rate: 0.0 };
            }
        }
    }

    /// Gives steps of inputs to the ramps and decides how rate-limited signals
    /// go on. Returns whether any value changed at once.
    pub(crate) fn shape(&mut self, slopes: &[f64]) -> Outcome<bool> {
        if !self.has_shapes() {
            return Ok(false);
        }
        let time = self.state.time;
        let (ramps, slews) = self.read_shapes(time, &self.state.values)?;
        let mut jumped = false;
        for (k, [input, delay, rise, fall]) in ramps.into_iter().enumerate() {
            let output = self.model.runtime().ramps[k].output;
            let small = self.small(output, input);
            let ramp = &mut self.state.ramps[k];
            if (input - ramp.input).abs() > small {
                ramp.input = input;
                let start = time + delay;
                ramp.waiting.retain(|other| other.start < start);
                ramp.waiting.push_back(Waiting { start, target: input, rise, fall });
            }
            ramp.follow(time);
            let value = ramp.value(time);
            jumped |= (value - self.state.values[output.index()]).abs() > 0.0;
        }
        for (k, [input, rise, fall]) in slews.into_iter().enumerate() {
            let small = self.small(self.model.runtime().slews[k].output, input);
            let slew = &mut self.state.slews[k];
            if slew.pace == Pace::Free {
                continue;
            }
            let level = slew.value(time);
            // The moment at which the signal meets its input is only known with
            // a tolerance, so it may have gone a little too far. Without this
            // it would turn back, and go too far again.
            let passed = match slew.pace {
                Pace::Up => input < level,
                Pace::Down => input > level,
                Pace::Free | Pace::Held => false,
            };
            let past = 2.0 * slew.rate.abs() * self.settings.event_tolerance;
            let small = if passed { small.max(past) } else { small };
            let near = (input - level).abs() <= small;
            if near && slopes.is_empty() && slew.pace != Pace::Held {
                // Another signal changed at this moment. How this one goes on
                // was decided while the slopes were known.
                continue;
            }
            let pace = if input > level + small {
                Pace::Up
            } else if input < level - small {
                Pace::Down
            } else {
                Self::exceeded(slopes.get(k).copied().unwrap_or(0.0), rise, fall)
            };
            let rate = match pace {
                Pace::Up => rise,
                Pace::Down => -fall,
                Pace::Free | Pace::Held => 0.0,
            };
            jumped |= pace == Pace::Free;
            *slew = Slew { pace, since: time, level, rate };
        }
        Ok(jumped)
    }
}
