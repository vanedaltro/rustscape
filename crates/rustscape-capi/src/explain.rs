//! Why a run did what it did.

use std::ffi::CString;

use rustscape::session::{Explanation, Outcome, Reason, Simulation};

use crate::foreign::{Give, In, Made, Out, OutText, RecordOut, Text};
use crate::list::entry;
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{c_text, call, rustscape_status};

/// The answer to a question about a run. `docs/why.md` says what it means.
pub struct rustscape_explanation {
    _private: [u8; 0],
}

#[derive(Debug)]
struct Line {
    own: Reason,
    kind: CString,
    name: CString,
    component: CString,
    place: CString,
    file: CString,
    variables: Vec<CString>,
}

/// An answer with its texts for C.
#[derive(Debug)]
pub struct Answer {
    own: Explanation,
    question: CString,
    name: CString,
    component: CString,
    unit: CString,
    si_unit: CString,
    determination: CString,
    lines: Vec<Line>,
    text: CString,
    json: CString,
}

impl Answer {
    fn new(own: Explanation) -> Self {
        let line = |own: &Reason| Line {
            kind: c_text(&own.kind),
            name: c_text(&own.name),
            component: c_text(&own.component),
            place: c_text(&own.place),
            file: c_text(&own.file),
            variables: own.variables.iter().map(|name| c_text(name)).collect(),
            own: own.clone(),
        };
        Self {
            question: c_text(&own.question),
            name: c_text(&own.name),
            component: c_text(&own.component),
            unit: c_text(&own.unit),
            si_unit: c_text(&own.si_unit),
            determination: c_text(&own.determination),
            lines: own.reasons.iter().map(line).collect(),
            text: c_text(&own.text),
            json: c_text(&own.to_json()),
            own,
        }
    }
}

impl Opaque for rustscape_explanation {
    type Value = Answer;
    const NAME: &'static str = "explanation";
}

/// The head of an answer. Set `size` before asking for it. The texts belong to
/// the explanation. All values are in SI units, and NaN stands for a number that
/// is missing.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_answer {
    /// The size of this struct.
    pub size: usize,
    /// The question: `value`, `change` or `slow`.
    pub question: Text,
    /// The variable, or an empty text for a slow stretch.
    pub name: Text,
    /// The component that the variable belongs to, or an empty text.
    pub component: Text,
    /// The unit in which the variable was declared.
    pub unit: Text,
    /// The SI unit of all values.
    pub si_unit: Text,
    /// What determines a value: `equation`, `group`, `state`, `event`, `input`,
    /// `parameter` or `signal`. Empty for the other questions.
    pub determination: Text,
    /// When the span begins, in seconds, or the moment of a value.
    pub from: f64,
    /// When the span ends, in seconds, or the moment of a value.
    pub to: f64,
    /// The value at the beginning; NaN for a value at one moment. For a slow
    /// stretch, the mean step before it.
    pub before: f64,
    /// The value at the end. For a slow stretch, its mean step.
    pub after: f64,
    /// What the contributions leave of the change, or the terms of the value.
    pub remainder: f64,
    /// 1 if more than a tenth of a change is not explained, otherwise 0.
    pub doubtful: i32,
    /// 1 if the terms add up to the value. If the equation cannot be solved for
    /// the variable, they add up to zero, and this is 0.
    pub solved: i32,
    /// How many reasons there are.
    pub reason_count: usize,
}

/// One line of an answer. Set `size` before asking for it. The texts belong to
/// the explanation.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_reason {
    /// The size of this struct.
    pub size: usize,
    /// What it is. For a value: `equation`, `term`, `condition`, `variable`,
    /// `share`, `event` or `rate`. For a change: `state`, `input`, `parameter`,
    /// `event`, `signal` or `time`. For a slow stretch: `work`, `limit`, `event`,
    /// `failed` or `component`.
    pub kind: Text,
    /// The variable, term, equation or condition. Empty if its text is too long to
    /// be useful.
    pub name: Text,
    /// The component that it belongs to; the name of the model for the outermost.
    pub component: Text,
    /// Where it was written, or what it was made from. Empty without a place.
    pub place: Text,
    /// The file of the place, or an empty text.
    pub file: Text,
    /// The line of the place, counted from one, or 0.
    pub line: u32,
    /// The column of the place, counted from one, or 0.
    pub column: u32,
    /// What it contributes, or its value. For a condition 1 if it holds and 0 if
    /// not.
    pub value: f64,
    /// When it happened first, in seconds.
    pub time: f64,
    /// How often it happened, or 0 if that has no meaning.
    pub count: u64,
    /// How many variables there are to ask about next.
    pub variable_count: usize,
    /// How deep it lies: 0, or more for reasons behind a `rate`.
    pub level: u32,
    /// Leave this out.
    pub reserved: u32,
}

fn ask(
    simulation: In<rustscape_simulation>,
    explanation: &Made<rustscape_explanation>,
    question: impl FnOnce(&Simulation) -> Outcome<Explanation>,
) -> rustscape_status {
    call(|| {
        explanation.clear("explanation")?;
        explanation.put(Answer::new(with_simulation(simulation, |run| question(run))?));
        Ok(())
    })
}

/// Says why a variable has its value at a time in seconds: the equation that
/// determines it, with its terms. The run is made again up to this time, which
/// needs functions of the program that give the same results again; the
/// simulation itself stays as it is.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_explain_value(
    simulation: In<rustscape_simulation>,
    name: Text,
    time: f64,
    explanation: Made<rustscape_explanation>,
) -> rustscape_status {
    ask(simulation, &explanation, |run| Ok((&run.explain_value(name.get("name")?, time)?).into()))
}

/// Says what a change of a variable over a span comes from: states that were
/// changing already, inputs, the time and events. The contributions and the
/// remainder add up to the change.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_explain_change(
    simulation: In<rustscape_simulation>,
    name: Text,
    from: f64,
    to: f64,
    explanation: Made<rustscape_explanation>,
) -> rustscape_status {
    ask(simulation, &explanation, |run| {
        Ok((&run.explain_change(name.get("name")?, from, to)?).into())
    })
}

/// Says what made a span of the run slow: which variables limited the steps,
/// which events came again and again, and which equations could not be solved at
/// once.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_explain_slow(
    simulation: In<rustscape_simulation>,
    from: f64,
    to: f64,
    explanation: Made<rustscape_explanation>,
) -> rustscape_status {
    ask(simulation, &explanation, |run| Ok((&run.explain_slow(from, to)?).into()))
}

/// Gives the head of an answer.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_get(
    explanation: In<rustscape_explanation>,
    answer: RecordOut<rustscape_answer>,
) -> rustscape_status {
    call(|| {
        let found = explanation.get()?;
        let own = &found.own;
        let parts = rustscape_answer {
            size: 0,
            question: Text::of(&found.question),
            name: Text::of(&found.name),
            component: Text::of(&found.component),
            unit: Text::of(&found.unit),
            si_unit: Text::of(&found.si_unit),
            determination: Text::of(&found.determination),
            from: own.from,
            to: own.to,
            before: own.before,
            after: own.after,
            remainder: own.remainder,
            doubtful: i32::from(own.doubtful),
            solved: i32::from(own.solved),
            reason_count: found.lines.len(),
        };
        answer.put(&parts, "answer")
    })
}

/// Gives the number of reasons, which the head has as well.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_reason_count(
    explanation: In<rustscape_explanation>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(explanation.get()?.lines.len(), "count"))
}

/// Gives a reason. For each kind, the largest comes first.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_reason(
    explanation: In<rustscape_explanation>,
    index: usize,
    reason: RecordOut<rustscape_reason>,
) -> rustscape_status {
    call(|| {
        let found = explanation.get()?;
        let line = entry(&found.lines, index, "reason")?;
        let own = &line.own;
        let parts = rustscape_reason {
            size: 0,
            kind: Text::of(&line.kind),
            name: Text::of(&line.name),
            component: Text::of(&line.component),
            place: Text::of(&line.place),
            file: Text::of(&line.file),
            line: own.line,
            column: own.column,
            value: own.value,
            time: own.time,
            count: own.count,
            variable_count: line.variables.len(),
            level: own.level,
            reserved: 0,
        };
        reason.put(&parts, "reason")
    })
}

/// Gives the name of a variable to ask about next, by the index of its reason and
/// its own. It belongs to the explanation.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_variable(
    explanation: In<rustscape_explanation>,
    reason: usize,
    index: usize,
    name: OutText,
) -> rustscape_status {
    call(|| {
        let found = explanation.get()?;
        let line = entry(&found.lines, reason, "reason")?;
        name.put(entry(&line.variables, index, "variable")?, "name")
    })
}

/// Gives the answer for people, which belongs to the explanation.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_text(
    explanation: In<rustscape_explanation>,
    text: OutText,
) -> rustscape_status {
    call(|| text.put(&explanation.get()?.text, "text"))
}

/// Gives the answer as a text in JSON, which belongs to the explanation.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_json(
    explanation: In<rustscape_explanation>,
    json: OutText,
) -> rustscape_status {
    call(|| json.put(&explanation.get()?.json, "json"))
}

/// Releases an explanation.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_explanation_release(
    explanation: Give<rustscape_explanation>,
) -> rustscape_status {
    call(|| explanation.release())
}
