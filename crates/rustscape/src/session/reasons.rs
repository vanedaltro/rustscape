//! Explanations as one list, which has the same form for all questions and in
//! all languages.

use serde_json::{Value, json};

use crate::Origin;
use crate::analysis::si_unit;
use crate::solver::{AskedVariable, ExplainedChange, ExplainedValue, SlowStretch, Work};

/// One line of an [`Explanation`]. What `kind` means depends on the question:
///
/// - for a value: `equation`, the equation that determines it; `term`, a term of
///   this equation; `condition`, one that chooses the form of the equation;
///   `variable`, one that is determined together with it; `share`, what enters
///   such a group at a component; `event`, what gave it the value; and `rate`,
///   the derivative of a state, with its own lines one level deeper;
/// - for a change: `state`, `input`, `parameter`, `event`, `signal` and `time`, as
///   [`CauseKind`](super::CauseKind);
/// - for a slow stretch: `work` with the names `steps`, `rejected`, `iterations` and
///   `events`; `limit`, a variable whose error limited steps; `event`, a condition
///   that caused events; `failed`, an equation that could not be solved at once;
///   and `component`, how many steps belong to it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Reason {
    /// What it is.
    pub kind: String,
    /// How deep it lies: 0, or more for reasons behind a `rate`.
    pub level: u32,
    /// The variable, term, equation or condition. Empty if its text is too long
    /// to be useful.
    pub name: String,
    /// The component that it belongs to; the name of the model for the outermost.
    pub component: String,
    /// Where it was written, or what it was made from. Empty if it has no place.
    pub place: String,
    /// The file of the place, or empty if there is none.
    pub file: String,
    /// The line of the place, counted from one, or 0.
    pub line: u32,
    /// The column of the place, counted from one, or 0.
    pub column: u32,
    /// What it contributes, or its value, in SI units. For a condition 1 if it
    /// holds and 0 if not. NaN if it has none.
    pub value: f64,
    /// When it happened first, in seconds, or NaN.
    pub time: f64,
    /// How often it happened, or 0 if that has no meaning.
    pub count: u64,
    /// The variables to ask about next.
    pub variables: Vec<String>,
}

/// The answer to a question about a run: why a variable has a value, why it
/// changes, or why a stretch is slow. Make it from the answer of
/// [`explain_value`](super::Simulation::explain_value),
/// [`explain_change`](super::Simulation::explain_change) or
/// [`explain_slow`](super::Simulation::explain_slow).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Explanation {
    /// The question: `value`, `change` or `slow`.
    pub question: String,
    /// The variable, or empty for a slow stretch.
    pub name: String,
    /// The component that the variable belongs to, or empty.
    pub component: String,
    /// The unit in which the variable was declared.
    pub unit: String,
    /// The SI unit of all values.
    pub si_unit: String,
    /// What determines a value: `equation`, `group`, `state`, `event`, `input`,
    /// `parameter` or `signal`. Empty for the other questions.
    pub determination: String,
    /// When the span begins, in seconds, or the moment of a value.
    pub from: f64,
    /// When the span ends, in seconds, or the moment of a value.
    pub to: f64,
    /// The value at the beginning; NaN for a value at one moment. For a slow
    /// stretch, the mean step before it, or NaN.
    pub before: f64,
    /// The value at the end. For a slow stretch, its mean step.
    pub after: f64,
    /// What the contributions leave of the change, or the terms of the value.
    pub remainder: f64,
    /// Whether more than a tenth of a change is not explained.
    pub doubtful: bool,
    /// Whether the terms add up to the value. If the equation cannot be solved for
    /// the variable, they add up to zero.
    pub solved: bool,
    /// The reasons, for each kind the largest first.
    pub reasons: Vec<Reason>,
    /// The answer for people.
    pub text: String,
}

impl Reason {
    fn new(kind: &str, name: impl Into<String>, component: &str, origin: Option<&Origin>) -> Self {
        let (file, line, column) = match origin {
            Some(Origin::Source { file, line, column }) => (file.to_string(), *line, *column),
            _ => (String::new(), 0, 0),
        };
        Self {
            kind: kind.to_owned(),
            level: 0,
            name: name.into(),
            component: component.to_owned(),
            place: origin.map_or_else(String::new, ToString::to_string),
            file,
            line,
            column,
            value: f64::NAN,
            time: f64::NAN,
            count: 0,
            variables: Vec::new(),
        }
    }

    fn valued(self, value: f64) -> Self {
        Self { value, ..self }
    }

    fn counted(self, count: u64) -> Self {
        Self { count, ..self }
    }

    fn after(self, time: Option<f64>) -> Self {
        Self { time: time.unwrap_or(f64::NAN), ..self }
    }

    fn about(self, variables: Vec<String>) -> Self {
        Self { variables, ..self }
    }

    fn to_json(&self) -> Value {
        json!({
            "kind": self.kind,
            "level": self.level,
            "name": self.name,
            "component": self.component,
            "place": self.place,
            "file": self.file,
            "line": self.line,
            "column": self.column,
            "value": self.value,
            "time": self.time,
            "count": self.count,
            "variables": self.variables,
        })
    }
}

impl Explanation {
    fn new(question: &str, quantity: Option<&AskedVariable>, from: f64, to: f64) -> Self {
        let text = |own: fn(&AskedVariable) -> String| quantity.map_or_else(String::new, own);
        Self {
            question: question.to_owned(),
            name: text(|own| own.name.clone()),
            component: text(|own| own.component.clone()),
            unit: quantity.map_or_else(|| "s".to_owned(), |own| own.unit.to_string()),
            si_unit: quantity
                .map_or_else(|| "s".to_owned(), |own| si_unit(&own.unit, 0).to_string()),
            determination: String::new(),
            from,
            to,
            before: f64::NAN,
            after: f64::NAN,
            remainder: 0.0,
            doubtful: false,
            solved: true,
            reasons: Vec::new(),
            text: String::new(),
        }
    }

    /// The answer as a text in JSON, with the names of the fields. A number that is
    /// missing is `null`.
    #[must_use]
    pub fn to_json(&self) -> String {
        let reasons: Vec<Value> = self.reasons.iter().map(Reason::to_json).collect();
        let all = json!({
            "question": self.question,
            "name": self.name,
            "component": self.component,
            "unit": self.unit,
            "si_unit": self.si_unit,
            "determination": self.determination,
            "from": self.from,
            "to": self.to,
            "before": self.before,
            "after": self.after,
            "remainder": self.remainder,
            "doubtful": self.doubtful,
            "solved": self.solved,
            "reasons": reasons,
            "text": self.text,
        });
        serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
    }
}

/// Writes the answer for people.
impl std::fmt::Display for Explanation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// What is behind a value, and behind the derivative of a state.
fn behind(own: &ExplainedValue, level: u32, reasons: &mut Vec<Reason>) {
    let first = reasons.len();
    let component = &own.quantity.component;
    if let Some(event) = &own.event {
        let reason =
            Reason::new("event", &event.description, &event.component, Some(&event.origin));
        reasons.push(reason.valued(own.value).after(Some(event.time)));
    }
    if let Some(equation) = &own.equation {
        let text = equation.text.clone().unwrap_or_default();
        let reason = Reason::new("equation", text, &equation.component, Some(&equation.origin));
        reasons.push(reason.valued(own.value));
        for condition in &own.conditions {
            let text = condition.text.clone().unwrap_or_default();
            let reason =
                Reason::new("condition", text, &equation.component, Some(&equation.origin));
            reasons.push(reason.valued(f64::from(condition.holds)));
        }
    }
    for term in &own.terms {
        let text = term.text.clone().unwrap_or_default();
        let names = term.variables.iter().map(|own| own.0.clone()).collect();
        let reason = Reason::new("term", text, &term.component, Some(&term.origin));
        reasons.push(reason.valued(term.value).about(names));
    }
    if let Some(group) = &own.group {
        for name in &group.variables {
            reasons.push(Reason::new("variable", name, component, None).about(vec![name.clone()]));
        }
        for (component, share) in &group.shares {
            reasons.push(Reason::new("share", component, component, None).valued(*share));
        }
    }
    if let Some(rate) = &own.rate {
        let asked = &rate.quantity;
        let reason = Reason::new("rate", &asked.name, &asked.component, Some(&rate.origin));
        reasons.push(reason.valued(rate.value).about(vec![asked.name.clone()]));
    }
    reasons[first..].iter_mut().for_each(|reason| reason.level = level);
    if let Some(rate) = &own.rate {
        behind(rate, level + 1, reasons);
    }
}

impl From<&ExplainedValue> for Explanation {
    fn from(own: &ExplainedValue) -> Self {
        let mut reasons = Vec::new();
        behind(own, 0, &mut reasons);
        Self {
            determination: own.determination.name().to_owned(),
            after: own.value,
            remainder: own.remainder,
            solved: own.solved,
            reasons,
            text: own.to_string(),
            ..Self::new("value", Some(&own.quantity), own.time, own.time)
        }
    }
}

impl From<&ExplainedChange> for Explanation {
    fn from(own: &ExplainedChange) -> Self {
        let reasons = own.causes.iter().map(|cause| {
            let kind = cause.kind.name();
            let names =
                if matches!(kind, "event" | "time") { vec![] } else { vec![cause.name.clone()] };
            Reason::new(kind, &cause.name, &cause.component, Some(&cause.origin))
                .valued(cause.contribution)
                .after(cause.time)
                .counted(cause.count)
                .about(names)
        });
        Self {
            before: own.before,
            after: own.after,
            remainder: own.remainder,
            doubtful: own.doubtful,
            reasons: reasons.collect(),
            text: own.to_string(),
            ..Self::new("change", Some(&own.quantity), own.from, own.to)
        }
    }
}

impl From<&SlowStretch> for Explanation {
    fn from(own: &SlowStretch) -> Self {
        let Work { steps, rejected_steps, newton_iterations, events } = own.work;
        let work = [
            ("steps", steps),
            ("rejected", rejected_steps),
            ("iterations", newton_iterations),
            ("events", events),
        ];
        let work = work.map(|(name, count)| Reason::new("work", name, "", None).counted(count));
        let limits = own.limits.iter().map(|own| {
            Reason::new("limit", &own.variable, &own.component, Some(&own.origin))
                .counted(own.count)
                .about(vec![own.variable.clone()])
        });
        let conditions = own.conditions.iter().map(|own| {
            Reason::new("event", &own.description, &own.component, Some(&own.origin))
                .counted(own.count)
        });
        let failed = own.failed.iter().map(|own| {
            let reason = match &own.equation {
                Some((component, text, origin)) => {
                    Reason::new("failed", text.clone().unwrap_or_default(), component, Some(origin))
                }
                None => Reason::new("failed", "", "", None),
            };
            reason.counted(own.count).about(own.variables.clone())
        });
        let components = own.profile.components.iter().map(|own| {
            Reason::new("component", &own.component, &own.component, None).counted(own.work.steps)
        });
        let all = work.into_iter().chain(limits).chain(conditions).chain(failed).chain(components);
        Self {
            before: own.mean_step_before.unwrap_or(f64::NAN),
            after: own.mean_step,
            reasons: all.collect(),
            text: own.to_string(),
            ..Self::new("slow", None, own.from, own.to)
        }
    }
}
