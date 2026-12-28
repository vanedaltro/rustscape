//! `rustscape faults`: compares a model with what it does when parts fail.

use std::path::{Path, PathBuf};

use rustscape::results::ExportUnits;
use rustscape::session::{FaultStudy, FaultTable, Model, SweepOptions};

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, print};
use crate::run::{PHASOR, compiling, fail, options, overrides, tell};
use crate::{Outcome, Verdict, check, osdi, refuse, unit};

/// Chooses faults of a model, for each command that builds one.
pub const FAULT: Flag = Flag::list(
    "--fault",
    "FAULT",
    "let something fail, as in `lamp.burnt(from = 2 ms)`, `open(coil.p)` for a wire or\n\
     `touch(a.p, b.n)`; `rustscape faults --list` shows what the parts of a model state",
);

pub const COMMAND: Command = Command {
    name: "faults",
    summary: "Compare a model with what it does when parts fail.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::switch("--list", "only list the faults that the parts of the model state"),
        Flag::list(
            "--fault",
            "CASE",
            "one case, as in `lamp.burnt(from = 2 ms)`, `open(coil.p)` or\n\
             `touch(a.p, b.n)`; with ` + ` between them, several faults act together\n\
             (default: a case for each fault that the parts state)",
        ),
        Flag::list(
            "--show",
            "NAME",
            "a variable to compare at the end, as in `motor.i`, or its largest or smallest\n\
             value during the run, as in `max(motor.i)` (default: the outputs of the model)",
        ),
        Flag::list("--set", "NAME=VALUE", "change a parameter in all runs, as for `rustscape run`"),
        Flag::with("--stop", "TIME", "how long to simulate, as in `5 ms` (default: 10 s)"),
        Flag::with("--threads", "NUMBER", "how many runs at the same time (default: all cores)"),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write the table to a file that ends in `.csv` or `.json`",
        },
        Flag::with("--format", "NAME", "what to print: `text` (default), `csv` or `json`"),
        Flag::switch("--si", "write values in SI units, not in those of the declarations"),
        Flag::with("--rtol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--atol", "NUMBER", "as for `rustscape run`"),
        Flag::with("--method", "NAME", "as for `rustscape run`"),
        Flag::with("--max-step", "TIME", "longest step of the solver"),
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
        check::DIALECT,
        check::ROBOT,
        check::MESHES,
        PHASOR[0],
        PHASOR[1],
    ],
    notes: "\
The first run has no fault. The others are in the order of the options, whatever
the number of cores. A run that fails has its reason in the table, and the others go
on; the exit code is then 1.

A fault begins with the run, or with `from` at a time or when a condition over
variables of the model becomes true. It ends with `until`. Those that can grow take
the time `growth` for it. `docs/faults.md` has the details.

examples:
  rustscape faults drive.scape --list
  rustscape faults drive.scape --stop \"50 ms\" --show \"max(motor.i)\" --show motor.w
  rustscape faults drive.scape --fault \"open(motor.p, from = 10 ms)\" \\
      --fault \"valve.stuck(from = motor.w > {100, 'rad/s'}) + touch(motor.p, motor.n)\"
",
    work,
};

/// The faults that were chosen, one text for each option.
pub fn chosen(arguments: &Arguments) -> Outcome<Vec<&str>> {
    arguments.texts("--fault")
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy().into_owned())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let overrides = overrides(arguments)?;
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let show = format(arguments.text("--format")?)?;
    let output = arguments.raw("--output").map(|path| to_file(Path::new(path))).transpose()?;
    let texts = |name: &str| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    let study = FaultStudy {
        component,
        overrides,
        cases: texts("--fault")?,
        outputs: texts("--show")?,
        compile: compiling(arguments)?,
        run: options(arguments)?,
        sweep: SweepOptions { threads: threads(arguments)?, ..SweepOptions::default() },
    };
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let given: Vec<(&str, &str)> = study.overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let name = match &study.component {
        Some(name) => name.clone(),
        None => project.only_component()?,
    };
    let model = match project.model(Some(&name), &given) {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    if arguments.has("--list") {
        print(&list(&model))?;
        return Ok(Verdict::Good);
    }
    if study.cases.is_empty() && model.stated_faults().is_empty() {
        return refuse(format!(
            "the parts of `{name}` state no faults; give some with `--fault`, such as `open(NODE)`"
        ));
    }
    tell(&model.warnings());
    let table = match project.fault_study(&FaultStudy { component: Some(name), ..study }) {
        Ok(table) => table,
        Err(error) => return Ok(fail(&error)),
    };
    if let Some((path, write)) = output {
        if let Err(problem) = std::fs::write(&path, write(&table, units)) {
            return refuse(format!("cannot write `{}`: {problem}", path.display()));
        }
    } else {
        print(&show(&table, units))?;
    }
    let failed = table.cases.iter().filter(|case| case.values().is_none()).count();
    if failed == 0 {
        return Ok(Verdict::Good);
    }
    complain(&format!("{failed} of {} runs failed", table.cases.len()));
    Ok(Verdict::Bad)
}

type Written = fn(&FaultTable, ExportUnits) -> String;

fn format(name: Option<&str>) -> Outcome<Written> {
    match name {
        None | Some("text") => Ok(FaultTable::to_text),
        Some("csv") => Ok(FaultTable::to_csv),
        Some("json") => Ok(FaultTable::to_json),
        Some(other) => {
            refuse(format!("there is no format `{other}`; there are `text`, `csv` and `json`"))
        }
    }
}

fn to_file(path: &Path) -> Outcome<(PathBuf, Written)> {
    let ending = path.extension().map(|own| own.to_string_lossy().to_ascii_lowercase());
    match ending.as_deref() {
        Some("csv") => Ok((path.to_owned(), FaultTable::to_csv)),
        Some("json") => Ok((path.to_owned(), FaultTable::to_json)),
        _ => refuse(format!(
            "`{}` must end in `.csv` or `.json`, which chooses the format",
            path.display()
        )),
    }
}

/// How many runs go on at the same time, or zero for one on each core.
pub fn threads(arguments: &Arguments) -> Outcome<usize> {
    let Some(text) = arguments.text("--threads")? else { return Ok(0) };
    match text.trim().parse() {
        Ok(number) if number > 0 => Ok(number),
        _ => refuse(format!("`--threads` needs a positive whole number, not `{text}`")),
    }
}

/// The faults that the parts of a model state, with their parameters.
fn list(model: &Model) -> String {
    let faults = model.stated_faults();
    if faults.is_empty() {
        return format!("the parts of `{}` state no faults\n", model.name());
    }
    let mut lines: Vec<(String, String)> = Vec::new();
    for fault in faults {
        lines.push((fault.name, fault.description));
        for (name, default, description) in fault.parameters {
            lines.push((format!("    {name} = {default}"), description));
        }
        if fault.grows {
            lines.push(("    growth".to_owned(), "it can grow slowly, over this time".to_owned()));
        }
    }
    let width = lines.iter().map(|(name, _)| name.chars().count()).max().unwrap_or_default();
    lines.iter().fold(String::new(), |all, (name, text)| {
        all + format!("{name:<width$}  {text}").trim_end() + "\n"
    })
}
