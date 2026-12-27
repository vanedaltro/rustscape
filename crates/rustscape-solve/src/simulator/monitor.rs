//! Checks assertions and the limits of tables while a model runs.
//!
//! Checks only look at accepted solutions. They never change the steps of the
//! solver, so a warning does not affect results. A violated condition that must
//! stop the run ends the last step just before the violation, and every later
//! attempt to go on fails until an input or parameter changes.

use std::collections::HashMap;
use std::sync::Arc;

use rustscape_compile::native::{Acceleration, Accelerator};
use rustscape_compile::{Check, CompiledModel, Stage, Subject};
use rustscape_ir::{Action, BinaryOp, Diagnostic, ExprId, Op, Severity, UnaryOp};

use super::{Outcome, Simulator};
use crate::crew::Crew;
use crate::tape::Tape;

/// How many warnings an assertion may give in one step.
const WARNINGS: u32 = 2;

/// The checks that are watched all the time.
pub(super) struct Monitor {
    tape: Tape,
    /// The position of each among all checks.
    ongoing: Vec<usize>,
}

/// When something was violated.
#[derive(Clone, Copy)]
enum Moment {
    BeforeStart,
    At(f64),
}

impl std::fmt::Display for Moment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BeforeStart => f.write_str("before the start"),
            Self::At(time) => write!(f, "at {time} s"),
        }
    }
}

impl Monitor {
    pub fn new(model: &CompiledModel) -> Self {
        let checks = model.runtime().checks.iter().enumerate();
        let own = checks.filter(|(_, check)| check.stage == Stage::Always && !check.fixed);
        let (ongoing, roots): (Vec<usize>, Vec<ExprId>) =
            own.map(|(index, check)| (index, check.condition)).unzip();
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        Self { tape: Tape::new(model.graph(), &roots, symbols, parameters, &[]), ongoing }
    }
}

impl Monitor {
    /// Lets a crew compute the checks.
    pub fn share(&mut self, crew: &Arc<Crew>) {
        self.tape.share(crew);
    }

    pub fn accelerate(&mut self, accelerator: &dyn Accelerator, account: &mut Acceleration) {
        self.tape.accelerate(accelerator, account);
    }
}

impl Simulator {
    fn action(&self, check: &Check) -> Action {
        match check.subject {
            Subject::Assertion(index) => self.model.model().assertions[index].action,
            Subject::Query { .. } => Action::Error,
        }
    }

    /// Describes a violated check. `values` are those of the moment.
    fn violation(&self, index: usize, moment: Moment, values: &[f64]) -> Diagnostic {
        let model = self.model.model();
        let check = &self.model.runtime().checks[index];
        let owner = |name: &str| if name.is_empty() { model.name.clone() } else { name.to_owned() };
        match &check.subject {
            Subject::Assertion(index) => {
                let assertion = &model.assertions[*index];
                let severity = match assertion.action {
                    Action::Error => Severity::Error,
                    _ => Severity::Warning,
                };
                let mut text = format!("assertion violated {moment}");
                if !assertion.message.is_empty() {
                    text = format!("{text}: {}", assertion.message);
                }
                let mut place = format!("in `{}`", owner(&assertion.owner));
                // A generated condition would say nothing to the user.
                let generated =
                    matches!(model.graph.op(assertion.condition), Op::Unary(UnaryOp::Quiet, _));
                if let Some(condition) =
                    model.expression_text(assertion.condition).filter(|_| !generated)
                {
                    place = format!("`{}` requires {condition}", owner(&assertion.owner));
                }
                let mut violated =
                    Diagnostic::error("assertion", text).at(&assertion.origin, place);
                let broken = self.broken(check.condition, moment, values);
                if !broken.is_empty() {
                    violated = violated.help(broken.join("; "));
                }
                Diagnostic { severity, ..violated }
            }
            Subject::Query { index, table, point } => {
                let query = &model.queries[*index];
                let point = self.evaluate_at(point, self.time_of(moment), values);
                Diagnostic::error(
                    "outside-table",
                    format!("a table was used outside its data {moment}"),
                )
                .at(&query.origin, format!("`{}`: {}", owner(&query.owner), table.describe(&point)))
                .help("extend the data, or choose linear or nearest extrapolation")
            }
        }
    }

    fn time_of(&self, moment: Moment) -> f64 {
        match moment {
            Moment::BeforeStart => self.state.time,
            Moment::At(time) => time,
        }
    }

    /// Tells value and limit of each quantity in a condition that is on the
    /// wrong side.
    fn broken(&self, condition: ExprId, moment: Moment, values: &[f64]) -> Vec<String> {
        let graph = self.model.graph();
        let (mut open, mut found) = (vec![condition], Vec::new());
        while let Some(id) = open.pop() {
            let Op::Binary(operation, left, right) = *graph.op(id) else { continue };
            match operation {
                // A part that holds is not to blame, whatever is in it.
                BinaryOp::And | BinaryOp::Or => {
                    let sides = self.evaluate_at(&[right, left], self.time_of(moment), values);
                    let failed = [right, left].into_iter().zip(sides);
                    open.extend(failed.filter(|(_, holds)| *holds == 0.0).map(|(side, _)| side));
                }
                BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual => {
                    let sides = self.evaluate_at(&[id, left, right], self.time_of(moment), values);
                    if let [0.0, a, b] = sides[..] {
                        found.extend(self.compared((left, a), (right, b)));
                    }
                }
                _ => {}
            }
        }
        found
    }

    /// Describes a quantity and the limit that it does not keep. Nothing is
    /// said if neither side is a variable.
    fn compared(&self, left: (ExprId, f64), right: (ExprId, f64)) -> Option<String> {
        let variable = |side: (ExprId, f64)| match self.model.graph().op(side.0) {
            Op::Variable(id) => Some(self.model.symbol_at(id.index())),
            _ => None,
        };
        let (symbol, value, limit) = match (variable(left), variable(right)) {
            (Some(symbol), _) => (symbol, left.1, right.1),
            (None, Some(symbol)) => (symbol, right.1, left.1),
            (None, None) => return None,
        };
        let info = self.model.symbol_info(symbol);
        if info.order > 0 {
            return None;
        }
        let declared = &self.model.model().variables[info.variable.index()];
        // A temperature is shown in kelvin, because one in another unit may be
        // meant as a difference.
        let shifted = declared.unit.offset() != 0.0;
        let scale = if shifted { 1.0 } else { declared.unit.scale() };
        let unit = if shifted { "K".to_owned() } else { declared.unit.to_string() };
        let unit = if unit == "1" { String::new() } else { format!(" {unit}") };
        // Seven digits say enough.
        let show = |value: f64| format!("{:.6e}", value / scale).parse().unwrap_or(value);
        let name = self.model.name(symbol);
        let (value, limit): (f64, f64) = (show(value), show(limit));
        Some(format!("`{name}` reached {value}{unit}, and the limit is {limit}{unit}"))
    }

    /// Evaluates chosen checks at the current moment and reports those that
    /// just became violated. Returns the errors.
    fn check(&mut self, moment: Moment, chosen: impl Fn(&Check) -> bool) -> Vec<Diagnostic> {
        let checks = self.model.runtime().checks.iter().enumerate();
        let (indices, roots): (Vec<usize>, Vec<ExprId>) = checks
            .filter(|(_, check)| chosen(check))
            .map(|(index, check)| (index, check.condition))
            .unzip();
        if indices.is_empty() {
            return Vec::new();
        }
        let results = self.evaluate_at(&roots, self.state.time, &self.state.values);
        let mut errors = Vec::new();
        for (index, holds) in indices.into_iter().zip(results) {
            let violated = holds == 0.0;
            if violated && !self.state.violated[index] {
                let message = self.violation(index, moment, &self.state.values);
                if self.action(&self.model.runtime().checks[index]) == Action::Error {
                    // Not remembered, so that another attempt fails again.
                    errors.push(message);
                    continue;
                }
                self.warn(message);
            }
            self.state.violated[index] = violated;
        }
        errors
    }

    /// Forgets earlier violations and checks everything that depends only on
    /// parameters.
    pub(super) fn begin_checks(&mut self) -> Outcome<()> {
        self.state.violated = vec![false; self.model.runtime().checks.len()];
        self.state.failed.clear();
        stop(self.check(Moment::BeforeStart, |check| {
            check.fixed && matches!(check.stage, Stage::Always | Stage::Start)
        }))
    }

    /// Checks parameters that were changed during a run.
    pub(super) fn check_parameters(&mut self) -> Outcome<()> {
        let moment = Moment::At(self.state.time);
        stop(self.check(moment, |check| check.fixed && check.stage == Stage::Always))
    }

    /// Checks the values that a run starts from.
    pub(super) fn check_start(&mut self) -> Outcome<()> {
        let moment = Moment::At(self.state.time);
        stop(self.check(moment, |check| {
            !check.fixed && matches!(check.stage, Stage::Always | Stage::Start)
        }))
    }

    /// Fails if a violated condition has stopped the run.
    pub(super) fn can_go_on(&self) -> Outcome<()> {
        if self.state.disturbed { Ok(()) } else { stop(self.state.failed.clone()) }
    }

    /// Checks the values after an event.
    pub(crate) fn check_now(&mut self) {
        let moment = Moment::At(self.state.time);
        self.state.failed =
            self.check(moment, |check| !check.fixed && check.stage == Stage::Always);
    }

    /// Checks what assignments are about to evaluate.
    pub(crate) fn check_updates(&mut self, due: &[Stage]) -> Outcome<()> {
        stop(self.check(Moment::At(self.state.time), |check| due.contains(&check.stage)))
    }

    /// Whether each ongoing check holds at a time in the last step.
    fn holding(&self, time: f64) -> Vec<bool> {
        self.holding_with(time, &self.interpolate(time))
    }

    fn holding_with(&self, time: f64, values: &[f64]) -> Vec<bool> {
        let results = self.run_base(&self.monitor.tape, time, values);
        results.into_iter().map(|value| value != 0.0).collect()
    }

    /// Searches the last step for violations, up to an `event` if there is one.
    /// At the event itself the values after it count.
    ///
    /// Returns whether the step was cut short because the run must stop.
    pub(super) fn check_step(&mut self, start: f64, event: Option<f64>) -> Outcome<bool> {
        if self.monitor.ongoing.is_empty() {
            return Ok(false);
        }
        let length = self.state.time - start;
        let tolerance = self.settings.event_tolerance.min(1e-3 * length);
        let end = event.map_or(self.state.time, |time| time - tolerance);
        let mut left = start;
        let mut warned = vec![0; self.monitor.ongoing.len()];
        for (time, values) in self.places_to_check(start, end, tolerance) {
            let holding = match values {
                Some(values) => self.holding_with(time, &values),
                None => self.holding(time),
            };
            let mut known = HashMap::new();
            let violated = |k: &usize| self.state.violated[self.monitor.ongoing[*k]];
            let mut found: Vec<((f64, f64), usize)> = (0..holding.len())
                .filter(|k| !holding[*k] && !violated(k))
                .map(|k| (self.locate_violation(k, (left, time), tolerance, &mut known), k))
                .collect();
            found.sort_by(|((_, a), _), ((_, b), _)| a.total_cmp(b));
            for (position, ((before, after), k)) in found.iter().enumerate() {
                let index = self.monitor.ongoing[*k];
                let values = self.interpolate(*after);
                let message = self.violation(index, Moment::At(*after), &values);
                if self.action(&self.model.runtime().checks[index]) != Action::Error {
                    // Something quick can violate it hundreds of times in one step.
                    warned[*k] += 1;
                    if warned[*k] <= WARNINGS {
                        self.warn(message);
                    }
                    self.state.violated[index] = true;
                    continue;
                }
                self.state.failed = vec![message];
                // Others may be violated at the same moment.
                for ((_, time), k) in &found[position + 1..] {
                    let index = self.monitor.ongoing[*k];
                    let same = time - after <= tolerance;
                    if same && self.action(&self.model.runtime().checks[index]) == Action::Error {
                        let message = self.violation(index, Moment::At(*time), &values);
                        self.state.failed.push(message);
                    }
                }
                self.end_step_at(start, *before)?;
                return Ok(true);
            }
            for (k, holds) in holding.into_iter().enumerate() {
                self.state.violated[self.monitor.ongoing[k]] = !holds;
            }
            left = time;
        }
        Ok(false)
    }

    /// Times just before and just after a check becomes violated, between two
    /// others. Equal parts of a network violate theirs together, so that `known`
    /// has what was found out for the others.
    fn locate_violation(
        &self,
        check: usize,
        (mut left, mut right): (f64, f64),
        tolerance: f64,
        known: &mut HashMap<u64, Vec<bool>>,
    ) -> (f64, f64) {
        while right - left > tolerance {
            let middle = f64::midpoint(left, right);
            if middle <= left || middle >= right {
                break;
            }
            if known.entry(middle.to_bits()).or_insert_with(|| self.holding(middle))[check] {
                left = middle;
            } else {
                right = middle;
            }
        }
        (left, right)
    }

    /// Shortens the last step.
    fn end_step_at(&mut self, start: f64, time: f64) -> Outcome<()> {
        self.record_past(start, time)?;
        self.state.values = self.interpolate(time);
        self.state.time = time;
        self.interpolate_slopes(time);
        let first = self.signals.structural;
        let now = self.read_signals(time, &self.state.values);
        self.state.truth[first..].copy_from_slice(&now[first..]);
        self.tally_step(start);
        self.record_samples()?;
        self.record_before_event();
        self.restart();
        Ok(())
    }
}

pub(super) fn stop(errors: Vec<Diagnostic>) -> Outcome<()> {
    if errors.is_empty() { Ok(()) } else { Err(errors) }
}
