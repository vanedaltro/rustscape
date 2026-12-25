//! `rustscape run`: simulates a model.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use rustscape::Diagnostic;
use rustscape::results::ExportUnits;
use rustscape::session::{
    CompileOptions, CompiledModel, Error, Format, Options, Results, Simulation, method, readable,
};

use crate::arguments::{Arguments, Command, Flag};
use crate::quantity::{number, time};
use crate::report::{complain, print};
use crate::{Outcome, Verdict, check, digital, files, mixed, refuse};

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
                   CSV goes to standard output; for digital Verilog `.vcd` or `.fst`",
        },
        Flag::switch("--si", "write values in SI units, not in those of the declarations"),
        Flag::switch("--energy", "show which components supplied, stored and lost energy"),
        Flag::switch("--summary", "show steps, iterations, events and elapsed time"),
        Flag::switch("--profile", "show which components caused steps, iterations and events"),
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
        Flag::with(
            "--connect-rules",
            "NAME",
            "which `connectrules` of a program in Verilog-AMS insert converters, if it has\n\
             several",
        ),
        Flag::with(
            "--discipline-resolution",
            "WAY",
            "where converters stand: `basic` (default) puts them as high in the hierarchy as\n\
             possible, `detailed` as low as possible",
        ),
        Flag::switch("--converters", "show which converters were inserted, and why"),
        Flag::with(
            "--waves",
            "FILE",
            "write the digital nets and variables of a model with both parts to a file:\n\
             `.vcd` or `.fst`",
        ),
        Flag::list(
            "--digital",
            "FILE",
            "a file in digital Verilog that runs together with a model in Scape; `--link`\n\
             connects them",
        ),
        Flag::list(
            "--link",
            "TO=FROM[,LOW,HIGH]",
            "with `--digital`: an input gets the level of a net as one of two values, as in\n\
             `u=control.pwm,0,12`; a net is one above the second value of a variable, and\n\
             zero below the first, as in `control.mark=speed,99,101`; without values, a\n\
             number goes from one to the other. Values are in SI units",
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

A file in digital Verilog ends in `.v`. It runs until `$finish`, until nothing
is left to do, or until `--stop`. What it displays goes to standard output, and
waveforms to the file of `--output` or `$dumpfile`. More files of the program are
given with `--verilog`. COMPONENT is the uppermost module; without it, these are
all modules that no other one uses.

A file in Verilog-AMS, with a digital and an analog part, ends in `.vams`. The
analog variables make the table, and `--waves` or `$dumpfile` name a file for the
digital ones. What the program displays goes to standard error.

Results go to the file or to standard output, messages to standard error. The
tables of `--energy`, `--summary` and `--profile` go to standard output if the results do not,
otherwise to standard error. If a run fails, the results up to then are written,
and the exit code is 1.

examples:
  rustscape run bench.scape --stop \"5 ms\"
  rustscape run bench.v --verilog counter.v -o bench.fst
  rustscape run converter.vams --stop 1ms --converters --waves run.fst -o run.csv
  rustscape run motor.scape --digital control.v --link u=control.pwm,0,12
  rustscape run models pumps.gear --set \"load=12 N*m\" --record \"gear.*\" -o run.csv
",
    work,
};

/// How much memory recorded values use before older ones move to a file.
const MEMORY: usize = 256 << 20;

/// A file for the results, or none for standard output.
pub type Target = Option<(PathBuf, Format)>;

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    if files::is_digital(path.as_ref()) {
        return digital::work(arguments, path.as_ref(), component.as_deref());
    }
    if files::is_mixed(path.as_ref()) || arguments.has("--digital") {
        return mixed::work(arguments, path.as_ref(), component.as_deref());
    }
    if let Some(name) = mixed::OWN.iter().find(|name| arguments.has(name)) {
        return refuse(format!(
            "`{name}` is for a file in Verilog-AMS, which ends in `.vams`, or with `--digital`"
        ));
    }
    // Everything that can be wrong with the arguments comes first.
    let overrides = overrides(arguments)?;
    let options = options(arguments)?;
    let target = target(arguments.raw("--output"))?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let name = match component {
        Some(name) => name.into_owned(),
        None => project.only_component()?,
    };

    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let model = match project.model(Some(&name), &given) {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    let known = model.warnings();
    tell(&known);
    let compiled = model.compile(&CompileOptions::default());
    let mut run = match compiled.and_then(|compiled| compiled.simulate(&options)) {
        Ok(run) => run,
        Err(error) => return Ok(fail(&error)),
    };
    // Before the run, so that a wrong name costs no time.
    let output = target.as_ref().map(open).transpose()?;
    // Some models have something to do at the end.
    let ended = run.run().and_then(|_| run.finish());
    for message in run.take_messages() {
        complain(message.text.strip_suffix('\n').unwrap_or(&message.text));
    }
    tell(run.warnings().iter().filter(|warning| !known.contains(warning)));
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let mut verdict = ended.map_or_else(|error| fail(&error), |()| Verdict::Good);
    match output {
        Some((file, format)) => run.results().write(file, format, units)?,
        None => show(&run.results(), units)?,
    }
    for table in tables(arguments, &run, &mut verdict) {
        match target {
            None => complain(table.trim_end()),
            Some(_) => print(&table)?,
        }
    }
    Ok(verdict)
}

/// What was asked for about a finished run.
pub fn tables(arguments: &Arguments, run: &Simulation, verdict: &mut Verdict) -> Vec<String> {
    let mut tables = Vec::new();
    if arguments.has("--summary") {
        tables.push(run.summary().to_string());
    }
    if arguments.has("--energy") {
        match run.energy() {
            Ok(report) => tables.push(report.to_string()),
            Err(error) => *verdict = fail(&error),
        }
    }
    if arguments.has("--profile") {
        match run.profile() {
            Ok(profile) => tables.push(profile.to_string()),
            Err(error) => *verdict = fail(&error),
        }
    }
    tables
}

pub fn tell<'m>(messages: impl IntoIterator<Item = &'m Diagnostic>) {
    for message in messages {
        complain(&(readable(message) + "\n"));
    }
}

/// The compiled model that the arguments name, or none after its errors were shown.
pub fn compiled(arguments: &Arguments, adjustable: Vec<String>) -> Outcome<Option<CompiledModel>> {
    let (path, component) = match arguments.free.as_slice() {
        [] => return refuse("name a model file or a directory"),
        [path] => (path, None),
        [path, component] => (path, Some(component.to_string_lossy())),
        _ => return refuse("too many arguments; there is one path and one component"),
    };
    let overrides = overrides(arguments)?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let name = match component {
        Some(name) => name.into_owned(),
        None => project.only_component()?,
    };
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let compiled = project.model(Some(&name), &given).and_then(|model| {
        tell(&model.warnings());
        model.compile(&CompileOptions { adjustable, ..CompileOptions::default() })
    });
    match compiled {
        Ok(compiled) => Ok(Some(compiled)),
        Err(error) => {
            fail(&error);
            Ok(None)
        }
    }
}

pub fn fail(error: &Error) -> Verdict {
    tell(error.messages());
    Verdict::Bad
}

pub fn overrides(arguments: &Arguments) -> Outcome<Vec<(String, String)>> {
    let read = |text: &str| match text.split_once('=') {
        Some((name, value)) if !name.trim().is_empty() && !value.trim().is_empty() => {
            Ok((name.trim().to_owned(), value.trim().to_owned()))
        }
        _ => refuse(format!("`--set` needs NAME=VALUE, not `{text}`")),
    };
    arguments.texts("--set")?.into_iter().map(read).collect()
}

pub fn options(arguments: &Arguments) -> Outcome<Options> {
    let list = |name| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    let mut options = Options {
        max_step: time(arguments, "--max-step")?,
        without: list("--without")?,
        interval: time(arguments, "--interval")?,
        events: arguments.has("--events"),
        conserve_impulses: arguments.has("--conserve-impulses"),
        energy: arguments.has("--energy"),
        profile: arguments.has("--profile"),
        memory_limit: Some(MEMORY),
        ..Options::default()
    };
    if options.events && options.interval.is_none() {
        return refuse("`--events` has a meaning only with `--interval`");
    }
    options.stop = time(arguments, "--stop")?.unwrap_or(options.stop);
    options.rtol = number(arguments, "--rtol")?.unwrap_or(options.rtol);
    options.atol = number(arguments, "--atol")?.unwrap_or(options.atol);
    if let Some(name) = arguments.text("--method")? {
        options.method = method(name)?;
    }
    let record = list("--record")?;
    if !record.is_empty() {
        options.record = record;
    }
    Ok(options)
}

pub fn target(output: Option<&OsStr>) -> Outcome<Target> {
    let Some(output) = output.filter(|output| *output != "-") else { return Ok(None) };
    let path = PathBuf::from(output);
    let format = Format::of(&path)?;
    Ok(Some((path, format)))
}

/// Creates the file for the results.
pub fn open((path, format): &(PathBuf, Format)) -> Outcome<(File, Format)> {
    match File::create(path) {
        Ok(file) => Ok((file, *format)),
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

/// Writes a table to standard output, whose reader may leave early.
pub fn show(results: &Results, units: ExportUnits) -> Outcome<()> {
    let mut screen = Screen::default();
    let result = results.write(&mut screen, Format::Csv, units);
    if screen.closed { Ok(()) } else { Ok(result?) }
}
