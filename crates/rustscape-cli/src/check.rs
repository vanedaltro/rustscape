//! `rustscape check`: looks for mistakes without simulating.

use std::collections::BTreeSet;
use std::path::PathBuf;

use rustscape::session::{CompileOptions, Project, readable};
use rustscape::spice::Dialect;
use rustscape::{Diagnostic, Origin};
use serde_json::json;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, is_error, machine_readable, print};
use crate::{Outcome, Verdict, files, refuse};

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
        DIALECT,
    ],
    notes: "\
Each PATH is a model file or a directory with model files, which are checked
together. Without a path, it is the current directory. A directory is the root
of the names: `models/pumps/gear.scape` defines `pumps.gear` in `models`.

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

/// A project with the paths and libraries of a command.
pub fn project(arguments: &Arguments, roots: &[PathBuf]) -> Outcome<Project> {
    let mut project = Project::new();
    project.set_dialect(dialect(arguments)?);
    for root in roots {
        project.add_path(root)?;
    }
    for library in arguments.texts("--library")? {
        project.add_library(library)?;
    }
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
    let roots = files::roots(&arguments.free)?;
    let (paths, netlists) = (files::collect(&roots)?, files::netlists(&roots)?);
    let project = project(arguments, &roots)?;
    let own = paths.iter().chain(&netlists);
    let own: BTreeSet<String> = own.map(|path| path.display().to_string()).collect();
    let mut found = Vec::new();
    // Hints about a library are for its authors.
    add(&mut found, project.check().into_iter().filter(|m| is_error(m) || !is_foreign(m, &own)));
    if !found.iter().any(is_error) {
        for name in arguments.texts("--model")? {
            add(&mut found, whole(&project, name).into_iter());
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
            count(paths.len(), "file"),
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
    let model = match project.model(Some(name), &[]) {
        Ok(model) => model,
        Err(error) => return error.messages().to_vec(),
    };
    let compiled = model.compile(&CompileOptions::default());
    compiled.and_then(|compiled| compiled.check()).unwrap_or_else(|error| {
        model.warnings().into_iter().chain(error.messages().iter().cloned()).collect()
    })
}
