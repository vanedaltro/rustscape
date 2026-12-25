//! `rustscape osdi`: shows what a library of compiled models offers. Also the
//! options with which other commands use such libraries.

use std::fmt::Write;

use rustscape::osdi::{Quantity, ValueKind};
use rustscape::session::{CompiledModels, Project, readable};
use rustscape::{Constant, Interface};

use crate::arguments::{Arguments, Command, Flag};
use crate::report::print;
use crate::{Outcome, Verdict, refuse};

/// Options of `run` and `check` for compiled models.
pub const FLAGS: [Flag; 2] = [
    Flag::list(
        "--osdi",
        "FILE",
        "a library of compiled compact models (`.osdi`) that the model uses; its code\n\
         runs with your rights; can be given several times",
    ),
    Flag::list(
        "--simulator-value",
        "NAME=NUMBER",
        "what models in Verilog-A, compiled or not, get for `$simparam(\"NAME\")`, such\n\
         as `gmin=1e-12`; can be given several times",
    ),
];

pub const COMMAND: Command = Command {
    name: "osdi",
    summary: "Show the models in a library of compiled compact models.",
    usage: "FILE",
    flags: &[],
    notes: "\
FILE is a library with the interface OSDI in version 0.4 or 0.5, which compilers
for Verilog-A write. This loads it, so its code runs with your rights: do this
only with a file that you trust. A library in a directory of a project is never
loaded unless `--osdi` names it.

examples:
  rustscape osdi diode.osdi
  rustscape run amplifier.scape --osdi diode.osdi
",
    work,
};

/// Adds the libraries and values that the arguments name.
pub fn add(arguments: &Arguments, project: &mut Project) -> Outcome<()> {
    for text in arguments.texts("--simulator-value")? {
        let value = text.split_once('=').and_then(|(name, value)| {
            Some((name.trim(), value.trim().parse::<f64>().ok().filter(|own| own.is_finite())?))
        });
        match value {
            Some((name, value)) if !name.is_empty() => project.set_simulator_value(name, value),
            _ => {
                let text = format!("`--simulator-value` needs `NAME=NUMBER`, not `{text}`");
                return refuse(text);
            }
        }
    }
    for path in arguments.texts("--osdi")? {
        project.add_compiled_models(path)?;
    }
    Ok(())
}

fn plain(text: &str) -> String {
    text.replace(|c: char| c.is_control(), " ").trim().to_owned()
}

fn number(value: f64) -> String {
    if value == 0.0 || (1e-3..1e6).contains(&value.abs()) {
        value.to_string()
    } else {
        format!("{value:e}")
    }
}

fn row(text: &mut String, width: usize, name: &str, value: &str, about: &str) {
    let line = format!("    {name:<width$}  {value}  {about}");
    let _ = writeln!(text, "{}", line.trim_end());
}

fn parameters(text: &mut String, interface: &Interface, known: &[Quantity]) {
    let width = interface.parameters.iter().map(|own| own.name.chars().count());
    let width = width.max().unwrap_or(0).min(30);
    text.push_str("  parameters:\n");
    for (k, own) in interface.parameters.iter().enumerate() {
        let values = own.values.iter().map(|value| match value {
            Constant::Number(value) => number(*value),
            Constant::Text(value) => format!("'{}'", plain(value)),
        });
        let values: Vec<String> = values.collect();
        let mut value = values.join(" ");
        if !own.dims.is_empty() {
            value = format!("[{value}]");
        }
        let source = known.get(k);
        let unit = source.map_or(if own.unit.is_some() { "K" } else { "" }, |own| &own.unit);
        if !unit.is_empty() {
            let _ = write!(value, " {}", plain(unit));
        }
        let mut about = match (source, own.name.as_str()) {
            (Some(source), _) => plain(&source.description),
            (None, name) if name.starts_with("temperature") => "of the device".to_owned(),
            (None, name) if name.starts_with("terminals") => {
                "how many are connected, from the first".to_owned()
            }
            (None, _) => "names of results to show, such as 'gm, id'".to_owned(),
        };
        if let Some(source) = source.filter(|source| source.name != own.name) {
            about = format!("(`{}`) {about}", plain(&source.name));
        }
        row(text, width, &own.name, &value, &about);
    }
}

fn describe(library: &CompiledModels) -> String {
    let mut text = format!("interface: OSDI {}\n", library.version());
    for model in library.models() {
        let Some(interface) = library.interface(model.name()) else { continue };
        let names =
            |nodes: &mut dyn Iterator<Item = &str>| nodes.map(plain).collect::<Vec<_>>().join(", ");
        let _ = writeln!(text, "\ncomponent {}", plain(model.name()));
        let ports = names(&mut interface.ports.iter().map(|port| port.name.as_str()));
        let _ = writeln!(text, "  terminals: {ports}");
        if !model.internal().is_empty() {
            let inside = names(&mut model.internal().iter().map(|node| node.name.as_str()));
            let _ = writeln!(text, "  unknowns inside: {inside}");
        }
        parameters(&mut text, &interface, model.parameters());
        if !model.results().is_empty() {
            text.push_str("  results:\n");
            let width = model.results().iter().map(|own| own.name.chars().count());
            let width = width.max().unwrap_or(0).min(30);
            for own in model.results().iter().filter(|own| own.kind != ValueKind::Text) {
                row(
                    &mut text,
                    width,
                    &plain(&own.name),
                    &plain(&own.unit),
                    &plain(&own.description),
                );
            }
        }
    }
    text
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let [path] = arguments.free.as_slice() else {
        return refuse("name one library of compiled models, such as `diode.osdi`");
    };
    let mut project = Project::new();
    let library = match project.add_compiled_models(path) {
        Ok(library) => library,
        Err(error) if error.code() == "unreadable" => return Err(error.into()),
        Err(error) => return Ok(crate::run::fail(&error)),
    };
    for note in library.notes() {
        crate::report::complain(&(readable(note) + "\n"));
    }
    print(&describe(&library))?;
    Ok(Verdict::Good)
}
