//! `rustscape optimise`: searches the best design of a model.

mod answer;
mod problem;

use std::path::{Path, PathBuf};

use rustscape::session::{DesignStudy, OptimiseOptions};
use serde_json::Value;

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::number;
use crate::report::{complain, print};
use crate::run::{PHASOR, compiling, fail, options, overrides, tell};
use crate::{Outcome, Verdict, check, faults, osdi, refuse, unit};
use answer::{Answer, Format};
use problem::{Names, Texts, Wrong};

pub const COMMAND: Command = Command {
    name: "optimise",
    summary: "Search the best values of parameters while limits hold.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::list(
            "--vary",
            "NAME=VALUES",
            "what can be chosen: a range as in `damping = 1 .. 40 N*s/m`, a list as in\n\
             `R = 1, 2.2, 4.7 kOhm`, or whole numbers as in `teeth = whole 12 .. 40`; the\n\
             search starts from a value that follows, as in `d = 1 .. 9 mm from 3 mm`",
        ),
        Flag::list(
            "--goal",
            "GOAL",
            "`smallest MEASURE` or `largest MEASURE`; with two goals, the answer is a curve\n\
             of compromises",
        ),
        Flag::list(
            "--limit",
            "LIMIT",
            "what must hold, as in `max(x) <= 1.05 m`, `eta >= 0.9` or `T = 20 .. 30 K`",
        ),
        Flag::list(
            "--case",
            "NAME: VALUES",
            "a situation in which the design has to work, as in `heavy: load = 5 kg, u = 2 V`",
        ),
        Flag::with("--problem", "FILE", "read all of these from a file in JSON; see the guide"),
        Flag::list("--set", "NAME=VALUE", "change a parameter in all runs, as for `rustscape run`"),
        Flag::with("--stop", "TIME", "how long each run is, as in `5 ms` (default: 10 s)"),
        Flag::with("--starts", "NUMBER", "from how many places the search starts (default: 8)"),
        Flag::with("--seed", "NUMBER", "chooses the random numbers (default: 1)"),
        Flag::with("--runs", "NUMBER", "about how many runs it may take (default: 20000)"),
        Flag::with(
            "--combinations",
            "NUMBER",
            "up to how many combinations of lists and whole numbers are all computed\n\
             (default: 10000)",
        ),
        Flag::with("--points", "NUMBER", "how many designs a curve has (default: 11)"),
        Flag::with(
            "--tolerance",
            "NUMBER",
            "ends a search when parameters change by less than this part of their range\n\
             (default: 1e-6)",
        ),
        Flag::with("--threads", "NUMBER", "how many runs at the same time (default: all cores)"),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write the answer to a file that ends in `.csv` or `.json`",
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
A measure is a variable at the end of the run, as in `motor.w`, or one of
`max(NAME)`, `min(NAME)`, `mean(NAME)` and `integral(NAME)` over the run, or the time
at which a variable first meets a value: `reaches(NAME, VALUE)`, or only from below
or from above with `rises` and `falls`.

With cases, a goal counts in the worst of them, unless ` in CASE` or ` on average`
follows it, and a limit holds in all of them, unless ` in CASE` follows. ` within
VALUE` before that says how far a measure may be beyond its limit.

The answer is the same whatever the number of cores. If no design keeps all limits,
it is the one that comes closest, and the exit code is 1. `docs/command-line.md`
describes files with a problem and the answer in JSON.

examples:
  rustscape optimise lift.scape --stop \"3 s\" --vary \"damping = 1 .. 40 N*s/m\" \\
      --goal \"smallest reaches(x, 0.9 m)\" --limit \"max(x) <= 1.05 m\"
  rustscape optimise lift.scape --problem lift.json --format json
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy().into_owned())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let shown = format(arguments.text("--format")?)?;
    let output = arguments.raw("--output").map(|path| to_file(Path::new(path))).transpose()?;
    let texts = read(arguments)?;
    let overrides = overrides(arguments)?;
    let (compile, run, search) = (compiling(arguments)?, options(arguments)?, search(arguments)?);
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let name = match component {
        Some(name) => name,
        None => project.only_component()?,
    };
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let built = project.model(Some(&name), &given);
    let built = built.and_then(|model| Ok((model.compile(&compile)?, model)));
    let (compiled, model) = match built {
        Ok(built) => built,
        Err(error) => return Ok(fail(&error)),
    };
    let question = match Names::new(&model, &compiled, arguments.has("--si")).question(&texts) {
        Ok(question) => question,
        Err(Wrong::Text(text)) => return refuse(text),
        Err(Wrong::Model(problem)) => {
            tell([&*problem]);
            return Ok(Verdict::Bad);
        }
    };
    tell(&model.warnings());
    let study = DesignStudy {
        component: Some(name),
        overrides,
        compile,
        run,
        problem: question.problem.clone(),
        search,
        ..DesignStudy::default()
    };
    let found = match project.optimise(&study) {
        Ok(found) => found,
        Err(error) => return Ok(fail(&error)),
    };
    let answer = Answer { question: &question, found: &found };
    if let Some((path, format)) = output {
        if let Err(problem) = std::fs::write(&path, answer.write(format)) {
            return refuse(format!("cannot write `{}`: {problem}", path.display()));
        }
    } else {
        print(&answer.write(shown))?;
    }
    tell(&found.notes);
    if let Some(first) = found.failures.first() {
        complain(&format!(
            "{} of {} runs failed, the first because of this:",
            found.failed, found.runs
        ));
        tell(&first.errors);
    }
    if found.kept() {
        return Ok(Verdict::Good);
    }
    complain("no design was found that keeps all limits");
    Ok(Verdict::Bad)
}

/// What the options and the file with the problem say.
fn read(arguments: &Arguments) -> Outcome<Texts> {
    let texts = |name: &str| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    let mut found = Texts::default();
    if let Some(path) = arguments.raw("--problem").map(Path::new) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(problem) => return refuse(format!("cannot read `{}`: {problem}", path.display())),
        };
        found.add(&text)?;
    }
    found.vary.extend(texts("--vary")?.into_iter().map(Value::String));
    found.goals.extend(texts("--goal")?);
    found.limits.extend(texts("--limit")?);
    found.cases.extend(texts("--case")?);
    if found.vary.is_empty() {
        return refuse("say what can be chosen, as in `--vary \"damping = 1 .. 40 N*s/m\"`");
    }
    if found.goals.is_empty() || found.goals.len() > 2 {
        return refuse("give one or two goals, as in `--goal \"smallest max(x)\"`");
    }
    Ok(found)
}

fn search(arguments: &Arguments) -> Outcome<OptimiseOptions> {
    let mut own =
        OptimiseOptions { threads: faults::threads(arguments)?, ..OptimiseOptions::default() };
    own.starts = count(arguments, "--starts")?.unwrap_or(own.starts);
    own.seed = count(arguments, "--seed")?.unwrap_or(own.seed);
    own.runs = count(arguments, "--runs")?.unwrap_or(own.runs);
    own.combinations = count(arguments, "--combinations")?.unwrap_or(own.combinations);
    own.points = count(arguments, "--points")?.unwrap_or(own.points);
    own.tolerance = number(arguments, "--tolerance")?.unwrap_or(own.tolerance);
    Ok(own)
}

fn count<T: std::str::FromStr>(arguments: &Arguments, name: &str) -> Outcome<Option<T>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match text.trim().parse() {
        Ok(number) => Ok(Some(number)),
        Err(_) => refuse(format!("`{name}` needs a whole number, not `{text}`")),
    }
}

fn format(name: Option<&str>) -> Outcome<Format> {
    match name {
        None | Some("text") => Ok(Format::Text),
        Some("csv") => Ok(Format::Csv),
        Some("json") => Ok(Format::Json),
        Some(other) => {
            refuse(format!("there is no format `{other}`; there are `text`, `csv` and `json`"))
        }
    }
}

fn to_file(path: &Path) -> Outcome<(PathBuf, Format)> {
    let ending = path.extension().map(|own| own.to_string_lossy().to_ascii_lowercase());
    match ending.as_deref() {
        Some("csv") => Ok((path.to_owned(), Format::Csv)),
        Some("json") => Ok((path.to_owned(), Format::Json)),
        _ => refuse(format!(
            "`{}` must end in `.csv` or `.json`, which chooses the format",
            path.display()
        )),
    }
}
