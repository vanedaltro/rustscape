//! `rustscape export`: writes a unit that other simulation tools can run.

use std::path::PathBuf;

use rustscape::session::{
    CompileOptions, Export, ExportOptions, Options, export_kinds, input_derivative, method,
};

use crate::arguments::{Arguments, Command, Flag};
use crate::faults::FAULT;
use crate::quantity::{number, time};
use crate::report::print;
use crate::run::{PHASOR, compiling, fail, model, tell};
use crate::{Outcome, Verdict, check, refuse};

pub const COMMAND: Command = Command {
    name: "export",
    summary: "Write an FMI 3.0 unit for other simulation tools.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag {
            short: Some("-o"),
            ..Flag::with("--output", "FILE", "the unit to write (default: NAME.fmu here)")
        },
        Flag::with(
            "--kind",
            "KIND",
            "`cs` for Co-Simulation, with the solver inside; `me` for Model Exchange, for\n\
             the solver of the other tool; `both`; or `auto` (default) for `cs`, and `me`\n\
             if the model allows it",
        ),
        Flag::with(
            "--name",
            "NAME",
            "name of the libraries in the unit (default: from the component)",
        ),
        Flag::list(
            "--tunable",
            "NAME",
            "a parameter that the other tool can change, as in `motor.R`",
        ),
        Flag::list(
            "--with-output",
            "NAME",
            "a variable that is an output of the unit, as in `load.w`, in addition to the\n\
             declared outputs of the component",
        ),
        Flag::list(
            "--input-rate",
            "NAME=RATE",
            "for an input whose rate of change matters: `zero` if it changes only in\n\
             steps, `supplied` if the other tool gives the rate too, or a time constant\n\
             in seconds for a filter",
        ),
        Flag::list(
            "--runtime",
            "FILE",
            "the library `rustscape_fmu` for a platform on which the unit shall run\n\
             (default: the installed one, for systems like this one)",
        ),
        Flag::with("--stop", "TIME", "the usual length of a run (default: 10 s)"),
        Flag::with(
            "--rtol",
            "NUMBER",
            "error allowed relative to the value of a variable, if the other tool does\n\
             not choose one (default: 1e-6)",
        ),
        Flag::with(
            "--atol",
            "NUMBER",
            "error allowed relative to the typical size of a variable (default: 1e-9)",
        ),
        Flag::with(
            "--method",
            "NAME",
            "for Co-Simulation: `bdf` (default), `bdf1` to `bdf5`, `trapezoidal` or\n\
             `backward-euler`",
        ),
        Flag::with("--max-step", "TIME", "longest step of the solver for Co-Simulation"),
        Flag::switch(
            "--conserve-impulses",
            "keep momentum and charge when a change of mode makes states jump",
        ),
        Flag::list("--set", "NAME=VALUE", "change a parameter, as for `rustscape run`"),
        FAULT,
        check::LIBRARY,
        PHASOR[0],
        PHASOR[1],
    ],
    notes: "\
A unit contains the equations and a finished library that solves them, so no
compiler is needed. It runs on the platforms that are printed. For others, name
their libraries with `--runtime`, one for each. All values are in SI units.

The exit code is 1 if the model has errors or cannot be used in the wanted way.

examples:
  rustscape export motor.scape --tunable R -o motor.fmu
  rustscape export models pumps.gear --kind me --with-output load.w
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let options = options(arguments)?;
    let Some(model) = model(arguments)? else { return Ok(Verdict::Bad) };
    let unit = match model.export_unit(&options) {
        Ok(unit) => unit,
        Err(error) if matches!(error.code(), "no-runtime" | "unreadable") => {
            return Err(error.into());
        }
        Err(error) => return Ok(fail(&error)),
    };
    tell(&unit.notes);
    let output = arguments.raw("--output").map(PathBuf::from);
    let path = output.unwrap_or_else(|| format!("{}.fmu", unit.name).into());
    if let Err(problem) = std::fs::write(&path, &unit.archive) {
        return refuse(format!("cannot write `{}`: {problem}", path.display()));
    }
    print(&format!("{}\n{}", path.display(), summary(&unit)))?;
    Ok(Verdict::Good)
}

fn summary(unit: &Export) -> String {
    let kinds = match (unit.co_simulation, unit.model_exchange) {
        (true, true) => "Co-Simulation and Model Exchange",
        (true, false) => "Co-Simulation",
        _ => "Model Exchange",
    };
    let mut text = format!("  for: {kinds}\n  runs on: {}\n", unit.platforms.join(", "));
    if unit.model_exchange && !unit.states.is_empty() {
        text.extend(["  states: ", &unit.states.join(", "), "\n"]);
    }
    text
}

fn options(arguments: &Arguments) -> Outcome<ExportOptions> {
    let list = |name| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    let mut run = Options {
        max_step: time(arguments, "--max-step")?,
        conserve_impulses: arguments.has("--conserve-impulses"),
        ..Options::default()
    };
    run.stop = time(arguments, "--stop")?.unwrap_or(run.stop);
    run.rtol = number(arguments, "--rtol")?.unwrap_or(run.rtol);
    run.atol = number(arguments, "--atol")?.unwrap_or(run.atol);
    if let Some(name) = arguments.text("--method")? {
        run.method = method(name)?;
    }
    let mut input_derivatives = Vec::new();
    for text in arguments.texts("--input-rate")? {
        let Some((name, rate)) = text.split_once('=') else {
            return refuse(format!("`--input-rate` needs NAME=RATE, not `{text}`"));
        };
        input_derivatives.push((name.trim().to_owned(), input_derivative(rate)?));
    }
    Ok(ExportOptions {
        kinds: arguments.text("--kind")?.map(export_kinds).transpose()?.unwrap_or_default(),
        name: arguments.text("--name")?.map(str::to_owned),
        outputs: list("--with-output")?,
        compile: CompileOptions {
            adjustable: list("--tunable")?,
            input_derivatives,
            ..compiling(arguments)?
        },
        run,
        runtimes: list("--runtime")?.into_iter().map(PathBuf::from).collect(),
    })
}
