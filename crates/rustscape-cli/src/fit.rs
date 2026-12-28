//! `rustscape fit`: finds parameters with which a model follows measurements.

use std::path::{Path, PathBuf};

use rustscape::analysis::FitOptions;
use rustscape::session::{AnswerFormat, FitTexts, MeasuredTable, TableReading, TrialTexts};
use rustscape::{Diagnostic, Severity};
use serde_json::{Value, json};

use crate::arguments::{Arguments, Command, Flag};
use crate::optimise::{count, format, to_file};
use crate::quantity::number;
use crate::report::{complain, print};
use crate::run::{PHASOR, compiling, fail, options, overrides, tell};
use crate::{Outcome, Verdict, check, osdi, refuse, unit};

pub const COMMAND: Command = Command {
    name: "fit",
    summary: "Find parameters with which a model follows measurements.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::list(
            "--vary",
            "NAME=RANGE",
            "a parameter to find, as in `R = 1 .. 40 kOhm`, which can start from a value that\n\
             follows, as in `R = 1 .. 40 kOhm from 5 kOhm`; also `R` or `R from 5 kOhm`",
        ),
        Flag::list("--data", "FILE", "a table with measurements that the model has to follow"),
        Flag::list("--check-data", "FILE", "a table that only checks the parameters"),
        Flag::list(
            "--column",
            "NAME=COLUMN",
            "what a column of these tables is: `time = t in ms`, `T = surface in degC` for a\n\
             variable, or the same for an input, which then follows the column; `+- 0.5 K`\n\
             after it says how large errors are",
        ),
        Flag::with(
            "--start",
            "TIME",
            "the time in the tables at which runs begin, or `first` for the first row\n\
             (default: 0, or the first row for times of the clock)",
        ),
        Flag::list("--leave-out", "SPAN", "a span of time to leave out, as in `10 .. 20 s`"),
        Flag::list("--check", "SPAN", "a span of time that only checks the parameters"),
        Flag::list(
            "--reading",
            "CHOICE=VALUE",
            "how tables are written, if that is not clear: `separator` (a character, `tab`,\n\
             `space`), `decimal` (`.` or `,`), `names` (their line, or 0), `dates` (`day\n\
             first`, `month first`, `year first`), `clock` (`h:mm`, `mm:ss`), `missing` (a\n\
             text such as -999)",
        ),
        Flag::switch("--preview", "only show how the tables were understood; needs no model"),
        Flag::with("--problem", "FILE", "read the question from a file in JSON; see the guide"),
        Flag::list("--set", "NAME=VALUE", "change a parameter in all runs, as for `rustscape run`"),
        Flag::with(
            "--confidence",
            "NUMBER",
            "how probable it is that an interval has the true value (default: 0.95)",
        ),
        Flag::with(
            "--evaluations",
            "NUMBER",
            "the most times that all runs are computed (default: 100)",
        ),
        Flag::with(
            "--tolerance",
            "NUMBER",
            "ends the search when a step improves less than this part (default: 1e-8)",
        ),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write the answer to a file that ends in `.csv` or `.json`",
        },
        Flag::with("--curves", "FILE", "write measured and computed values to a file in CSV"),
        Flag::with("--format", "NAME", "what to print: `text` (default), `csv` or `json`"),
        Flag::switch("--si", "write values in SI units, not in those of the declarations"),
        Flag::switch("--progress", "tell after each computation how far the search is"),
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
Look at a table with `--preview` first. Units that stand in brackets at the head of a
column are used; others have to be confirmed with ` in UNIT`. If a table can be read in
two ways, as with `1,234`, the command says so and does not choose.

The answer has an interval for each parameter that the measurements determine, and
names those that hide each other. It says if what is left is not random, and if the
model fails for the data that only check it. If the search ends before it is at a
minimum, the exit code is 1.

A measured input follows straight lines between its values, so what happened between
them is lost. `docs/command-line.md` describes files with a question and the answer.

examples:
  rustscape fit --preview --data cooling.csv
  rustscape fit cooling.scape --data cooling.csv --column \"time = t in min\" \\
      --column \"T = surface in degC\" --vary \"R = 1 .. 40 K/W\" --check \"60 .. 90 min\"
  rustscape fit cooling.scape --problem cooling.json --curves curves.csv
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let shown = format(arguments.text("--format")?)?;
    let texts = read(arguments)?;
    if arguments.has("--preview") {
        return preview(&texts, shown);
    }
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    if texts.vary.is_empty() {
        return refuse("say what to find, as in `--vary \"R = 1 .. 40 kOhm\"`");
    }
    if texts.trials.iter().all(|own| own.only_checks) {
        return refuse("name a table with measurements, as in `--data cooling.csv`");
    }
    let output = arguments.raw("--output").map(|path| to_file(Path::new(path))).transpose()?;
    let overrides = overrides(arguments)?;
    let (compile, run, search) = (compiling(arguments)?, options(arguments)?, search(arguments)?);
    // A missing file is a mistake in the use of the command, not in the model.
    let files = texts.trials.iter().map(|own| bytes(&own.file)).collect::<Outcome<Vec<_>>>()?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let model = match project.model(component.as_deref(), &given) {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    tell(&model.warnings());
    let mut files = files.into_iter();
    let mut load = |_: &str| Ok(files.next().unwrap_or_default());
    let question = match texts.question(&model, &compile, &run, arguments.has("--si"), &mut load) {
        Ok(question) => question,
        Err(error) if error.code() == "invalid-question" => return Err(error.into()),
        Err(error) => return Ok(fail(&error)),
    };
    let progress = arguments.has("--progress");
    let found = question.fit_with(&search, &mut |own| {
        if progress {
            let (count, sum) = (own.evaluations, own.sum_of_squares);
            complain(&format!("computation {count}: sum of squares {sum:.6e}"));
        }
        std::ops::ControlFlow::Continue(())
    });
    let found = match found {
        Ok(found) => found,
        Err(error) => return Ok(fail(&error)),
    };
    if let Some(path) = arguments.raw("--curves").map(Path::new) {
        write(path, &question.curves(&found))?;
    }
    match output {
        Some((path, format)) => write(&path, &question.write(&found, format))?,
        None => print(&question.write(&found, shown))?,
    }
    tell(&found.notes);
    if found.fit.converged {
        return Ok(Verdict::Good);
    }
    complain("the search ended before it was at a minimum");
    Ok(Verdict::Bad)
}

fn write(path: &Path, text: &str) -> Outcome<()> {
    match std::fs::write(path, text) {
        Ok(()) => Ok(()),
        Err(problem) => refuse(format!("cannot write `{}`: {problem}", path.display())),
    }
}

fn bytes(file: &str) -> Outcome<Vec<u8>> {
    match std::fs::read(file) {
        Ok(bytes) => Ok(bytes),
        Err(problem) => refuse(format!("cannot read `{file}`: {problem}")),
    }
}

/// What the options and the file with the question say.
fn read(arguments: &Arguments) -> Outcome<FitTexts> {
    let mut found = FitTexts::default();
    if let Some(path) = arguments.raw("--problem").map(Path::new) {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(problem) => return refuse(format!("cannot read `{}`: {problem}", path.display())),
        };
        found.read(&text)?;
        // Tables are beside the question.
        for own in &mut found.trials {
            let folder = path.parent().unwrap_or(Path::new(""));
            let Some(file) = folder.join(&own.file).to_str().map(str::to_owned) else {
                return refuse(format!("the path to `{}` is not valid text", own.file));
            };
            own.name.get_or_insert_with(|| own.file.clone());
            own.file = file;
        }
    }
    let list = |name| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    found.vary.extend(list("--vary")?);
    let mut reading = TableReading::default();
    for text in arguments.texts("--reading")? {
        let Some((name, value)) = text.split_once('=') else {
            return refuse(format!("`--reading` needs CHOICE=VALUE, not `{text}`"));
        };
        // A separator can be a space.
        let value = if value.trim().is_empty() { value } else { value.trim() };
        reading.set(name.trim(), value)?;
    }
    let pattern = TrialTexts {
        columns: list("--column")?,
        leave_out: list("--leave-out")?,
        check: list("--check")?,
        start: arguments.text("--start")?.map(str::to_owned),
        reading,
        ..TrialTexts::default()
    };
    let (data, checks) = (arguments.texts("--data")?, arguments.texts("--check-data")?);
    if data.is_empty() && checks.is_empty() && pattern != TrialTexts::default() {
        let text = "`--column`, `--start`, `--leave-out`, `--check` and `--reading` are about the \
                    files of `--data` and `--check-data`; for those of `--problem`, write them there";
        return refuse(text);
    }
    for (files, only_checks) in [(data, false), (checks, true)] {
        for file in files {
            found.trials.push(TrialTexts { file: file.to_owned(), only_checks, ..pattern.clone() });
        }
    }
    Ok(found)
}

fn search(arguments: &Arguments) -> Outcome<FitOptions> {
    let mut own = FitOptions::default();
    own.confidence = number(arguments, "--confidence")?.unwrap_or(own.confidence);
    own.evaluations = count(arguments, "--evaluations")?.unwrap_or(own.evaluations);
    own.tolerance = number(arguments, "--tolerance")?.unwrap_or(own.tolerance);
    for (name, value) in [("--confidence", own.confidence), ("--tolerance", own.tolerance)] {
        if value >= 1.0 {
            return refuse(format!("`{name}` must be below 1"));
        }
    }
    Ok(own)
}

/// Shows how tables were understood.
fn preview(texts: &FitTexts, format: AnswerFormat) -> Outcome<Verdict> {
    if texts.trials.is_empty() {
        return refuse("name a table, as in `--preview --data cooling.csv`");
    }
    let (mut all, mut messages): (Vec<Value>, Vec<Diagnostic>) = Default::default();
    let mut verdict = Verdict::Good;
    for own in &texts.trials {
        let table = match MeasuredTable::read(&own.file, &bytes(&own.file)?, &own.reading) {
            Ok(table) => table,
            Err(error) => {
                verdict = fail(&error);
                continue;
            }
        };
        match format {
            AnswerFormat::Json => all.push(table.to_json()),
            AnswerFormat::Text => {
                print(&table.describe())?;
                messages.extend(table.questions.into_iter().map(|own| own.message));
                messages.extend(table.notes);
            }
            _ => return refuse("a preview has the formats `text` and `json`"),
        }
    }
    if format == AnswerFormat::Json {
        let all = json!({ "version": 1, "tables": all });
        print(&(serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"))?;
    }
    // Here a question is no mistake.
    for own in &mut messages {
        if own.severity == Severity::Error {
            own.severity = Severity::Warning;
        }
    }
    tell(&messages);
    Ok(verdict)
}
