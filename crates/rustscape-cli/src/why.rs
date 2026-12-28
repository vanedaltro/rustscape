//! `rustscape why`: says what is behind a value, a change or a slow stretch.

use std::path::Path;

use rustscape::session::{Explanation, Options, Simulation, read_changes, seconds};

use crate::arguments::{Arguments, Command, Flag};
use crate::faults::FAULT;
use crate::quantity::time;
use crate::report::print;
use crate::run::{PHASOR, compiling, fail, model, options};
use crate::{Outcome, Verdict, check, osdi, refuse, unit};

pub const COMMAND: Command = Command {
    name: "why",
    summary: "Explain a value, a change or a slow stretch of a run.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::with("--of", "NAME", "the variable to explain, as in `source.i`"),
        Flag::with(
            "--at",
            "TIME",
            "explain its value at this time, as in `5 ms`; without a time, at the end",
        ),
        Flag::with("--from", "TIME", "explain what happens from this time on (default: 0 s)"),
        Flag::with("--to", "TIME", "and until this one (default: the end of the run)"),
        Flag::list("--set", "NAME=VALUE", "change a parameter or a start value, as for `run`"),
        FAULT,
        Flag::with(
            "--stop",
            "TIME",
            "when the run ends, as for `run`; without it, at the last time of the question, or after 10 s",
        ),
        Flag::with(
            "--changes",
            "FILE",
            "change inputs as this file of `rustscape run --save-changes` says",
        ),
        Flag::list("--tunable", "NAME", "a parameter that the file changes during the run"),
        Flag::with("--format", "NAME", "what to print: `text` (default) or `json`"),
        Flag::with("--rtol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--atol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--method", "NAME", "as for `rustscape run`"),
        Flag::with("--max-step", "TIME", "longest step of the solver"),
        Flag::with("--fixed-step", "TIME", "steps of this length, without a check of their errors"),
        Flag::switch("--conserve-impulses", "as for `rustscape run`"),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        unit::FLAGS[0],
        unit::FLAGS[1],
        unit::FLAGS[2],
        unit::FLAGS[3],
        unit::FLAGS[4],
        osdi::FLAGS[0],
        osdi::FLAGS[1],
        check::ROBOT,
        check::MESHES,
        PHASOR[0],
        PHASOR[1],
    ],
    notes: "\
PATH and COMPONENT are as for `rustscape run`. The command makes the same run and
answers one question about it:

- `--of NAME --at TIME`: the equation that determines the variable at this time,
  with the value, component and place of each term. Variables that are determined
  together are named as a group; none of them comes first.
- `--of NAME --from TIME --to TIME`: how much of a change comes from states that
  were changing already, from inputs, from the time and from events. What remains is
  always shown, and comes first if it is more than a tenth of the change.
- `--from TIME --to TIME`: what made this stretch slow: which variables limited the
  steps, which events came again and again, and which equations could not be solved
  at once.

To follow a cause, ask about the variables in the answer. The answer goes to
standard output, messages to standard error. If the run fails, the exit code is 1;
what happened before that is explained all the same. docs/why.md finds three faults this
way.

examples:
  rustscape why bench.scape --of source.i --at \"5 ms\"
  rustscape why bench.scape --of coil.v --from \"4.9 ms\" --to \"5.1 ms\"
  rustscape why valve.scape --from 2 --to 3 --format json
",
    work,
};

/// What was asked.
enum Question<'a> {
    Value(&'a str, f64),
    Change(&'a str, f64, f64),
    Slow(f64, f64),
}

/// A time that can be zero, the start of the run.
fn moment(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    let text = arguments.text(name)?;
    if text.is_some_and(|text| seconds(text).is_ok_and(|time| time == 0.0)) {
        return Ok(Some(0.0));
    }
    time(arguments, name)
}

fn question<'a>(arguments: &'a Arguments, stop: f64) -> Outcome<Question<'a>> {
    let at = moment(arguments, "--at")?;
    let span = (moment(arguments, "--from")?, moment(arguments, "--to")?);
    let span = match span {
        (None, None) => None,
        (from, to) => Some((from.unwrap_or(0.0), to.unwrap_or(stop))),
    };
    if let Some((from, to)) = span
        && from >= to
    {
        return refuse(format!("a span from {from} s to {to} s does not go forward"));
    }
    match (arguments.text("--of")?, at, span) {
        (_, Some(_), Some(_)) => {
            refuse("`--at` asks about a value, `--from` and `--to` about a span; choose one")
        }
        (Some(name), at, None) => Ok(Question::Value(name, at.unwrap_or(stop))),
        (Some(name), None, Some((from, to))) => Ok(Question::Change(name, from, to)),
        (None, None, Some((from, to))) => Ok(Question::Slow(from, to)),
        (None, ..) => {
            refuse("name a variable with `--of`, or a stretch of the run with `--from` and `--to`")
        }
    }
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let mut options = options(arguments)?;
    let end = match question(arguments, options.stop)? {
        Question::Value(_, end) | Question::Change(_, _, end) | Question::Slow(_, end) => end,
    };
    // The steps of a run can depend on where it ends. Without `--stop`, nobody made
    // a longer one, and it could take very long.
    let end = if arguments.text("--stop")?.is_some() { options.stop.max(end) } else { end };
    options.stop = options.stop.max(end);
    let in_json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => {
            return refuse(format!("`--format` needs `text` or `json`, not `{other}`"));
        }
    };
    let changes = match arguments.raw("--changes") {
        None => Vec::new(),
        Some(path) => match std::fs::read_to_string(path) {
            Ok(text) => read_changes(&text)?,
            Err(problem) => {
                return refuse(format!("cannot read `{}`: {problem}", Path::new(path).display()));
            }
        },
    };
    let mut compiling = compiling(arguments)?;
    compiling.adjustable = arguments.texts("--tunable")?.into_iter().map(str::to_owned).collect();
    let Some(model) = model(arguments)? else { return Ok(Verdict::Bad) };
    let made = model.compile(&compiling).and_then(|compiled| {
        let mut run = compiled.simulate(&Options { profile: false, energy: false, ..options })?;
        run.repeat(&changes)?;
        Ok(run)
    });
    let run = match made {
        Ok(run) => run,
        Err(error) => return Ok(fail(&error)),
    };
    answer(arguments, run, end, in_json)
}

fn answer(arguments: &Arguments, mut run: Simulation, end: f64, json: bool) -> Outcome<Verdict> {
    let ended = run.advance_to(end);
    let reached = run.time();
    let answer = match question(arguments, run.options().stop)? {
        Question::Slow(from, to) if from < reached => {
            run.explain_slow(from, to.min(reached)).map(|own| Explanation::from(&own))
        }
        Question::Value(name, at) if at <= reached => {
            run.explain_value(name, at).map(|own| (&own).into())
        }
        Question::Change(name, from, to) if to <= reached => {
            run.explain_change(name, from, to).map(|own| (&own).into())
        }
        _ => return Ok(ended.map_or_else(|error| fail(&error), |_| Verdict::Bad)),
    };
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => return Ok(fail(&error)),
    };
    print(&if json { answer.to_json() } else { answer.text })?;
    Ok(ended.map_or_else(|error| fail(&error), |_| Verdict::Good))
}
