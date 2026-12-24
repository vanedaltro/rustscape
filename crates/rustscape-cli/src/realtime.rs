//! `rustscape realtime`: recommends settings for steps with a fixed cost.

use std::fmt::Write;
use std::sync::Arc;

use rustscape::compiler::{Options, compile};
use rustscape::realtime::{Advice, Goal, Method, Trial, advise};

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::time;
use crate::report::print;
use crate::run::{Context, only_component, overrides};
use crate::{Outcome, Verdict, check, files, refuse};

pub const COMMAND: Command = Command {
    name: "realtime",
    summary: "Recommend step size and iterations for steps with a fixed cost.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::with(
            "--accuracy",
            "PERCENT",
            "largest error of a variable relative to its largest value (default: 1%)",
        ),
        Flag::with("--stop", "TIME", "how long to simulate, as in `5 ms` (default: 10 s)"),
        Flag::list(
            "--variable",
            "NAME",
            "a variable that needs the accuracy, as in `motor.w` (default: all that are\n\
             integrated)",
        ),
        Flag::with("--method", "NAME", "`backward-euler` (default) or `trapezoidal`"),
        Flag::with(
            "--max-step",
            "TIME",
            "longest step to try (default: a tenth of the time to simulate)",
        ),
        Flag::with(
            "--most-steps",
            "NUMBER",
            "try no step with which the run has more steps than this (default: 200000)",
        ),
        Flag::list("--set", "NAME=VALUE", "change a parameter, as for `rustscape run`"),
        check::LIBRARY,
    ],
    notes: "\
Runs the model with variable steps and tight tolerances and compares constant
steps of different lengths with it. Recommends the longest step that reaches the
accuracy, with the fewest iterations. An event may be one step late. The time to
simulate should contain everything that matters, such as every kind of event.

The exit code is 1 if no step reaches the accuracy or if the model cannot run at a
fixed cost.

examples:
  rustscape realtime bench.scape --stop \"50 ms\"
  rustscape realtime models pumps.gear --accuracy 0.1% --method trapezoidal
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component)),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let overrides = overrides(arguments)?;
    let goal = goal(arguments)?;
    let path = files::root(path)?;
    let project = check::project(arguments, std::slice::from_ref(&path))?;
    let name = match component {
        Some(name) => name.to_string_lossy().into_owned(),
        None => only_component(&path)?,
    };
    let context = Context { project: &project, overrides: &overrides };
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let model = match project.model(&name, &given) {
        Ok(model) => model,
        Err(errors) => return Ok(context.fail(&errors)),
    };
    context.tell(&model.warnings);
    let advice = compile(&model, &Options::default())
        .and_then(|compiled| advise(&Arc::new(compiled), &goal));
    match advice {
        Ok(advice) => print(&table(&advice))?,
        Err(errors) => return Ok(context.fail(&errors)),
    }
    Ok(Verdict::Good)
}

fn goal(arguments: &Arguments) -> Outcome<Goal> {
    let stop = time(arguments, "--stop")?.unwrap_or(10.0);
    let mut goal = Goal::new(accuracy(arguments)?.unwrap_or(0.01), stop);
    goal.largest_step = time(arguments, "--max-step")?;
    goal.variables = arguments.texts("--variable")?.into_iter().map(str::to_owned).collect();
    goal.method = match arguments.text("--method")? {
        None | Some("backward-euler") => Method::BackwardEuler,
        Some("trapezoidal") => Method::Trapezoidal,
        Some(other) => {
            return refuse(format!(
                "there is no method `{other}` with a fixed cost; there are `backward-euler` and \
                 `trapezoidal`"
            ));
        }
    };
    if let Some(text) = arguments.text("--most-steps")? {
        goal.most_steps = match text.trim().parse() {
            Ok(number) if number > 0 => number,
            _ => {
                let text = format!("`--most-steps` needs a positive whole number, not `{text}`");
                return refuse(text);
            }
        };
    }
    Ok(goal)
}

/// The sign is required: without it, `1` could mean one percent or everything.
fn accuracy(arguments: &Arguments) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text("--accuracy")? else { return Ok(None) };
    let number = text.trim().strip_suffix('%').and_then(|number| number.trim().parse().ok());
    match number {
        Some(number) if number > 0.0 && f64::is_finite(number) => Ok(Some(number / 100.0)),
        _ => refuse(format!("`--accuracy` needs a positive share such as `1%`, not `{text}`")),
    }
}

/// The runs that were compared and the recommendation.
fn table(advice: &Advice) -> String {
    let mut text = format!("{:>12}  {:>10}  worst variable\n", "step in s", "error");
    // Events that are too close to each other leave the error open.
    let percent = |error: f64| {
        if error.is_finite() { format!("{:.3} %", 100.0 * error) } else { "unknown".to_owned() }
    };
    for Trial { settings, error, variable, .. } in &advice.tried {
        let share = percent(*error);
        let _ = writeln!(text, "{:>12}  {share:>10}  {variable}", settings.step);
    }
    let Trial { settings, error, variable, flagged, operations } = &advice.best;
    let method = match settings.method {
        Method::BackwardEuler => "backward-euler",
        Method::Trapezoidal => "trapezoidal",
    };
    text += "\nrecommended:\n";
    for (name, value) in [
        ("step", format!("{} s", settings.step)),
        ("method", method.to_owned()),
        ("Newton iterations", settings.newton_iterations.to_string()),
        ("iterations over conditions", settings.mode_iterations.to_string()),
        ("events in a step", settings.event_iterations.to_string()),
        ("iterations for impulses", settings.impulse_iterations.to_string()),
        ("tolerance", settings.tolerance.to_string()),
        ("error", format!("{} for {variable}", percent(*error))),
        ("operations in a step", operations.to_string()),
        ("steps with a warning flag", flagged.to_string()),
    ] {
        let _ = writeln!(text, "  {name:<28}{value}");
    }
    text
}
