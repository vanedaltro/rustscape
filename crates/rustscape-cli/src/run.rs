//! `rustscape run`: simulates a model.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{EnergyMeter, ExportUnits, Recording, Results, Selection, summary};
use rustscape::solver::{Method, Sampling, Settings, Simulator, Start};
use rustscape::verilog::Program;
use rustscape::{Diagnostic, Model, Origin};

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::{number, time};
use crate::report::{complain, print, readable};
use crate::{Outcome, Verdict, check, files, refuse, verilog};

pub const COMMAND: Command = Command {
    name: "run",
    summary: "Simulate a model and write its results as a table.",
    usage: "PATH [COMPONENT] [OPTION ...]",
    flags: &[
        Flag::list(
            "--set",
            "NAME=VALUE",
            "change a parameter, as in `--set \"R=4.7 kOhm\"`, or one of a part, as in\n\
             `load.R=1 Ohm`; `x` or `x.value` sets the start of a variable, `x.priority` how\n\
             important it is: `high`, `low` or `none`",
        ),
        Flag::with("--stop", "TIME", "how long to simulate, as in `5 ms` (default: 10 s)"),
        Flag::list(
            "--record",
            "PATTERN",
            "record only variables that match, as in `motor.*`; `*` stands for any\n\
             characters between two points, `**` for any number of parts (default: `**`)",
        ),
        Flag::list("--without", "PATTERN", "do not record variables that match"),
        Flag::with(
            "--interval",
            "TIME",
            "record at multiples of this time instead of after each step of the solver",
        ),
        Flag::switch(
            "--events",
            "with `--interval`, also record just before and just after each event",
        ),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write to a file: `.csv`, `.parquet` or `.arrow`; without it, or with `-`,\n\
                   CSV goes to standard output",
        },
        Flag::switch("--si", "write values in SI units, not in those of the declarations"),
        Flag::switch("--energy", "show which components supplied, stored and lost energy"),
        Flag::switch("--summary", "show steps, iterations, events and elapsed time"),
        Flag::with(
            "--rtol",
            "NUMBER",
            "error allowed relative to the value of a variable (default: 1e-6)",
        ),
        Flag::with(
            "--atol",
            "NUMBER",
            "error allowed relative to the typical size of a variable (default: 1e-9)",
        ),
        Flag::with(
            "--method",
            "NAME",
            "`bdf` (default), `bdf1` to `bdf5` to limit its order, `trapezoidal` or\n\
             `backward-euler`",
        ),
        Flag::with("--max-step", "TIME", "longest step of the solver"),
        Flag::switch(
            "--conserve-impulses",
            "keep momentum and charge when a change of mode makes states jump",
        ),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
    ],
    notes: "\
PATH is a model file or a directory. A file with one component needs no name; in
a directory, COMPONENT is the name with its namespace, such as `pumps.gear`.
Times without a unit are in seconds.

A file in Verilog-A ends in `.va`. COMPONENT is then a module, and values are
written as in the language: `--set \"amplifier.r1.r=4.7k\"`. The run starts from
rest, and what the program displays goes to standard error. To use its modules
together with components, give it with `--verilog` instead.

Results go to the file or to standard output, messages to standard error. The
tables of `--energy` and `--summary` go to standard output if the results do not,
otherwise to standard error. If a run fails, the results up to then are written,
and the exit code is 1.

examples:
  rustscape run bench.scape --stop \"5 ms\"
  rustscape run models pumps.gear --set \"load=12 N*m\" --record \"gear.*\" -o run.csv
",
    work,
};

/// Where the results go.
enum Target {
    Screen,
    Csv(PathBuf),
    Parquet(PathBuf),
    Arrow(PathBuf),
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component)),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    // Everything that can be wrong with the arguments comes first.
    let overrides = overrides(arguments)?;
    let settings = settings(arguments)?;
    let stop = time(arguments, "--stop")?.unwrap_or(10.0);
    let recording = recording(arguments)?;
    let target = target(arguments.raw("--output"))?;
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let (language, model) = build(arguments, path, component, &given)?;
    let context = Context { language: &language, overrides: &overrides };
    let model = match model {
        Ok(model) => model,
        Err(errors) => return Ok(context.fail(&errors)),
    };
    context.tell(&model.warnings);
    let mut run = match prepare(&model, settings) {
        Ok(run) => run,
        Err(errors) => return Ok(context.fail(&errors)),
    };
    let mut results = match recording.attach(&mut run) {
        Ok(results) => results,
        Err(errors) => return Ok(context.fail(&errors)),
    };
    let meter = arguments.has("--energy").then(|| EnergyMeter::new(run.model()));
    if let Some(Err(error)) = meter.as_ref().map(|meter| meter.attach(&mut run)) {
        return Ok(context.fail(&[error]));
    }
    // Before the run, so that a wrong name costs no time.
    let output = open(&target)?;
    let started = match &language {
        Language::Scape(_) => Ok(()),
        // Programs in Verilog-A begin at their operating point.
        Language::Verilog(_) => run.start(&Start::Steady),
    };
    let ended = started.and_then(|()| results.advance(&mut run, stop));
    // Some models have something to do at the end.
    let ended = ended.and_then(|_| run.finish());
    for message in run.take_messages() {
        complain(message.text.strip_suffix('\n').unwrap_or(&message.text));
    }
    let fresh = run.warnings().iter().filter(|warning| !model.warnings.contains(warning));
    context.tell(fresh);
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let mut verdict = match ended {
        Ok(()) => Verdict::Good,
        Err(errors) => context.fail(&errors),
    };
    write(&results, &target, output, units)?;
    let mut tables = Vec::new();
    if arguments.has("--summary") {
        tables.push(summary(&run).to_string());
    }
    match meter.map(|meter| meter.report(&run)) {
        Some(Ok(report)) => tables.push(report.to_string()),
        Some(Err(error)) => verdict = context.fail(&[error]),
        None => {}
    }
    for table in tables {
        match target {
            Target::Screen => complain(table.trim_end()),
            _ => print(&table)?,
        }
    }
    Ok(verdict)
}

/// What the model is written in.
enum Language {
    Scape(Project),
    Verilog(Program),
}

type Built = Result<Model, Vec<Diagnostic>>;

/// Reads the files and builds the model.
fn build(
    arguments: &Arguments,
    path: &OsStr,
    name: Option<&OsString>,
    overrides: &[(&str, &str)],
) -> Outcome<(Language, Built)> {
    let name = name.map(|name| name.to_string_lossy().into_owned());
    if let Some(path) = files::verilog(path) {
        let path = path?;
        let project = verilog::project(arguments, &path)?;
        let program = project.parse();
        let name = name.map_or_else(|| verilog::only_module(&program, &path), Ok)?;
        let model = project.model(&name, overrides);
        return Ok((Language::Verilog(program), model));
    }
    let path = files::root(path)?;
    let project = check::project(arguments, std::slice::from_ref(&path))?;
    let name = name.map_or_else(|| only_component(&path), Ok)?;
    let model = project.model(&name, overrides);
    Ok((Language::Scape(project), model))
}

/// What messages need to show the lines they are about.
struct Context<'a> {
    language: &'a Language,
    overrides: &'a [(String, String)],
}

impl Context<'_> {
    fn tell<'m>(&self, messages: impl IntoIterator<Item = &'m Diagnostic>) {
        for message in messages {
            let mut message = match self.language {
                Language::Scape(project) => project.with_line(message.clone()),
                Language::Verilog(program) => program.with_line(message.clone()),
            };
            if let (None, Some((Origin::Source { file, .. }, _))) =
                (&message.excerpt, message.labels.first())
            {
                // The place may be an argument instead of a file.
                let is_place = |name: &str| **file == *format!("override of `{name}`");
                let value = self.overrides.iter().find(|(name, _)| is_place(name));
                message.excerpt = value.map(|(_, value)| value.as_str().into());
            }
            complain(&(readable(&message) + "\n"));
        }
    }

    fn fail(&self, errors: &[Diagnostic]) -> Verdict {
        self.tell(errors);
        Verdict::Bad
    }
}

fn prepare(model: &Model, settings: Settings) -> Result<Simulator, Vec<Diagnostic>> {
    let compiled = compile(model, &Options::default())?;
    Simulator::new(compiled.into(), settings)
}

/// The component to simulate if none is named.
fn only_component(path: &Path) -> Outcome<String> {
    if !path.is_dir() {
        // Even if it cannot be built, the messages about it are what is needed.
        return Ok(path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
    }
    // Without the libraries, whose components are not meant.
    let names = Project::new().root(path).components();
    match names.as_slice() {
        [name] => Ok(name.clone()),
        [] => refuse(format!("there is no component in `{}`", path.display())),
        _ => refuse(format!(
            "`{}` has several components; name one of them:\n  {}",
            path.display(),
            names.join("\n  ")
        )),
    }
}

fn overrides(arguments: &Arguments) -> Outcome<Vec<(String, String)>> {
    let read = |text: &str| match text.split_once('=') {
        Some((name, value)) if !name.trim().is_empty() && !value.trim().is_empty() => {
            Ok((name.trim().to_owned(), value.trim().to_owned()))
        }
        _ => refuse(format!("`--set` needs NAME=VALUE, not `{text}`")),
    };
    arguments.texts("--set")?.into_iter().map(read).collect()
}

fn settings(arguments: &Arguments) -> Outcome<Settings> {
    let mut settings = Settings::default();
    if let Some(tolerance) = number(arguments, "--rtol")? {
        settings.relative_tolerance = tolerance;
    }
    if let Some(tolerance) = number(arguments, "--atol")? {
        settings.absolute_tolerance = tolerance;
    }
    settings.max_step = time(arguments, "--max-step")?;
    settings.conserve_impulses = arguments.has("--conserve-impulses");
    settings.method = match arguments.text("--method")? {
        None | Some("bdf" | "bdf5") => Method::Bdf { max_order: 5 },
        Some("bdf1") => Method::Bdf { max_order: 1 },
        Some("bdf2") => Method::Bdf { max_order: 2 },
        Some("bdf3") => Method::Bdf { max_order: 3 },
        Some("bdf4") => Method::Bdf { max_order: 4 },
        Some("trapezoidal") => Method::Trapezoidal,
        Some("backward-euler") => Method::BackwardEuler,
        Some(other) => {
            return refuse(format!(
                "there is no method `{other}`; there are `bdf`, `bdf1` to `bdf5`, `trapezoidal` \
                 and `backward-euler`"
            ));
        }
    };
    Ok(settings)
}

fn recording(arguments: &Arguments) -> Outcome<Recording> {
    let mut patterns = arguments.texts("--record")?;
    if patterns.is_empty() {
        patterns.push("**");
    }
    let selection = Selection::new(&patterns).without(&arguments.texts("--without")?);
    let sampling = match (time(arguments, "--interval")?, arguments.has("--events")) {
        (None, false) => Sampling::Steps,
        (None, true) => return refuse("`--events` has a meaning only with `--interval`"),
        (Some(interval), false) => Sampling::Every(interval),
        (Some(interval), true) => Sampling::EveryAndEvents(interval),
    };
    Ok(Recording::new(selection).sampling(sampling))
}

fn target(output: Option<&OsStr>) -> Outcome<Target> {
    let Some(output) = output.filter(|output| *output != "-") else { return Ok(Target::Screen) };
    let path = PathBuf::from(output);
    let ending = path.extension().map(|ending| ending.to_string_lossy().to_ascii_lowercase());
    match ending.as_deref() {
        Some("csv") => Ok(Target::Csv(path)),
        Some("parquet") => Ok(Target::Parquet(path)),
        Some("arrow") => Ok(Target::Arrow(path)),
        _ => refuse(format!(
            "`{}` must end in `.csv`, `.parquet` or `.arrow`, which chooses the format",
            path.display()
        )),
    }
}

/// Creates the file for the results.
fn open(target: &Target) -> Outcome<Option<File>> {
    let (Target::Csv(path) | Target::Parquet(path) | Target::Arrow(path)) = target else {
        return Ok(None);
    };
    match File::create(path) {
        Ok(file) => Ok(Some(file)),
        Err(problem) => refuse(format!("cannot write `{}`: {problem}", path.display())),
    }
}

/// Standard output that remembers whether its reader has gone.
#[derive(Default)]
struct Screen {
    closed: bool,
}

impl Write for Screen {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let result = std::io::stdout().lock().write(bytes);
        self.closed |= result.as_ref().is_err_and(|e| e.kind() == ErrorKind::BrokenPipe);
        result
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let result = std::io::stdout().lock().flush();
        self.closed |= result.as_ref().is_err_and(|e| e.kind() == ErrorKind::BrokenPipe);
        result
    }
}

fn write(
    results: &Results,
    target: &Target,
    file: Option<File>,
    units: ExportUnits,
) -> Outcome<()> {
    let result = match (target, file) {
        (Target::Csv(_), Some(file)) => results.write_csv(file, units),
        (Target::Parquet(_), Some(file)) => results.write_parquet(file, units),
        (Target::Arrow(_), Some(file)) => results.write_arrow(file, units),
        _ => {
            let mut screen = Screen::default();
            let result = results.write_csv(&mut screen, units);
            if screen.closed {
                return Ok(());
            }
            result
        }
    };
    result.or_else(|problem| refuse(problem.message))
}
