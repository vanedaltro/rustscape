//! `rustscape unit`: shows what a simulation unit offers. Also the options with
//! which other commands use units.

use std::fmt::Write;
use std::path::Path;
use std::time::Duration;

use rustscape::session::{Isolation, Project, Unit, UnitKind, UnitOptions, UnitPort, readable};

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::time;
use crate::report::print;
use crate::{Outcome, Verdict, refuse};

/// Options of `run` and `check` for units.
pub const FLAGS: [Flag; 5] = [
    Flag::list(
        "--unit",
        "[NAME=]FILE",
        "a simulation unit (`.fmu`) that the model uses as the component NAME (default:\n\
         the name of the file); code in it runs with your rights; can be given several\n\
         times",
    ),
    KIND,
    Flag::with(
        "--unit-step",
        "TIME",
        "for units with a solver inside: the time between exchanges of inputs and\n\
         outputs (default: what the unit suggests)",
    ),
    Flag::switch(
        "--isolate",
        "run each unit in a process of its own, so that a crash of it only ends the run",
    ),
    Flag::with(
        "--unit-timeout",
        "TIME",
        "with `--isolate`: how long a unit may take for one answer (default: 60 s)",
    ),
];

const KIND: Flag = Flag::with(
    "--unit-kind",
    "me|cs",
    "for units that offer both: `me` for Model Exchange, where the solver of\n\
     rustscape integrates (default), or `cs` for Co-Simulation with their own",
);

pub const COMMAND: Command = Command {
    name: "unit",
    summary: "Show the inputs, outputs and parameters of a simulation unit.",
    usage: "FILE [OPTION ...]",
    flags: &[KIND, Flag::switch("--source", "show the component that is made from it instead")],
    notes: "\
FILE is a unit of FMI 2.0 or 3.0. Nothing in it is run. Its name in a model is
that of the file, unless `--unit NAME=FILE` gives another one.

examples:
  rustscape unit engine.fmu
  rustscape run car.scape --unit engine.fmu
  rustscape run engine.fmu --set \"inertia=0.2\"
",
    work,
};

fn kind(arguments: &Arguments) -> Outcome<Option<UnitKind>> {
    match arguments.text("--unit-kind")? {
        None => Ok(None),
        Some("me") => Ok(Some(UnitKind::ModelExchange)),
        Some("cs") => Ok(Some(UnitKind::CoSimulation)),
        Some(other) => refuse(format!("`--unit-kind` is `me` or `cs`, not `{other}`")),
    }
}

/// Whether a path names a unit.
pub fn is_unit(path: &Path) -> bool {
    path.extension().is_some_and(|own| own.eq_ignore_ascii_case("fmu"))
}

/// What the arguments say about all units.
pub fn options(arguments: &Arguments) -> Outcome<UnitOptions> {
    let limit = time(arguments, "--unit-timeout")?;
    if limit.is_some() && !arguments.has("--isolate") {
        return refuse("`--unit-timeout` has a meaning only with `--isolate`");
    }
    let mut isolation = Isolation::default();
    if let Some(limit) = limit {
        let limit = Duration::try_from_secs_f64(limit).ok().filter(|own| !own.is_zero());
        let Some(limit) = limit else { return refuse("`--unit-timeout` must be positive") };
        isolation.time_limit = limit;
    }
    // This program can host them, whatever its file is called.
    isolation.program = std::env::current_exe().ok();
    Ok(UnitOptions {
        kind: kind(arguments)?,
        step: time(arguments, "--unit-step")?,
        isolation: arguments.has("--isolate").then_some(isolation),
        ..UnitOptions::default()
    })
}

/// Adds the units that the arguments name.
pub fn add(arguments: &Arguments, project: &mut Project) -> Outcome<()> {
    let options = options(arguments)?;
    for text in arguments.texts("--unit")? {
        let (name, path) = match text.split_once('=') {
            Some((name, path)) => (Some(name.trim()), path),
            None => (None, text),
        };
        project.add_unit(path, name, options.clone())?;
    }
    Ok(())
}

fn list(text: &mut String, title: &str, ports: &[UnitPort]) {
    if ports.is_empty() {
        return;
    }
    let _ = writeln!(text, "\n{title}:");
    let names = ports.iter().map(|port| port.name.chars().count());
    let width = names.max().unwrap_or(0).min(40);
    for port in ports {
        let unit = if port.unit == "1" { String::new() } else { format!(" {}", port.unit) };
        let _ = write!(text, "  {:<width$}  {}{unit}", port.name, port.start);
        if port.name != port.original {
            let _ = write!(text, "  (`{}`)", port.original);
        }
        let about = port.description.replace(|c: char| c.is_control(), " ");
        if !about.trim().is_empty() {
            let _ = write!(text, "  {}", about.trim());
        }
        text.push('\n');
    }
}

fn describe(unit: &Unit) -> String {
    let [name, about, tool] = unit.origin().map(|text| text.replace(|c: char| c.is_control(), " "));
    let mut text = format!("component {}\n  model: {name}\n", unit.name());
    for (title, value) in [("about", about), ("made by", tool)] {
        if !value.trim().is_empty() {
            let _ = writeln!(text, "  {title}: {}", value.trim());
        }
    }
    let version =
        if unit.version() == rustscape::fmi::import::Version::Two { "2.0" } else { "3.0" };
    let _ = writeln!(text, "  standard: FMI {version}, {}", unit.kind());
    if let Some(step) = unit.step() {
        let _ = writeln!(text, "  exchanges inputs and outputs every {step} s");
    }
    if !unit.can_return() {
        text.push_str("  cannot save its state, so a run with it cannot go back\n");
    }
    list(&mut text, "inputs", &unit.inputs());
    list(&mut text, "outputs", &unit.outputs());
    list(&mut text, "parameters", &unit.parameters());
    text
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let [path] = arguments.free.as_slice() else {
        return refuse("name one simulation unit, such as `engine.fmu`");
    };
    let mut project = Project::new();
    let options = UnitOptions { kind: kind(arguments)?, ..UnitOptions::default() };
    let unit = match project.add_unit(path, None, options) {
        Ok(unit) => unit,
        Err(error) if error.code() == "unreadable" => return Err(error.into()),
        Err(error) => return Ok(crate::run::fail(&error)),
    };
    for note in unit.notes() {
        crate::report::complain(&(readable(note) + "\n"));
    }
    print(&if arguments.has("--source") { unit.source().to_owned() } else { describe(&unit) })?;
    Ok(Verdict::Good)
}
