//! `rustscape run`: simulates a model.

use std::ffi::OsStr;
use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::PathBuf;

use rustscape::Diagnostic;
use rustscape::results::{EnergyReport, ExportUnits};
use rustscape::session::{
    CompileOptions, CompiledModel, Error, Format, Model, Netlist, Options, Phasor, Results,
    Simulation, ViewOptions, method, readable,
};

use crate::arguments::{Arguments, Command, Flag};
use crate::faults::{self, FAULT};
use crate::quantity::{frequency, number, time};
use crate::report::{complain, print};
use crate::watch::Wishes;
use crate::{Outcome, Verdict, check, digital, files, mixed, netlist, osdi, refuse, unit, watch};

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
        FAULT,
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
        Flag::with(
            "--view",
            "FILE.html",
            "write a page that shows the mechanisms of the model in motion, to be opened with\n\
             a browser; the table is then written only with `--output`",
        ),
        Flag::list(
            "--plot",
            "PATTERN",
            "with `--view` or `--watch`: also plot the variables that match, as in\n\
             `robot.*.q`; for `--view` they must be recorded",
        ),
        watch::FLAGS[0],
        watch::FLAGS[1],
        watch::FLAGS[2],
        watch::FLAGS[3],
        watch::FLAGS[4],
        Flag::switch("--si", "write values in SI units, not in those of the declarations"),
        Flag::switch("--energy", "show which components supplied, stored and lost energy"),
        Flag::switch("--summary", "show steps, iterations, events and elapsed time"),
        Flag::switch(
            "--profile",
            "show which components caused steps, iterations and events, and what took how long",
        ),
        Flag::with(
            "--threads",
            "NUMBER",
            "how many threads compute the steps of a large network, or 0 for all processors;\n\
             the results are the same (default: 1)",
        ),
        Flag::switch(
            "--split",
            "split the model at the couplers in it, so that each piece has its own steps and\n\
             thread; needs `--interval`, and shows the error of each coupler",
        ),
        Flag::switch(
            "--places",
            "run the model once and propose components that a coupler could replace, with the\n\
             gain and error to expect; splits nothing and writes no results",
        ),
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
        Flag::with("--fixed-step", "TIME", "steps of this length, without a check of their errors"),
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
        unit::FLAGS[0],
        unit::FLAGS[1],
        unit::FLAGS[2],
        unit::FLAGS[3],
        unit::FLAGS[4],
        osdi::FLAGS[0],
        osdi::FLAGS[1],
        Flag::with(
            "--analysis",
            "NAME",
            "for a SPICE netlist with several: `op`, `dc`, `ac` or `tran`, or its number\n\
             in the order of the netlist",
        ),
        check::DIALECT,
        check::ROBOT,
        check::MESHES,
        PHASOR[0],
        PHASOR[1],
    ],
    notes: "\
PATH is a model file, a directory or a simulation unit (`.fmu`). A file with one
component needs no name; in a directory, COMPONENT is the name with its namespace,
such as `pumps.gear`.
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

A SPICE netlist (`.cir`, `.ckt`, `.net`, `.sp`, `.spi`, `.spice`, `.cki`) runs its
own analysis. `--set` then changes a parameter of `.param` or `temp`, as in
`--set load=4.7k`.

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
  rustscape run crane.scape --stop 5 --view crane.html --plot \"load.*\"
  rustscape run crane.scape --watch --pace 1 --save-changes crane.csv
  rustscape run car.scape --unit engine=vendor/engine.fmu --isolate
  rustscape run amplifier.scape --osdi transistor.osdi
  rustscape run network.scape --phasor \"50 Hz\" --rotating generator.theta --stop 60
  rustscape run lamp.scape --fault \"open(coil.p, from = 2 ms)\" --stop \"5 ms\"
  rustscape run filter.cir --analysis ac --record \"v(out)\"
",
    work,
};

/// How much memory recorded values use before older ones move to a file.
const MEMORY: usize = 256 << 20;

/// A file for the results, or none for standard output.
pub type Target = Option<(PathBuf, Format)>;

/// Refuses what a run in pieces, or the search for places, would ignore.
fn pieces(arguments: &Arguments) -> Outcome<()> {
    if arguments.has("--split") && arguments.has("--places") {
        return refuse("`--places` runs the model in one piece; leave out `--split`");
    }
    for (name, what) in [("--split", "a run in pieces"), ("--places", "the search for places")] {
        if arguments.has(name) {
            watch::none(arguments, what)?;
        }
    }
    Ok(())
}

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
    if !Netlist::is_netlist(path) && arguments.has("--analysis") {
        return refuse("`--analysis` has a meaning only for a SPICE netlist");
    }
    let others = ["--view", "--plot", "--fault", "--split", "--places"];
    if let Some(name) = mixed::OWN.iter().chain(&others).find(|name| arguments.has(name))
        && Netlist::is_netlist(path)
    {
        return refuse(format!("`{name}` has no meaning for a SPICE netlist"));
    }
    pieces(arguments)?;
    if Netlist::is_netlist(path) {
        watch::none(arguments, "a SPICE netlist")?;
    }
    if files::is_mixed(path.as_ref()) || arguments.has("--digital") {
        for name in ["--split", "--places"] {
            if arguments.has(name) {
                return refuse(format!("`{name}` has no meaning for a model with a digital part"));
            }
        }
        return mixed::work(arguments, path.as_ref(), component.as_deref());
    }
    if let Some(name) = mixed::OWN.iter().find(|name| arguments.has(name)) {
        return refuse(format!(
            "`{name}` is for a file in Verilog-AMS, which ends in `.vams`, or with `--digital`"
        ));
    }
    // Everything that can be wrong with the arguments comes first.
    let overrides = overrides(arguments)?;
    let mut options = options(arguments)?;
    if arguments.has("--plot") && !arguments.has("--view") && !arguments.has("--watch") {
        return refuse("`--plot` has a meaning only with `--view` or `--watch`");
    }
    let wishes = watch::wishes(arguments)?;
    let mut compiling = compiling(arguments)?;
    compiling.adjustable = arguments.texts("--tunable")?.into_iter().map(str::to_owned).collect();
    let target = target(arguments.raw("--output"))?;
    if Netlist::is_netlist(path) {
        if compiling.phasor.is_some() {
            return refuse("`--phasor` is for models; a netlist has the analysis `.ac`");
        }
        return netlist::work(arguments, path.as_ref(), overrides, options, target.as_ref());
    }
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let name = match component {
        Some(name) => name.into_owned(),
        None => project.only_component()?,
    };

    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let chosen = faults::chosen(arguments)?;
    let model = match project.model_with_faults(Some(&name), &given, &chosen) {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    if let Some(waiting) = model.chosen_faults().iter().find(|own| own.call.is_some()) {
        let name = &waiting.name;
        return refuse(format!(
            "nothing calls the fault `{name}` here; give it a time or condition"
        ));
    }
    if let Some(own) = ["--view", "--watch"].into_iter().find(|own| arguments.has(own))
        && model.equations().scenes.is_empty()
    {
        return refuse(format!("`{name}` has no mechanism that `{own}` can show"));
    }
    if arguments.has("--view") {
        let scenes = &model.equations().scenes;
        // Everything is recorded anyway unless there is a choice.
        if arguments.has("--record") {
            options.record.extend(scenes.iter().flat_map(rustscape::Scene::needed));
            let strands = scenes.iter().flat_map(rustscape::Scene::strands);
            options.record.extend(strands.flat_map(|own| own.between).flatten());
        }
    }
    let known = model.warnings();
    tell(&known);
    if arguments.has("--places") {
        return match model.places_to_split(&compiling, &options) {
            Ok(places) => {
                print(&places.to_string())?;
                Ok(Verdict::Good)
            }
            Err(error) => Ok(fail(&error)),
        };
    }
    if arguments.has("--split") {
        return split(arguments, &model, &compiling, &options, target.as_ref());
    }
    let compiled = model.compile(&compiling);
    match compiled.and_then(|compiled| compiled.simulate(&options)) {
        Ok(run) => finish(arguments, run, &wishes, target.as_ref(), &known),
        Err(error) => Ok(fail(&error)),
    }
}

/// Runs a model in pieces.
fn split(
    arguments: &Arguments,
    model: &Model,
    compiling: &CompileOptions,
    options: &Options,
    target: Option<&(PathBuf, Format)>,
) -> Outcome<Verdict> {
    for name in ["--view", "--energy", "--profile", "--summary", "--fault", "--events"] {
        if arguments.has(name) {
            return refuse(format!("`{name}` cannot be used with `--split`"));
        }
    }
    if options.interval.is_none() {
        return refuse(
            "`--split` needs `--interval`, because the pieces have steps of their own and only \
             agree on times that are given",
        );
    }
    let made = model.split(compiling).and_then(|split| split.simulate(options));
    let mut run = match made {
        Ok(run) => run,
        Err(error) => return Ok(fail(&error)),
    };
    let output = target.map(open).transpose()?;
    let ended = run.run();
    tell(&run.warnings());
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let verdict = ended.map_or_else(|error| fail(&error), |_| Verdict::Good);
    let results = run.results()?;
    if let Some((file, format)) = output {
        results.write(file, format, units)?;
        print(&run.report().to_string())?;
    } else {
        show(&results, units)?;
        complain(run.report().to_string().trim_end());
    }
    Ok(verdict)
}

/// Completes a run and writes what was asked for. `known` are warnings that
/// were shown already.
pub fn finish(
    arguments: &Arguments,
    mut run: Simulation,
    wishes: &Wishes,
    target: Option<&(PathBuf, Format)>,
    known: &[Diagnostic],
) -> Outcome<Verdict> {
    // Before the run, so that a wrong name costs no time.
    let output = target.map(open).transpose()?;
    // What compiling found may explain why the run takes long.
    let early = run.warnings();
    tell(early.iter().filter(|warning| !known.contains(warning)));
    if arguments.has("--view")
        && let Err(error) = run.check_view(&ViewOptions::plotting(&arguments.texts("--plot")?))
    {
        return Ok(fail(&error));
    }
    let server = match watch::begin(arguments, wishes, &mut run)? {
        Ok(server) => server,
        Err(error) => return Ok(fail(&error)),
    };
    // Some models have something to do at the end.
    let ended = run.run().and_then(|_| run.finish());
    if server.is_some_and(|own| own.is_stopped()) {
        complain(&format!("note: the run was ended at {} s", run.time()));
    }
    watch::save(arguments, &run)?;
    watch::tell_missed(wishes, &run);
    for message in run.take_messages() {
        complain(message.text.strip_suffix('\n').unwrap_or(&message.text));
    }
    tell_faults(&run);
    let shown = |warning: &&Diagnostic| known.contains(warning) || early.contains(warning);
    tell(run.warnings().iter().filter(|warning| !shown(warning)));
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let mut verdict = ended.map_or_else(|error| fail(&error), |()| Verdict::Good);
    let shown = output.is_none() && !quiet(arguments);
    match output {
        Some((file, format)) => run.results().write(file, format, units)?,
        None if shown => show(&run.results(), units)?,
        None => {}
    }
    view(arguments, &run, &mut verdict)?;
    for table in tables(arguments, &run, &mut verdict) {
        if shown {
            complain(table.trim_end());
        } else {
            print(&table)?;
        }
    }
    Ok(verdict)
}

/// Says when faults began and ended.
pub fn tell_faults(run: &Simulation) {
    let changes = run.fault_changes();
    for own in &changes {
        let what = if own.began { "began" } else { "ended" };
        complain(&format!("note: the fault `{}` {what} at {} s", own.fault, own.time));
    }
    for own in run.model().chosen_faults() {
        if !changes.iter().any(|change| change.fault == own.name) {
            complain(&format!("note: the fault `{}` did not begin", own.name));
        }
    }
}

/// Whether a page takes the place of the table.
pub fn quiet(arguments: &Arguments) -> bool {
    (arguments.has("--view") || arguments.has("--watch")) && !arguments.has("--output")
}

/// Writes the page of `--view`, if there is one.
pub fn view(arguments: &Arguments, run: &Simulation, verdict: &mut Verdict) -> Outcome<()> {
    if let Some(path) = arguments.raw("--view") {
        let options = ViewOptions::plotting(&arguments.texts("--plot")?);
        if let Err(error) = run.save_view(path, &options) {
            *verdict = fail(&error);
        }
    }
    Ok(())
}

/// The accounts of energy, and what they do not have. A mechanism has accounts only if
/// it has ports.
fn accounts(run: &Simulation, report: &EnergyReport) -> String {
    let is_known = |part: &str| {
        let (own, inside) = (format!("{part}."), &report.accounts);
        inside.iter().any(|one| {
            one.component == part
                || one.component.starts_with(&own)
                || part.starts_with(&format!("{}.", one.component))
        })
    };
    let channels = run.results().columns();
    let left: Vec<String> = channels
        .iter()
        .filter_map(|own| {
            let (part, last) = own.name.rsplit_once('.')?;
            let is_left = ["energy", "power"].contains(&last) && !is_known(part);
            is_left.then(|| format!("`{}`", own.name))
        })
        .collect();
    let more = match left.as_slice() {
        [] => String::new(),
        list if list.len() > MOST_LEFT => {
            format!("{} and {} more", list[..MOST_LEFT].join(", "), list.len() - MOST_LEFT)
        }
        list => list.join(", "),
    };
    if report.accounts.is_empty() {
        // A table would have only zeros.
        let text = "No energy was accounted for: accounts are kept where power passes a port, and no \
                    part of this model has such a port. What a component has in its equations alone, \
                    or a mechanism in its bodies, springs, contacts, lines and water, is not in \
                    them.\n";
        let more = if more.is_empty() { more } else { format!("The results have {more}.\n") };
        return text.to_owned() + &more;
    }
    let mut text = report.to_string();
    if !more.is_empty() {
        text.extend(["not accounted for, in parts without ports for power: ", &more, "\n"]);
    }
    text
}

/// How many variables that belong to no account are named.
const MOST_LEFT: usize = 6;

/// What was asked for about a finished run.
pub fn tables(arguments: &Arguments, run: &Simulation, verdict: &mut Verdict) -> Vec<String> {
    let mut tables = Vec::new();
    if arguments.has("--summary") {
        tables.push(run.summary().to_string());
    }
    if arguments.has("--energy") {
        match run.energy() {
            Ok(report) => tables.push(accounts(run, &report)),
            Err(error) => *verdict = fail(&error),
        }
    }
    if arguments.has("--profile") {
        match run.profile() {
            Ok(profile) => tables.push(profile.to_string()),
            Err(error) => *verdict = fail(&error),
        }
        if let Ok(times) = run.times() {
            tables.push(times.to_string());
        }
    }
    tables
}

pub fn tell<'m>(messages: impl IntoIterator<Item = &'m Diagnostic>) {
    for message in messages {
        complain(&(readable(message) + "\n"));
    }
}

/// The model that the arguments name, or none after its errors were shown.
pub fn model(arguments: &Arguments) -> Outcome<Option<Model>> {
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
    match project.model_with_faults(Some(&name), &given, &faults::chosen(arguments)?) {
        Ok(model) => {
            tell(&model.warnings());
            Ok(Some(model))
        }
        Err(error) => {
            fail(&error);
            Ok(None)
        }
    }
}

/// The compiled model that the arguments name, or none after its errors were shown.
pub fn compiled(arguments: &Arguments, adjustable: Vec<String>) -> Outcome<Option<CompiledModel>> {
    let Some(model) = model(arguments)? else { return Ok(None) };
    match model.compile(&CompileOptions { adjustable, ..CompileOptions::default() }) {
        Ok(compiled) => Ok(Some(compiled)),
        Err(error) => {
            fail(&error);
            Ok(None)
        }
    }
}

/// Amplitudes around one frequency.
pub const PHASOR: [Flag; 2] = [
    Flag::with(
        "--phasor",
        "FREQUENCY",
        "compute amplitudes of everything that alternates with this frequency, as in\n\
         `50 Hz`, so that steps can be longer than a period; `x` becomes `x.re` and\n\
         `x.im`",
    ),
    Flag::list(
        "--rotating",
        "NAME",
        "with `--phasor`: a variable that holds an angle turning with the network, such\n\
         as that of a synchronous rotor",
    ),
];

/// The options for the compiler that the arguments give.
pub fn compiling(arguments: &Arguments) -> Outcome<CompileOptions> {
    let rotating: Vec<String> =
        arguments.texts("--rotating")?.into_iter().map(str::to_owned).collect();
    let phasor = match frequency(arguments, "--phasor")? {
        Some(frequency) => Some(Phasor { frequency, rotating }),
        None if rotating.is_empty() => None,
        None => return refuse("`--rotating` has a meaning only with `--phasor`"),
    };
    Ok(CompileOptions { phasor, ..CompileOptions::default() })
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

fn threads(arguments: &Arguments) -> Outcome<usize> {
    let Some(text) = arguments.text("--threads")? else { return Ok(1) };
    match text.trim().parse() {
        Ok(number) => Ok(number),
        Err(_) => refuse(format!("`--threads` needs a whole number, not `{text}`")),
    }
}

pub fn options(arguments: &Arguments) -> Outcome<Options> {
    let list = |name| -> Outcome<Vec<String>> {
        Ok(arguments.texts(name)?.into_iter().map(str::to_owned).collect())
    };
    let mut options = Options {
        max_step: time(arguments, "--max-step")?,
        fixed_step: time(arguments, "--fixed-step")?,
        without: list("--without")?,
        interval: time(arguments, "--interval")?,
        events: arguments.has("--events"),
        conserve_impulses: arguments.has("--conserve-impulses"),
        energy: arguments.has("--energy"),
        profile: arguments.has("--profile"),
        threads: threads(arguments)?,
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
pub struct Screen {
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
    on_screen(|screen| results.write(screen, Format::Csv, units))
}

/// Writes to standard output, whose reader may leave early.
pub fn on_screen(write: impl FnOnce(&mut Screen) -> Result<(), Error>) -> Outcome<()> {
    let mut screen = Screen::default();
    let result = write(&mut screen);
    if screen.closed { Ok(()) } else { Ok(result?) }
}
