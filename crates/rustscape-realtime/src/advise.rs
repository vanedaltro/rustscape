//! Finds step size and iterations for a wanted accuracy.

use std::ops::Range;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;
use rustscape_solve::Settings as Precise;

use crate::plan::{Role, StepPlan};
use crate::prepare::{Initial, Outcome, begin, prepare};
use crate::settings::{Method, Settings};
use crate::stepper::Stepper;

/// Iterations that are enough unless more would hardly help.
const PLENTY: Settings = Settings {
    step: 0.0,
    method: Method::BackwardEuler,
    newton_iterations: 10,
    mode_iterations: 6,
    event_iterations: 6,
    impulse_iterations: 6,
    tolerance: 0.0,
};

/// Comparisons in each step.
const PARTS: u32 = 4;

/// Times within this share of a step of each other are the same.
const SAME: f64 = 1e-6;

/// More steps than this cannot be asked for, because all results of a run are
/// kept to compare them.
const LIMIT: u32 = 10_000_000;

/// What is wanted.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    /// Largest error of a variable relative to its largest value in the run.
    pub accuracy: f64,
    /// Length of the run to compare, in seconds. Everything that matters should
    /// happen in it.
    pub duration: f64,
    /// The formula of the steps.
    pub method: Method,
    /// Variables that need the accuracy. If there are none, those that are
    /// integrated, or if there are none either, all.
    pub variables: Vec<String>,
    /// The longest step to try in seconds; a tenth of the duration if `None`.
    pub largest_step: Option<f64>,
    /// No step is tried with which the run would have more steps than this; ten
    /// million at most.
    pub most_steps: u32,
    /// The values that the run starts from.
    pub initial: Initial,
}

impl Goal {
    /// A goal with an error such as 0.01 for one percent, for a run of a
    /// duration in seconds.
    #[must_use]
    pub fn new(accuracy: f64, duration: f64) -> Self {
        Self {
            accuracy,
            duration,
            method: Method::BackwardEuler,
            variables: Vec::new(),
            largest_step: None,
            most_steps: 200_000,
            initial: Initial::default(),
        }
    }

    fn check(&self) -> Outcome<()> {
        let mut errors = Vec::new();
        let mut wrong = |text: String| errors.push(Diagnostic::error("invalid-setting", text));
        if !(self.accuracy.is_finite() && self.accuracy > 0.0) {
            wrong(format!("the accuracy must be positive, not {}", self.accuracy));
        }
        if !(self.duration.is_finite() && self.duration > 0.0) {
            wrong(format!("the duration must be positive, not {} s", self.duration));
        }
        if let Some(step) = self.largest_step
            && !(step.is_finite() && step > 0.0)
        {
            wrong(format!("the longest step must be positive, not {step} s"));
        }
        if self.most_steps == 0 {
            wrong("at least one step must be allowed".to_owned());
        }
        if self.most_steps > LIMIT {
            wrong(format!("at most {LIMIT} steps can be compared, not {}", self.most_steps));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

/// How a run with certain settings compares with the variable-step result.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    /// The settings.
    pub settings: Settings,
    /// Largest error relative to the largest value of the same variable. It is
    /// infinite if a value was not finite, or if events follow each other so
    /// closely that steps of this length cannot be compared.
    pub error: f64,
    /// The variable with this error.
    pub variable: String,
    /// Number of steps whose status was not good.
    pub flagged: u32,
    /// Operations in each step; see [`Work`](crate::Work).
    pub operations: u64,
}

/// Recommended settings and how they were found.
#[derive(Debug, Clone, PartialEq)]
pub struct Advice {
    /// The recommended settings with their error.
    pub best: Trial,
    /// The runs with many iterations for each length of a step that was tried,
    /// longest first.
    pub tried: Vec<Trial>,
}

/// Recommends settings for steps with a fixed cost.
///
/// The model runs with the variable-step solver and tight tolerances, and then
/// with constant steps of 1, 2 or 5 times a power of ten, longest first. The
/// first length is taken with which the error stays within the goal, also with
/// the next shorter one, so that no accident decides. Then the numbers of
/// iterations are reduced as far as the error allows.
///
/// Results are compared at each step and at three times in between, where a
/// straight line connects those of the steps. An event can happen up to one step
/// late. So within one step of an event of the reference, every value counts as
/// right that lies between those that the reference has within one step. In
/// return, the run must also reach these values within two steps, so that it
/// cannot miss a pulse. If more than half of the run is that close to events, the
/// step is too long to tell.
///
/// # Errors
///
/// Fails if the goal makes no sense or no allowed step reaches it, if a run
/// fails, or for the reasons of [`prepare`].
pub fn advise(model: &Arc<CompiledModel>, goal: &Goal) -> Outcome<Advice> {
    goal.check()?;
    let limit = goal.largest_step.unwrap_or(goal.duration / 10.0).min(goal.duration);
    let mut tried: Vec<(Trial, Candidate)> = Vec::new();
    for step in lengths(limit) {
        if goal.duration / step > f64::from(goal.most_steps) * (1.0 + SAME) {
            break;
        }
        let candidate = Candidate::new(model, goal, step)?;
        let trial = candidate.run(&candidate.plan.settings, f64::INFINITY);
        let good = trial.error <= goal.accuracy;
        tried.push((trial, candidate));
        let earlier = tried.len().checked_sub(2).map(|k| &tried[k]);
        if good
            && let Some((trial, candidate)) = earlier
            && trial.error <= goal.accuracy
        {
            let best = candidate.reduce(trial, goal.accuracy);
            let tried = tried.into_iter().map(|(trial, _)| trial).collect();
            return Ok(Advice { best, tried });
        }
    }
    Err(vec![missed(goal, &tried)])
}

fn missed(goal: &Goal, tried: &[(Trial, Candidate)]) -> Diagnostic {
    let accuracy = percent(goal.accuracy);
    let best = tried.iter().map(|(trial, _)| trial).min_by(|a, b| a.error.total_cmp(&b.error));
    let text = match best {
        Some(Trial { error, settings, .. }) if error.is_infinite() => format!(
            "no step that was tried can be compared with an accurate run; with steps of {} s, \
             events still follow each other too closely, or a value was not finite",
            tried.last().map_or(settings.step, |(trial, _)| trial.settings.step)
        ),
        Some(Trial { error, variable, settings, .. }) => format!(
            "no step that was tried keeps the error within {accuracy}; the best was {} for \
             `{variable}` with steps of {} s, and the next shorter step must reach the goal too",
            percent(*error),
            settings.step
        ),
        None => format!("a run of {} s needs more steps than are allowed", goal.duration),
    };
    Diagnostic::error("accuracy-not-reached", text).help(
        "allow more steps, choose the variables that matter, or try the other method; the time \
         of an event is only as exact as a step is short",
    )
}

/// A share in percent with three digits.
fn percent(share: f64) -> String {
    let rounded = format!("{:.2e}", 100.0 * share);
    format!("{} %", rounded.parse().unwrap_or(share))
}

/// Lengths of 1, 2 and 5 times powers of ten, not longer than a limit.
fn lengths(limit: f64) -> impl Iterator<Item = f64> {
    #[allow(clippy::cast_possible_truncation)]
    let first = limit.log10().floor() as i32;
    let decades = (-300..=first).rev();
    // Reading the text gives the number closest to it, unlike a product.
    let length = |digit: u8, power: i32| format!("{digit}e{power}").parse::<f64>().ok();
    decades
        .flat_map(move |power| [5, 2, 1].into_iter().filter_map(move |digit| length(digit, power)))
        .filter(move |step| *step <= limit * (1.0 + SAME) && *step > 0.0)
}

/// A step size with everything that a comparison needs.
struct Candidate {
    plan: StepPlan,
    steps: u32,
    names: Vec<String>,
    /// Positions of the variables among the symbols.
    symbols: Vec<usize>,
    /// For each variable, the size to which errors are relative.
    sizes: Vec<f64>,
    /// For each time of the comparison and each variable the values that are
    /// right.
    allowed: Vec<(f64, f64)>,
    /// Whether events are so close to each other that hardly any time of the
    /// comparison has only one right value.
    crowded: bool,
}

impl Candidate {
    fn new(model: &Arc<CompiledModel>, goal: &Goal, step: f64) -> Outcome<Self> {
        let settings =
            Settings { step, method: goal.method, tolerance: goal.accuracy / 100.0, ..PLENTY };
        let plan = prepare(model, &settings, &goal.initial)?;
        let symbols = chosen(&plan, &goal.variables)?;
        let names: Vec<String> = symbols.iter().map(|k| plan.symbols[*k].name.clone()).collect();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = ((goal.duration / step * (1.0 + SAME)).floor() as u32).max(1);

        let relative = (goal.accuracy * 1e-3).clamp(1e-10, 1e-6);
        let absolute = relative * 1e-3;
        let precise = Precise {
            relative_tolerance: relative,
            absolute_tolerance: absolute,
            conserve_impulses: true,
            ..Precise::default()
        };
        let part = step / f64::from(PARTS);
        let mut run = begin(model, &goal.initial, &precise, Some((&names, part)))?;
        let begin = run.time();
        // A little further, so that rounding does not lose the last sample.
        run.advance(begin + step * f64::from(steps) + 0.5 * part)?;
        let trace = run.trace();
        // Errors that the reference may have itself do not count.
        let sizes = trace.values.iter().zip(&symbols).map(|(values, symbol)| {
            let largest = values.iter().fold(0.0_f64, |largest, value| largest.max(value.abs()));
            largest + absolute * plan.symbols[*symbol].nominal / goal.accuracy
        });
        let sizes = sizes.collect();
        let mut allowed = Vec::new();
        let mut near = 0;
        for rows in windows(&trace.times, begin, part, steps * PARTS) {
            near += u32::from(rows.len() > 2);
            for values in &trace.values {
                let values = &values[rows.clone()];
                let low = values.iter().copied().fold(f64::INFINITY, f64::min);
                let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                allowed.push((low, high));
            }
        }
        let crowded = near > steps * PARTS / 2;
        Ok(Self { plan, steps, names, symbols, sizes, allowed, crowded })
    }

    /// Runs with other iterations. Stops early once the error exceeds a limit.
    fn run(&self, settings: &Settings, limit: f64) -> Trial {
        let mut plan = self.plan.clone();
        plan.settings = settings.clone();
        let mut run = Stepper::new(Arc::new(plan));
        let count = self.symbols.len();
        let mut before: Vec<f64> = self.symbols.iter().map(|k| run.values()[*k]).collect();
        let mut trace = before.clone();
        let (mut error, mut worst, mut flagged) = (0.0_f64, 0, 0);
        // The first times of the comparison are those of the start.
        for wanted in self.allowed[count.min(self.allowed.len())..].chunks((PARTS as usize) * count)
        {
            flagged += u32::from(!run.step().is_good());
            for (k, (symbol, before)) in self.symbols.iter().zip(&mut before).enumerate() {
                let after = run.values()[*symbol];
                for (part, wanted) in (1..=PARTS).zip(wanted.chunks(count)) {
                    let share = f64::from(part) / f64::from(PARTS);
                    let value = *before + share * (after - *before);
                    let (low, high) = wanted[k];
                    let off = (low - value).max(value - high).max(0.0) / self.sizes[k];
                    // Also what is not a number is as wrong as possible.
                    let off = if value.is_finite() { off } else { f64::INFINITY };
                    (error, worst) = if off > error { (off, k) } else { (error, worst) };
                }
                *before = after;
            }
            trace.extend(&before);
            if error > limit {
                break;
            }
        }
        if error <= limit {
            let (off, k) = self.missed(&trace);
            (error, worst) = if off > error { (off, k) } else { (error, worst) };
        }
        let error = if self.crowded { f64::INFINITY } else { error };
        let operations = run.work().operations / u64::from(self.steps);
        let variable = self.names.get(worst).cloned().unwrap_or_default();
        Trial { settings: settings.clone(), error, variable, flagged, operations }
    }

    /// How far a run stays away from values that the reference has near events,
    /// and the variable. `trace` has the values after each step.
    fn missed(&self, trace: &[f64]) -> (f64, usize) {
        let count = self.symbols.len();
        let rows: Vec<&[f64]> = trace.chunks_exact(count).collect();
        let (mut worst, mut variable) = (0.0_f64, 0);
        for (time, allowed) in self.allowed.chunks_exact(count).enumerate() {
            let step = time.div_ceil(PARTS as usize);
            // At the end, what is late may not have happened yet.
            let Some(rows) = rows.get(step.saturating_sub(2)..=step + 2) else { continue };
            for (k, (low, high)) in allowed.iter().enumerate().filter(|(_, (a, b))| a < b) {
                let own = || rows.iter().map(|row| row[k]);
                let least = own().fold(f64::INFINITY, f64::min);
                let most = own().fold(f64::NEG_INFINITY, f64::max);
                let off = (least - low).max(high - most) / self.sizes[k];
                (worst, variable) = if off > worst { (off, k) } else { (worst, variable) };
            }
        }
        (worst, variable)
    }

    /// Finds the fewest iterations that keep the accuracy and cause no more
    /// flags.
    fn reduce(&self, start: &Trial, accuracy: f64) -> Trial {
        let mut best = start.clone();
        let choices: [fn(&mut Settings) -> &mut u32; 4] = [
            |settings| &mut settings.newton_iterations,
            |settings| &mut settings.mode_iterations,
            |settings| &mut settings.event_iterations,
            |settings| &mut settings.impulse_iterations,
        ];
        for choice in choices {
            let mut settings = best.settings.clone();
            for number in 1..*choice(&mut settings) {
                *choice(&mut settings) = number;
                let trial = self.run(&settings, accuracy);
                if trial.error <= accuracy && trial.flagged <= start.flagged {
                    best = trial;
                    break;
                }
            }
        }
        best
    }
}

/// The positions of the variables to compare.
fn chosen(plan: &StepPlan, names: &[String]) -> Outcome<Vec<usize>> {
    if names.is_empty() {
        let own = |role: Role| {
            let all = plan.symbols.iter().enumerate();
            let all = all.filter(|(_, symbol)| {
                symbol.role == role && !symbol.name.contains("der(") && !symbol.name.contains('#')
            });
            all.map(|(k, _)| k).collect::<Vec<_>>()
        };
        let list = own(Role::Integrated);
        if !list.is_empty() {
            return Ok(list);
        }
        let list = [own(Role::Algebraic), own(Role::Defined), own(Role::Discrete)].concat();
        if list.is_empty() {
            let text = format!("`{}` has no variables that could be compared", plan.model);
            return Err(vec![Diagnostic::error("invalid-setting", text)]);
        }
        return Ok(list);
    }
    let mut errors = Vec::new();
    let mut find = |name: &String| {
        let found = plan.symbol(name);
        if found.is_none() {
            let text = format!("there is no variable `{name}`");
            errors.push(Diagnostic::error("unknown-name", text));
        }
        found
    };
    let list = names.iter().filter_map(&mut find).collect();
    if errors.is_empty() { Ok(list) } else { Err(errors) }
}

/// For each time of the comparison, from the start on, the recorded rows that
/// are right: one, or near an event all within a step.
fn windows(times: &[f64], begin: f64, part: f64, count: u32) -> Vec<Range<usize>> {
    let mut windows = Vec::new();
    let events: Vec<f64> = times.windows(2).filter(|w| w[0] == w[1]).map(|w| w[0]).collect();
    let reach = part * (f64::from(PARTS) + SAME);
    for k in 0..=count {
        let time = begin + f64::from(k) * part;
        let next = events.partition_point(|event| *event < time - reach);
        let near = events.get(next).is_some_and(|event| *event <= time + reach);
        let reach = if near { reach } else { SAME * part };
        let first = times.partition_point(|other| *other < time - reach);
        let last = times.partition_point(|other| *other <= time + reach);
        // There is a row for each of these times, but never fail if not.
        let first = first.min(times.len().saturating_sub(1));
        windows.push(first..last.clamp(first + 1, times.len().max(first + 1)));
    }
    windows
}

#[cfg(test)]
mod tests {
    use super::{lengths, windows};

    #[test]
    fn lengths_are_round() {
        let list: Vec<f64> = lengths(0.03).take(5).collect();
        assert_eq!(list, [0.02, 0.01, 0.005, 0.002, 0.001]);
        assert_eq!(lengths(5.0).next(), Some(5.0));
    }

    #[test]
    fn events_widen_what_is_right() {
        // Samples each 0.25 s, steps of 1 s, an event at 2.1 s.
        let mut times: Vec<f64> = (0..=16).map(|k| 0.25 * f64::from(k)).collect();
        times.splice(9..9, [2.1, 2.1]);
        let windows = windows(&times, 0.0, 0.25, 16);
        assert_eq!(windows[4], 4..5);
        // From 1.25 s to 3 s the event is within one step.
        assert_eq!((times[windows[5].start], times[windows[5].end - 1]), (0.25, 2.25));
        assert_eq!((times[windows[12].start], times[windows[12].end - 1]), (2.0, 4.0));
        assert_eq!(windows[13].len(), 1);
        assert_eq!(windows.len(), 17);
    }
}
