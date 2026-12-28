//! What makes a stretch of a run slow.

use std::collections::BTreeMap;
use std::fmt;

use rustscape_compile::SymbolId;
use rustscape_ir::{Diagnostic, Origin};

use super::{number, owner};
use crate::count::{Counts, EventSource};
use crate::profile::{Ledger, RunProfile, Work};
use crate::simulator::{Outcome, Simulator};

/// A step whose equations could not be solved, so that the solver had to try a
/// shorter one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedIteration {
    /// The variables that still changed most in the last iteration, the worst
    /// first.
    pub variables: Vec<String>,
    /// The equation with the largest error, if it is known: its component, its
    /// text unless that is too long, and where it was written.
    pub equation: Option<(String, Option<String>, Origin)>,
    /// How often this happened.
    pub count: u64,
}

/// A variable whose error decided the length of steps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLimit {
    /// The variable.
    pub variable: String,
    /// The component that it belongs to; the name of the model for the outermost.
    pub component: String,
    /// Where it was declared.
    pub origin: Origin,
    /// How many steps it limited, with those that were thrown away.
    pub count: u64,
}

/// What a run did in a span of time.
#[derive(Debug, Clone, PartialEq)]
pub struct SlowStretch {
    /// When the span begins, in seconds. The step that contains this time does not
    /// count.
    pub from: f64,
    /// When the span ends, in seconds. The step that contains this time counts.
    pub to: f64,
    /// The mean length of a step in seconds.
    pub mean_step: f64,
    /// The same before the span, or `None` without a step there.
    pub mean_step_before: Option<f64>,
    /// The work of the whole span.
    pub work: Work,
    /// The variables that limited steps, the most frequent first.
    pub limits: Vec<StepLimit>,
    /// The conditions that caused events, the most frequent first.
    pub conditions: Vec<EventSource>,
    /// The work of the span by component, with the variables whose errors or
    /// iterations it went to.
    pub profile: RunProfile,
    /// Steps whose equations could not be solved, the most frequent first.
    pub failed: Vec<FailedIteration>,
}

/// How many entries of each kind are written out.
const LISTED: usize = 6;

/// Writes the lengths of the steps, and then what limited them.
impl fmt::Display for SlowStretch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "from {} s to {} s: {} steps of {} s on average",
            number(self.from),
            number(self.to),
            self.work.steps,
            number(self.mean_step)
        )?;
        match self.mean_step_before {
            Some(before) => writeln!(f, "; before, {} s", number(before))?,
            None => writeln!(f)?,
        }
        for own in self.conditions.iter().take(LISTED) {
            writeln!(
                f,
                "  {} x {} in `{}` ({})",
                own.count, own.description, own.component, own.origin
            )?;
        }
        for own in self.limits.iter().take(LISTED) {
            let StepLimit { variable, origin, count, .. } = own;
            writeln!(f, "  {count} steps limited by the error of `{variable}` ({origin})")?;
        }
        for own in self.failed.iter().take(LISTED) {
            let names: Vec<String> = own.variables.iter().map(|own| format!("`{own}`")).collect();
            write!(f, "  {} steps not solved for {}", own.count, names.join(", "))?;
            match &own.equation {
                Some((component, text, origin)) => {
                    let text = text.as_ref().map_or_else(String::new, |own| format!(" `{own}`"));
                    writeln!(f, ", largest error in{text} of `{component}` ({origin})")?;
                }
                None => writeln!(f)?,
            }
        }
        write!(f, "{}", self.profile)
    }
}

/// The counts at one time.
struct Marked {
    time: f64,
    ledger: Ledger,
}

/// Counts the work of a span of a run that is made again. Prepare it before the
/// run starts, show it the run after each step, and then ask for the
/// [`stretch`](WorkRecorder::stretch).
pub struct WorkRecorder {
    from: f64,
    to: f64,
    begin: f64,
    first: Option<Marked>,
    last: Option<Marked>,
}

impl WorkRecorder {
    /// Prepares to count from one time to another, both in seconds.
    ///
    /// # Errors
    ///
    /// Fails if the span does not go forward.
    pub fn new(run: &mut Simulator, from: f64, to: f64) -> Outcome<Self> {
        if !(from.is_finite() && to.is_finite() && from < to) {
            let text = format!("a span from {from} s to {to} s does not go forward");
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        }
        run.enable_profile();
        Ok(Self { from, to, begin: run.time(), first: None, last: None })
    }

    /// Looks at the run between two steps.
    pub fn look(&mut self, run: &Simulator) {
        let time = run.time();
        if time < self.from {
            self.first = None;
        } else if self.first.is_none() {
            self.first = Some(Marked { time, ledger: run.ledger() });
        }
        if time < self.to {
            self.last = None;
        } else if self.last.is_none() {
            self.last = Some(Marked { time, ledger: run.ledger() });
        }
    }

    /// What the run did in the span.
    ///
    /// # Errors
    ///
    /// Fails if the run did not go through the whole span.
    pub fn stretch(&self, run: &Simulator) -> Outcome<SlowStretch> {
        let (Some(first), Some(last)) = (&self.first, &self.last) else {
            let text =
                format!("the run did not go from {} s to {} s", number(self.from), number(self.to));
            return Err(vec![Diagnostic::error("invalid-request", text)]);
        };
        let ledger = last.ledger.without(&first.ledger);
        let mean = |time: f64, steps: u64| {
            let steps = u32::try_from(steps).ok().filter(|own| *own > 0)?;
            Some(time / f64::from(steps))
        };
        let length = last.time - first.time;
        Ok(SlowStretch {
            from: self.from,
            to: self.to,
            mean_step: mean(length, ledger.total.steps).unwrap_or(length),
            mean_step_before: mean(first.time - self.begin, first.ledger.total.steps),
            work: ledger.total,
            limits: run.step_limits(&ledger),
            conditions: run.sources_of(&ledger.sources),
            failed: run.failed_iterations(&ledger),
            profile: run.profile_of(&ledger),
        })
    }
}

/// Steps that were not solved: the variables and the equation of a plan, by how
/// often.
pub(crate) type Failures = BTreeMap<(usize, Vec<SymbolId>, Option<usize>), u64>;

/// How many variables of a step that was not solved are kept.
pub(crate) const WORST: usize = 3;

impl Simulator {
    fn step_limits(&self, ledger: &Ledger) -> Vec<StepLimit> {
        let model = self.model.model();
        let mut found: Vec<StepLimit> = Vec::new();
        for (variable, count) in ledger.shared.limits() {
            let name = self.profiled(variable);
            let component = model.component_of(&name);
            let origin = model.variables[variable].origin.clone();
            let name =
                if name.contains('#') { model.in_words(&name).replace('`', "") } else { name };
            match found.iter_mut().find(|own| own.variable == name) {
                Some(own) => own.count += count,
                None => found.push(StepLimit { variable: name, component, origin, count }),
            }
        }
        found.sort_by_key(|own| std::cmp::Reverse(own.count));
        found
    }

    fn failed_iterations(&self, ledger: &Ledger) -> Vec<FailedIteration> {
        let model = self.model.model();
        let mut found: Vec<FailedIteration> = Vec::new();
        for ((plan, unknowns, equation), count) in &ledger.failures {
            let system = &self.plan(*plan).system;
            let variables: Vec<String> =
                unknowns
                    .iter()
                    .map(|id| system.name(*id))
                    .map(|name| {
                        if name.contains('#') {
                            model.in_words(&name).replace('`', "")
                        } else {
                            name
                        }
                    })
                    .collect();
            let equation = equation.and_then(|row| system.source(row)).map(|own| {
                let text = model.equation_text(own).filter(|text| !text.contains('#'));
                (owner(model, &own.owner), text, own.origin.clone())
            });
            let same =
                |own: &&mut FailedIteration| own.variables == variables && own.equation == equation;
            match found.iter_mut().find(same) {
                Some(own) => own.count += count,
                None => found.push(FailedIteration { variables, equation, count: *count }),
            }
        }
        found.sort_by_key(|own| std::cmp::Reverse(own.count));
        found
    }
}

impl Counts {
    /// Notes a step whose equations could not be solved, if somebody asked.
    pub fn fail(&mut self, plan: usize, unknowns: &[SymbolId], equations: &[usize]) {
        if self.shared.is_some() {
            let unknowns = unknowns.iter().take(WORST).copied().collect();
            let place = (plan, unknowns, equations.first().copied());
            *self.failures.entry(place).or_insert(0) += 1;
        }
    }
}
