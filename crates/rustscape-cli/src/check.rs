//! `rustscape check`: looks for mistakes without simulating.

use std::collections::BTreeSet;
use std::path::PathBuf;

use rustscape::multibody::Import;
use rustscape::session::{CompileOptions, MixedOptions, Project, readable};
use rustscape::spice::Dialect;
use rustscape::{Diagnostic, Origin};
use serde_json::json;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, is_error, machine_readable, print};
use crate::{Outcome, Verdict, files, osdi, package, refuse, unit};

pub const COMMAND: Command = Command {
    name: "check",
    summary: "Look for mistakes in models without simulating them.",
    usage: "[PATH ...] [OPTION ...]",
    flags: &[
        Flag::with("--format", "text|json", "how to show what is found (default: text)"),
        Flag::list(
            "--model",
            "NAME",
            "also build this component as a complete model and solve for its start, which\n\
             finds missing equations and references; can be given several times",
        ),
        LIBRARY,
        VERILOG,
        DISCIPLINE,
        unit::FLAGS[0],
        unit::FLAGS[1],
        unit::FLAGS[2],
        unit::FLAGS[3],
        unit::FLAGS[4],
        osdi::FLAGS[0],
        osdi::FLAGS[1],
        DIALECT,
        ROBOT,
        MESHES,
    ],
    notes: "\
Each PATH is a model file or a directory with model files, which are checked
together. Without a path, it is the current directory. A directory is the root
of the names: `models/pumps/gear.scape` defines `pumps.gear` in `models`. A
Verilog-A file, which ends in `.va`, is checked for itself; one that belongs to
the models is given with `--verilog`. Files in digital Verilog, which end in
`.v`, are checked together.

What is found goes to standard output. Only errors lead to exit code 1.
docs/command-line.md describes the JSON, docs/language/diagnostics.md the codes.

examples:
  rustscape check models
  rustscape check bench.scape --format json
",
    work,
};

/// Also an option of `run` and of those that generate code.
pub const DIALECT: Flag = Flag::with(
    "--dialect",
    "NAME",
    "for SPICE netlists: `ngspice` (default), `ltspice` or `pspice`",
);

/// The program that netlists were written for.
pub fn dialect(arguments: &Arguments) -> Outcome<Dialect> {
    let name = arguments.text("--dialect")?.unwrap_or("ngspice");
    match Dialect::from_name(name) {
        Some(dialect) => Ok(dialect),
        None => refuse(format!(
            "there is no dialect `{name}`; there are `ngspice`, `ltspice` and `pspice`"
        )),
    }
}

/// Also an option of `run` and of those that generate code.
pub const LIBRARY: Flag = Flag::list(
    "--library",
    "DIRECTORY",
    "a directory with further definitions that the models use, or a SPICE netlist\n\
     with subcircuits; can be given several times",
);

/// Also an option of `run`, `realtime` and `generate`.
pub const VERILOG: Flag = Flag::list(
    "--verilog",
    "FILE",
    "a file in Verilog-A whose modules the models use as components, and which can\n\
     use theirs, or another file of a program in digital Verilog; can be given\n\
     several times",
);

/// Also an option of `run`, `realtime` and `generate`.
pub const DISCIPLINE: Flag = Flag::list(
    "--discipline",
    "NAME=DOMAIN",
    "the domain for nets of a discipline in the files of `--verilog`, as in\n\
     `hydraulic=pumps.fluid`; the usual disciplines have one",
);

/// Also an option of `run`, `realtime` and `generate`.
pub const ROBOT: Flag = Flag::list(
    "--robot",
    "FILE",
    "a robot in URDF that the models use as a component with the name of the robot\n\
     and a port for each driven joint; can be given several times",
);

/// Goes with [`ROBOT`].
pub const MESHES: Flag = Flag::with(
    "--meshes",
    "FOLDER",
    "with `--robot`: the folder with the files that elements `mesh` name; paths with\n\
     `package://` begin there, and no file outside it is read. Without it, meshes are\n\
     left out",
);

/// A project with the paths, libraries, modules and robots of a command.
pub fn project(arguments: &Arguments, roots: &[PathBuf]) -> Outcome<Project> {
    let mut project = Project::new();
    project.set_dialect(dialect(arguments)?);
    for root in roots {
        files::refuse_compiled(root)?;
        if unit::is_unit(root) {
            project.add_unit(root, None, unit::options(arguments)?)?;
        } else {
            project.add_path(files::models(root)?)?;
        }
    }
    package::add(&mut project, roots)?;
    for library in arguments.texts("--library")? {
        project.add_library(library)?;
    }
    let modules = arguments.texts("--verilog")?;
    let disciplines = arguments.texts("--discipline")?;
    let machines = arguments.texts("--robot")?;
    if let [program] = roots
        && files::is_verilog(program)
        && let Some(name) =
            [(&modules, "--verilog"), (&disciplines, "--discipline"), (&machines, "--robot")]
                .iter()
                .filter(|(_, name)| *name != "--verilog" || !files::is_digital(program))
                .find_map(|(given, name)| (!given.is_empty()).then_some(name))
    {
        return refuse(format!(
            "`{name}` is for models in Scape; give their file or directory instead of `{}`",
            program.display()
        ));
    }
    if modules.is_empty() && !disciplines.is_empty() {
        return refuse("`--discipline` has a meaning only with `--verilog`");
    }
    for file in modules {
        project.add_verilog(file)?;
    }
    let meshes = arguments.raw("--meshes").map(PathBuf::from);
    if machines.is_empty() && meshes.is_some() {
        return refuse("`--meshes` has a meaning only with `--robot`");
    }
    let import = Import { meshes, ..Import::default() };
    for file in machines {
        if let Err(error) = project.add_robot_with(file, &import) {
            let place = error.file().zip(error.line());
            let place = place.map_or_else(String::new, |(file, line)| format!("{file}:{line}: "));
            return refuse(format!("{place}{}", error.message()));
        }
    }
    for text in disciplines {
        match text.split_once('=').map(|(name, domain)| (name.trim(), domain.trim())) {
            Some((name, domain)) if !name.is_empty() && !domain.is_empty() => {
                project.add_discipline(name, domain);
            }
            _ => return refuse(format!("`--discipline` needs NAME=DOMAIN, not `{text}`")),
        }
    }
    unit::add(arguments, &mut project)?;
    osdi::add(arguments, &mut project)?;
    Ok(project)
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => {
            return refuse(format!("`--format` is `text` or `json`, not `{other}`"));
        }
    };
    let (mut programs, others): (Vec<_>, Vec<_>) =
        arguments.free.iter().cloned().partition(|path| files::is_verilog(path.as_ref()));
    let scape = programs.is_empty() || !others.is_empty();
    let roots = if scape { files::roots(&others)? } else { Vec::new() };
    let roots: Vec<PathBuf> =
        roots.iter().map(|root| files::models(root)).collect::<Outcome<_>>()?;
    let paths = if scape { files::collect(&roots)? } else { Vec::new() };
    let netlists = if scape { files::netlists(&roots)? } else { Vec::new() };
    let mut added = arguments.texts("--verilog")?;
    added.extend(arguments.texts("--robot")?);
    let mut own: BTreeSet<String> =
        paths.iter().chain(&netlists).map(|path| path.display().to_string()).collect();
    own.extend(added.iter().map(ToString::to_string));
    let mut found = Vec::new();
    let mut names = arguments.texts("--model")?;
    let mut wanted = Vec::new();
    let mut digital: Vec<_> =
        programs.extract_if(.., |path| files::is_digital((*path).as_ref())).collect();
    let checked = programs.len() + digital.len();
    let first = (!digital.is_empty()).then(|| digital.remove(0));
    for path in programs.iter().chain(&first) {
        let mut program = Project::open(path)?;
        if program.is_digital() {
            for more in &digital {
                program.add_verilog(more)?;
            }
        }
        for library in arguments.texts("--library")? {
            program.add_library(library)?;
        }
        add(&mut found, program.check().into_iter());
        let modules = program.components();
        let models = names.extract_if(.., |name| modules.iter().any(|own| own == name)).collect();
        wanted.push((program, models));
    }
    let project = project(arguments, &roots)?;
    // Hints about a library are for its authors.
    add(&mut found, project.check().into_iter().filter(|m| is_error(m) || !is_foreign(m, &own)));
    wanted.push((project, names));
    if !found.iter().any(is_error) {
        for (project, names) in &wanted {
            for name in names {
                add(&mut found, whole(project, name).into_iter());
            }
        }
    }
    let errors = found.iter().filter(|message| is_error(message)).count();
    if json {
        let list: Vec<_> = found.iter().map(machine_readable).collect();
        let text = json!({ "version": 1, "diagnostics": list });
        print(&format!("{text:#}\n"))?;
    } else {
        let text: String = found.iter().map(|message| readable(message) + "\n\n").collect();
        print(&text)?;
        let counts = [
            count(paths.len() + netlists.len() + checked + added.len(), "file"),
            count(errors, "error"),
            count(found.len() - errors, "warning or note"),
        ];
        complain(&counts.join(", "));
    }
    Ok(if errors == 0 { Verdict::Good } else { Verdict::Bad })
}

/// A number of things, such as `2 files`.
fn count(number: usize, thing: &str) -> String {
    match number {
        1 => format!("1 {thing}"),
        _ => format!("{number} {}s", thing.replace(" or ", "s or ")),
    }
}

/// Adds messages, each only once.
fn add(found: &mut Vec<Diagnostic>, more: impl Iterator<Item = Diagnostic>) {
    for message in more {
        if !found.contains(&message) {
            found.push(message);
        }
    }
}

fn is_foreign(message: &Diagnostic, own: &BTreeSet<String>) -> bool {
    match message.labels.first() {
        Some((Origin::Source { file, .. }, _)) => !own.contains(&**file),
        _ => false,
    }
}

/// What is wrong with a component as a complete model.
fn whole(project: &Project, name: &str) -> Vec<Diagnostic> {
    if project.is_digital() {
        return match project.digital(Some(name), &[]) {
            Ok(model) => model.warnings().to_vec(),
            Err(error) => error.messages().to_vec(),
        };
    }
    if project.is_mixed() {
        return match project.mixed(Some(name), &[], &MixedOptions::default()) {
            Ok(model) => model.warnings().to_vec(),
            Err(error) => error.messages().to_vec(),
        };
    }
    let model = match project.model(Some(name), &[]) {
        Ok(model) => model,
        Err(error) => return error.messages().to_vec(),
    };
    let compiled = model.compile(&CompileOptions::default());
    compiled.and_then(|compiled| compiled.check()).unwrap_or_else(|error| {
        model.warnings().into_iter().chain(error.messages().iter().cloned()).collect()
    })
}
