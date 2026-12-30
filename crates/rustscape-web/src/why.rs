//! Why a run did what it did, which a build with the feature `analyses` answers.
//!
//! The run that somebody asks about was made by another engine. Runs repeat to the
//! last bit, so this one makes it again from its plan, in parts between which the
//! page can say how far it is. The answer is that of `rustscape why`, as lines that a
//! page only has to show.

use rustscape::Origin;
use rustscape::session::{
    CauseKind, CompiledModel, Determination, ExplainedChange, ExplainedValue, Finding, Inquiry,
    Options, Outcome, SlowStretch, read_changes,
};
use rustscape::solver::AskedVariable;
use rustscape::units::{Dimension, Unit};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::engine::{Engine, Plan};

/// How many lines of one kind there are at most. More of them have hardly a share.
const LISTED: usize = 12;
/// The same for a slow stretch, which has several kinds.
const FEW: usize = 6;
/// How many variables of a line can be asked about next.
const NEXT: usize = 6;

/// What the page can do with a question.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Act {
    /// Begins to look for an answer: with a name and two equal times why the variable
    /// has its value then, with a name and a span what its change comes from, and
    /// without a name what made the span slow.
    Ask,
    /// Goes on for some steps of the solver. The answer has the field `done`, and if
    /// that is false the `time` that was reached.
    Advance,
}

/// A question of the page about a run. This is no enum with fields: reading one inside
/// the enum of all requests needs the code for a plan a second time.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    act: Act,
    /// The plan of the run.
    plan: Option<Box<Plan>>,
    /// What `results` said with `steered`.
    changes: Option<String>,
    name: Option<String>,
    /// Times in seconds.
    #[serde(default)]
    from: f64,
    #[serde(default)]
    to: f64,
    #[serde(default)]
    steps: usize,
}

/// What is there between two requests.
#[derive(Debug, Default)]
pub struct Asking {
    /// The model of the last question. The next one is mostly about the same run.
    model: Option<(Box<Plan>, CompiledModel)>,
    inquiry: Option<Inquiry>,
}

impl Asking {
    pub const fn new() -> Self {
        Self { model: None, inquiry: None }
    }
}

impl Engine {
    pub(crate) fn why(&mut self, action: Action) -> Outcome<Value> {
        let Action { act, plan, changes, name, from, to, steps } = action;
        match (act, plan) {
            (Act::Ask, Some(plan)) => {
                self.asking.inquiry = None;
                let known = self.asking.model.take().filter(|(own, _)| *own == plan);
                let model = match known {
                    Some((_, model)) => model,
                    None => {
                        self.compile(&plan.text, &plan.files, &plan.parameters, &plan.faults)?.2
                    }
                };
                let options = plan.options()?;
                // Everything else that is recorded would only need memory.
                let all = model.variables();
                let own = all.iter().find(|own| Some(&own.name) == name.as_ref());
                let record = own.or(all.first()).map(|own| own.name.clone());
                let options =
                    Options { record: record.into_iter().collect(), energy: false, ..options };
                let mut run = model.simulate(&options)?;
                for (name, value, unit) in &plan.inputs {
                    run.set(name, *value, unit.as_deref())?;
                }
                if let Some(changes) = changes {
                    run.repeat(&read_changes(&changes)?)?;
                }
                self.asking.model = Some((plan, model));
                self.asking.inquiry = Some(run.inquire(name.as_deref(), from, to)?);
                Ok(json!({"ok": true}))
            }
            _ => {
                let Some(own) = &mut self.asking.inquiry else {
                    let text = "nothing was asked yet";
                    return Err(rustscape::Diagnostic::error("invalid-request", text).into());
                };
                let found = own.advance(steps);
                let time = own.time();
                if !matches!(found, Ok(None)) {
                    // Its memory is needed for others.
                    self.asking.inquiry = None;
                }
                Ok(match found? {
                    None => json!({"ok": true, "done": false, "time": time}),
                    Some(Finding::Value(own)) => value(&own),
                    Some(Finding::Change(own)) => change(&own),
                    Some(Finding::Slow(own)) => slow(&own),
                })
            }
        }
    }
}

/// A number as in all answers.
fn number(value: f64) -> String {
    let unit = Unit::si(Dimension::NONE);
    AskedVariable { name: String::new(), component: String::new(), unit, size: 1.0 }.shown(value)
}

/// A line of an answer.
struct Line(Value);

impl Line {
    fn new(kind: &str, amount: &str, text: &str) -> Self {
        Self(json!({"kind": kind, "level": 0, "amount": amount, "text": text}))
    }

    /// Its number in SI units, for programs.
    fn valued(mut self, value: f64) -> Self {
        self.0["value"] = json!(value);
        self
    }

    fn at(mut self, component: &str, origin: Option<&Origin>) -> Self {
        self.0["component"] = json!(component);
        if let Some(Origin::Source { file, line, column }) = origin {
            self.0["place"] = json!({"file": &**file, "line": line, "column": column, "text": ""});
        }
        self
    }

    /// The variables to ask about next.
    fn about<'n>(mut self, names: impl IntoIterator<Item = &'n String>) -> Self {
        self.0["next"] = names.into_iter().take(NEXT).cloned().collect();
        self
    }
}

fn answer(question: &str, title: &str, note: &str, lines: Vec<Line>) -> Value {
    let lines: Vec<Value> = lines.into_iter().map(|own| own.0).collect();
    json!({
        "ok": true, "done": true, "question": question, "title": title, "note": note,
        "lines": lines
    })
}

/// The line for what is left over, and for what has no place in the list.
fn rest(kind: &str, amount: &str, value: f64, text: &str) -> Line {
    Line::new(kind, amount, text).valued(value)
}

fn quoted(text: Option<&str>) -> String {
    text.map_or_else(|| "a long expression".to_owned(), |own| format!("`{own}`"))
}

/// Says why a value is what it is, and for a state why it changes.
fn value(own: &ExplainedValue) -> Value {
    let mut lines = Vec::new();
    behind(own, 0, &mut lines);
    answer("value", &title(own), note(own), lines)
}

fn title(own: &ExplainedValue) -> String {
    let asked = &own.quantity;
    // The terms of the equation are in kelvins then.
    let parts = if asked.unit.offset() != 0.0 && own.equation.is_some() {
        format!(" ({})", asked.difference(own.value))
    } else {
        String::new()
    };
    format!("`{}` is {}{parts} at {} s", asked.name, asked.shown(own.value), number(own.time))
}

fn note(own: &ExplainedValue) -> &'static str {
    match own.determination {
        Determination::Equation => "",
        Determination::Group => "It is determined together with others. None of them comes first.",
        Determination::State => {
            "It is a state: its value comes from its past. What makes it change now is below."
        }
        Determination::Input => "It is an input, whose value comes from outside.",
        Determination::Parameter => "It is a parameter.",
        Determination::Signal => "It is a signal made from the past.",
        Determination::Event if own.event.is_some() => {
            "Only events change it. It has this value since the last one."
        }
        Determination::Event => "Only events change it. It has this value from the start.",
    }
}

fn behind(own: &ExplainedValue, level: u32, lines: &mut Vec<Line>) {
    let (first, asked) = (lines.len(), &own.quantity);
    if let Some(event) = &own.event {
        let text = format!("{} at {} s", event.description, number(event.time));
        let line = Line::new("event", "", &text);
        lines.push(line.at(&event.component, Some(&event.origin)));
    }
    if let Some(group) = &own.group {
        for (component, share) in group.shares.iter().take(LISTED) {
            let text = format!("enters the group at `{component}`");
            let line = Line::new("share", &asked.difference(*share), &text);
            lines.push(line.valued(*share).at(component, None));
        }
        let others = group.variables.iter().filter(|name| **name != asked.name);
        let more = group.count.saturating_sub(NEXT + 1);
        let more = if more > 0 { format!(", and {more} more") } else { String::new() };
        lines.push(Line::new("group", "", &format!("The others{more}")).about(others));
    }
    if let Some(equation) = &own.equation {
        let form = if equation.differentiated { ", as it changes with time" } else { "" };
        let text = format!("{}{form}", quoted(equation.text.as_deref()));
        let line = Line::new("equation", "", &text);
        lines.push(line.at(&equation.component, Some(&equation.origin)));
        for condition in &own.conditions {
            let not = if condition.holds { "" } else { "not " };
            let text = format!("where {not}{}", quoted(condition.text.as_deref()));
            lines.push(Line::new("condition", "", &text));
        }
        let amount = |value: f64| if own.solved { asked.difference(value) } else { number(value) };
        for term in own.terms.iter().take(LISTED) {
            let line = Line::new("term", &amount(term.value), &quoted(term.text.as_deref()));
            let line = line.valued(term.value).at(&term.component, Some(&term.origin));
            lines.push(line.about(term.variables.iter().map(|own| &own.0)));
        }
        if let Some(more) = own.terms.get(LISTED..).filter(|own| !own.is_empty()) {
            let sum = more.iter().map(|term| term.value).sum();
            lines.push(rest("more", &amount(sum), sum, &format!("{} more terms", more.len())));
        }
        if own.is_incomplete() {
            lines.push(rest("rest", &amount(own.remainder), own.remainder, "not explained"));
        }
        if !own.solved {
            lines.push(Line::new("note", "", "These add up to zero."));
        }
    }
    lines[first..].iter_mut().for_each(|line| line.0["level"] = json!(level));
    if let Some(rate) = &own.rate {
        let name = &rate.quantity.name;
        let line = Line::new("rate", &rate.quantity.shown(rate.value), &format!("`{name}`"));
        let mut line = line.valued(rate.value).at(&rate.quantity.component, Some(&rate.origin));
        line.0["level"] = json!(level);
        lines.push(line);
        behind(rate, level + 1, lines);
    }
}

/// Says what a change comes from. A large remainder is said first.
fn change(own: &ExplainedChange) -> Value {
    let asked = &own.quantity;
    let title = format!(
        "`{}` changes by {} from {} s to {} s",
        asked.name,
        asked.difference(own.change()),
        number(own.from),
        number(own.to)
    );
    let left = asked.difference(own.remainder);
    let doubt = if own.doubtful {
        format!(" {left} of it are not explained: the causes below are not enough.")
    } else {
        String::new()
    };
    let (before, after) = (asked.shown(own.before), asked.shown(own.after));
    let note = format!("From {before} to {after}.{doubt}");
    let mut lines = Vec::new();
    for cause in own.causes.iter().take(LISTED) {
        let (name, time) = (&cause.name, cause.time.map_or_else(String::new, number));
        let (text, is_variable) = match (cause.kind, cause.count) {
            (CauseKind::State, _) => (format!("`{name}`, which was changing already"), true),
            (CauseKind::Time, _) => (format!("the time in {name}"), false),
            (CauseKind::Event, 0 | 1) => (format!("{name} at {time} s"), false),
            (CauseKind::Event, count) => (format!("{name}, {count} times from {time} s on"), false),
            (kind, _) => (format!("the {} `{name}`", kind.name()), true),
        };
        let line = Line::new(cause.kind.name(), &asked.difference(cause.contribution), &text);
        let line = line.valued(cause.contribution).at(&cause.component, Some(&cause.origin));
        lines.push(line.about(is_variable.then_some(name)));
    }
    if let Some(more) = own.causes.get(LISTED..).filter(|own| !own.is_empty()) {
        let sum = more.iter().map(|cause| cause.contribution).sum();
        let text = format!("{} more causes", more.len());
        lines.push(rest("more", &asked.difference(sum), sum, &text));
    }
    if !own.doubtful {
        lines.push(rest("rest", &left, own.remainder, "not explained"));
    }
    answer("change", &title, &note, lines)
}

/// Says what the steps of a stretch were spent on.
fn slow(own: &SlowStretch) -> Value {
    let work = own.work;
    let title = format!("{} steps from {} s to {} s", work.steps, number(own.from), number(own.to));
    let before = own
        .mean_step_before
        .map_or_else(String::new, |before| format!(", and {} s before", number(before)));
    let note = format!(
        "A step has {} s on average{before}. There were {} rejected steps, {} iterations and {} \
         events.",
        number(own.mean_step),
        work.rejected_steps,
        work.newton_iterations,
        work.events
    );
    let times = |count: u64| format!("{count} x");
    let mut lines = Vec::new();
    for event in own.conditions.iter().take(FEW) {
        let line = Line::new("event", &times(event.count), &event.description);
        lines.push(line.at(&event.component, Some(&event.origin)));
    }
    for limit in own.limits.iter().take(FEW) {
        let text = format!("steps limited by the error of `{}`", limit.variable);
        let line = Line::new("limit", &limit.count.to_string(), &text);
        lines.push(line.at(&limit.component, Some(&limit.origin)).about([&limit.variable]));
    }
    for failed in own.failed.iter().take(FEW) {
        let count = failed.count.to_string();
        let line = match &failed.equation {
            Some((component, text, origin)) => {
                let text = format!(
                    "steps not solved at once, with the largest error in {}",
                    quoted(text.as_deref())
                );
                Line::new("failed", &count, &text).at(component, Some(origin))
            }
            None => Line::new("failed", &count, "steps not solved at once"),
        };
        lines.push(line.about(&failed.variables));
    }
    for part in own.profile.components.iter().filter(|own| own.work.steps > 0).take(FEW) {
        let text = format!("steps belong to `{}`", part.component);
        let line = Line::new("component", &part.work.steps.to_string(), &text);
        lines.push(line.at(&part.component, None));
    }
    answer("slow", &title, &note, lines)
}
