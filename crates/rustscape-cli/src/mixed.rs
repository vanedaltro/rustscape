//! `rustscape run` with a digital and an analog part.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use rustscape::digital::Engine;
use rustscape::digital::wave::Format as Waveform;
use rustscape::results::{ExportUnits, Selection};
use rustscape::session::{
    CompiledModel, End, Link, MixedModel, MixedOptions, MixedSimulation, Options, Project,
};

use crate::arguments::Arguments;
use crate::digital::{Waves, paths, ticks};
use crate::report::{complain, print};
use crate::run::{
    compiling, fail, open, options, overrides, quiet, show, tables, target, tell, tell_faults, view,
};
use crate::{Outcome, Verdict, check, files, refuse, watch};

/// Options that only such models have.
pub const OWN: [&str; 6] = [
    "--connect-rules",
    "--discipline-resolution",
    "--converters",
    "--waves",
    "--digital",
    "--link",
];

pub fn work(arguments: &Arguments, path: &OsStr, component: Option<&str>) -> Outcome<Verdict> {
    watch::none(arguments, "a model with a digital part")?;
    // Everything that can be wrong with the arguments comes first.
    let options = options(arguments)?;
    let table = target(arguments.raw("--output"))?;
    let waveform = waveform(arguments)?;
    let model = if files::is_mixed(path.as_ref()) {
        program(arguments, path, component)?
    } else {
        coupled(arguments, path, component)?
    };
    let model = match model {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    tell(model.warnings());
    let options = selected(options, &model)?;
    let mut run = match model.simulate(&options) {
        Ok(run) => run,
        Err(error) => return Ok(fail(&error)),
    };
    let mut waves = Waves::new();
    if let (Some((path, format)), Some(engine)) = (waveform, run.digital()) {
        let items = chosen(arguments, engine)?;
        run.record(&items);
        if let Some(engine) = run.digital() {
            waves.open(path, format, engine)?;
        }
    }
    let output = table.as_ref().map(open).transpose()?;
    let mut reports = Vec::new();
    if arguments.has("--converters") {
        let all: Vec<String> = model.converters().iter().map(ToString::to_string).collect();
        reports.push(match &all[..] {
            [] => "no converters were inserted\n".to_owned(),
            _ => all.join("\n") + "\n",
        });
    }
    let ended = follow(&mut run, options.stop, &mut waves)?;
    let mut verdict = match ended {
        Ok(()) => Verdict::Good,
        Err(error) => fail(&error),
    };
    tell_faults(run.analog());
    let known = model.warnings();
    tell(run.analog().warnings().iter().filter(|warning| !known.contains(warning)));
    let units = if arguments.has("--si") { ExportUnits::Si } else { ExportUnits::Declared };
    let shown = output.is_none() && !quiet(arguments);
    match output {
        Some((file, format)) => run.results().write(file, format, units)?,
        None if shown => show(&run.results(), units)?,
        None => {}
    }
    view(arguments, run.analog(), &mut verdict)?;
    reports.extend(tables(arguments, run.analog(), &mut verdict));
    for report in reports {
        if shown {
            complain(report.trim_end());
        } else {
            print(&report)?;
        }
    }
    Ok(verdict)
}

type Built = Result<MixedModel, rustscape::session::Error>;

/// A program in Verilog-AMS.
fn program(arguments: &Arguments, path: &OsStr, module: Option<&str>) -> Outcome<Built> {
    for name in ["--digital", "--link", "--phasor", "--rotating", "--fault"] {
        if arguments.has(name) {
            return refuse(format!("`{name}` is for models in Scape; this program has both parts"));
        }
    }
    let detailed = match arguments.text("--discipline-resolution")? {
        None | Some("basic") => false,
        Some("detailed") => true,
        Some(other) => {
            let text = "`--discipline-resolution` is `basic` or `detailed`, not";
            return refuse(format!("{text} `{other}`"));
        }
    };
    let rules = arguments.text("--connect-rules")?.map(str::to_owned);
    let own = MixedOptions { rules, detailed, ..MixedOptions::default() };
    let overrides = overrides(arguments)?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    Ok(project.mixed(module, &given, &own))
}

/// A model in Scape and a design in digital Verilog.
fn coupled(arguments: &Arguments, path: &OsStr, component: Option<&str>) -> Outcome<Built> {
    for name in ["--connect-rules", "--discipline-resolution", "--converters"] {
        if arguments.has(name) {
            return refuse(format!("`{name}` is for a program in Verilog-AMS"));
        }
    }
    let compiling = compiling(arguments)?;
    let files = arguments.texts("--digital")?;
    if let Some(wrong) = files.iter().find(|file| !files::is_digital(Path::new(file))) {
        return refuse(format!("`{wrong}` is not in digital Verilog; such files end in `.v`"));
    }
    let overrides = overrides(arguments)?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let mut design = Project::open(files[0])?;
    for more in &files[1..] {
        design.add_verilog(more)?;
    }
    let name = match component {
        Some(name) => name.to_owned(),
        None => project.only_component()?,
    };
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let digital = match design.digital(None, &[]) {
        Ok(digital) => digital,
        Err(error) => return Ok(Err(error)),
    };
    tell(digital.warnings());
    let names: Vec<String> =
        digital.program().items.iter().map(|item| digital.program().path(item)).collect();
    let links = arguments.texts("--link")?.into_iter().map(|text| link(text, &names));
    let links = links.collect::<Outcome<Vec<Link>>>()?;
    let model = project.model_with_faults(Some(&name), &given, &crate::faults::chosen(arguments)?);
    Ok(model.and_then(|model| model.coupled(Some(&digital), &links, &compiling)))
}

/// `TO=FROM`, `TO=FROM,LOW,HIGH`
fn link(text: &str, nets: &[String]) -> Outcome<Link> {
    let wrong = || refuse(format!("`--link` needs TO=FROM or TO=FROM,LOW,HIGH, not `{text}`"));
    let Some((to, from)) = text.split_once('=') else { return wrong() };
    let mut parts = from.split(',').map(str::trim);
    let (to, from) = (to.trim(), parts.next().unwrap_or_default());
    let values: Vec<&str> = parts.collect();
    let is_net = |name: &str| nets.iter().any(|own| own == name);
    let levels = match &values[..] {
        [] => None,
        [low, high] => match (low.parse::<f64>(), high.parse::<f64>()) {
            (Ok(low), Ok(high)) => Some((low, high)),
            _ => return wrong(),
        },
        _ => return wrong(),
    };
    match (is_net(to), is_net(from), levels) {
        (false, true, Some((low, high))) => {
            Ok(Link::new(End::net(from), End::levels(to, low, high)))
        }
        (true, false, Some((low, high))) => {
            Ok(Link::new(End::hysteresis(from, high, low), End::net(to)))
        }
        (false, true, None) => Ok(Link::new(End::net(from), End::number(to))),
        (true, false, None) => Ok(Link::new(End::number(from), End::net(to))),
        (true, true, _) => refuse(format!("`{to}` and `{from}` are both in the digital part")),
        (false, false, _) => {
            refuse(format!("neither `{to}` nor `{from}` is a net or variable of the digital part"))
        }
    }
}

/// Runs to the end, or until it fails.
fn follow(
    run: &mut MixedSimulation,
    stop: f64,
    waves: &mut Waves,
) -> Outcome<Result<(), rustscape::session::Error>> {
    let ended = loop {
        let progress = run.advance_once(stop);
        for message in run.take_messages() {
            complain(message.text.strip_suffix('\n').unwrap_or(&message.text));
        }
        let moments = run.take_moments();
        if let Some(engine) = run.digital() {
            waves.follow(engine, &moments)?;
        }
        match progress {
            Ok(None) => {}
            Ok(Some(_)) => break Ok(()),
            Err(error) => break Err(error),
        }
    };
    // Also after an error, up to which the files are complete.
    if let Some(engine) = run.digital() {
        let last = ticks(run.time(), engine.program().tick)?;
        waves.finish(last.max(engine.time()))?;
    }
    let ended = ended.and_then(|()| run.finish());
    for message in run.take_messages() {
        complain(message.text.strip_suffix('\n').unwrap_or(&message.text));
    }
    Ok(ended)
}

fn waveform(arguments: &Arguments) -> Outcome<Option<(PathBuf, Waveform)>> {
    let Some(path) = arguments.raw("--waves").map(PathBuf::from) else { return Ok(None) };
    match Waveform::of(&path) {
        Some(format) => Ok(Some((path, format))),
        None => refuse(format!("`{}` must end in `.vcd` or `.fst`", path.display())),
    }
}

/// Only the patterns that say something about the analog part. The others must
/// match something digital.
fn selected(mut options: Options, model: &MixedModel) -> Outcome<Options> {
    let analog = names(model.analog());
    let digital: Vec<String> = model.digital().map_or_else(Vec::new, |own| {
        own.program().items.iter().map(|item| own.program().path(item)).collect()
    });
    let any = |pattern: &str, names: &[String]| {
        names.iter().any(|name| Selection::new(&[pattern]).contains(name))
    };
    if options.record != ["**"] {
        for pattern in &options.record {
            if !any(pattern, &analog) && !any(pattern, &digital) {
                return refuse(format!("no variable matches `{pattern}`"));
            }
        }
        options.record.retain(|pattern| any(pattern, &analog));
        if options.record.is_empty() {
            // The table needs something.
            options.record.push("**".to_owned());
        }
    }
    Ok(options)
}

fn names(model: &CompiledModel) -> Vec<String> {
    model.variables().into_iter().map(|own| own.name).collect()
}

/// The digital nets and variables to record.
fn chosen(arguments: &Arguments, engine: &Engine) -> Outcome<Vec<u32>> {
    let wanted = arguments.texts("--record")?;
    let wanted = if wanted.is_empty() { vec!["**"] } else { wanted };
    let selection = Selection::new(&wanted).without(&arguments.texts("--without")?);
    let paths = paths(engine);
    let all = (0..).zip(&paths);
    // Names with `#` are internal.
    let own = all.filter(|(_, name)| !name.contains('#') && selection.contains(name));
    Ok(own.map(|(item, _)| item).collect())
}
