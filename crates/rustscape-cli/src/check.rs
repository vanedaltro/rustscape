//! `rustscape check`: looks for mistakes without simulating.

use std::collections::BTreeSet;
use std::path::PathBuf;

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::solver::{Settings, Simulator, Start};
use rustscape::verilog::Conditions;
use rustscape::{Diagnostic, Model, Origin};
use serde_json::json;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, is_error, machine_readable, print, readable};
use crate::{Outcome, Verdict, files, refuse, verilog};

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
    ],
    notes: "\
Each PATH is a model file or a directory with model files, which are checked
together. Without a path, it is the current directory. A directory is the root
of the names: `models/pumps/gear.scape` defines `pumps.gear` in `models`. A
Verilog-A file, which ends in `.va`, is checked for itself; one that belongs to
the models is given with `--verilog`.

What is found goes to standard output. Only errors lead to exit code 1.
docs/command-line.md describes the JSON, docs/language/diagnostics.md the codes.

examples:
  rustscape check models
  rustscape check bench.scape --format json
",
    work,
};

/// Also an option of `run`.
pub const LIBRARY: Flag = Flag::list(
    "--library",
    "DIRECTORY",
    "a directory with further definitions that the models use; can be given\n\
     several times",
);

/// Also an option of `run`.
pub const VERILOG: Flag = Flag::list(
    "--verilog",
    "FILE",
    "a file in Verilog-A whose modules the models use as components, and which can\n\
     use theirs; can be given several times",
);

/// Also an option of `run`.
pub const DISCIPLINE: Flag = Flag::list(
    "--discipline",
    "NAME=DOMAIN",
    "the domain for nets of a discipline in the files of `--verilog`, as in\n\
     `hydraulic=pumps.fluid`; the usual disciplines have one",
);

/// A project with the paths and libraries of a command.
pub fn project(arguments: &Arguments, roots: &[PathBuf]) -> Outcome<Project> {
    let mut project = roots.iter().fold(Project::new(), Project::root);
    for library in arguments.texts("--library")? {
        let library = files::root(library)?;
        project = project.root(library);
    }
    Ok(match verilog::modules(arguments)? {
        Some(modules) => project.foreign(modules),
        None => project,
    })
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => {
            return refuse(format!("`--format` is `text` or `json`, not `{other}`"));
        }
    };
    let (mut programs, mut others) = (Vec::new(), Vec::new());
    for path in &arguments.free {
        match files::verilog(path) {
            Some(path) => programs.push(path?),
            None => others.push(path.clone()),
        }
    }
    let scape = programs.is_empty() || !others.is_empty();
    let roots = if scape { files::roots(&others)? } else { Vec::new() };
    let paths = if scape { files::collect(&roots)? } else { Vec::new() };
    let project = project(arguments, &roots)?;
    let mut own: BTreeSet<String> = paths.iter().map(|path| path.display().to_string()).collect();
    own.extend(arguments.texts("--verilog")?.into_iter().map(str::to_owned));
    let mut found = Vec::new();
    // Hints about a library are for its authors.
    add(&mut found, project.check().into_iter().filter(|m| is_error(m) || !is_foreign(m, &own)));
    let mut names = arguments.texts("--model")?;
    for path in &programs {
        let program = verilog::project(arguments, path)?.parse();
        add(&mut found, program.check().into_iter());
        let modules = program.modules();
        for name in names.extract_if(.., |name| modules.contains(name)) {
            if !found.iter().any(is_error) {
                let model = program.model(name, &[], &Conditions::default());
                let messages = whole(model, &Start::Steady);
                add(&mut found, messages.into_iter().map(|message| program.with_line(message)));
            }
        }
    }
    if !found.iter().any(is_error) {
        for name in names {
            let messages = whole(project.model(name, &[]), &Start::Targets);
            add(&mut found, messages.into_iter().map(|message| project.with_line(message)));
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
            count(paths.len() + programs.len() + arguments.texts("--verilog")?.len(), "file"),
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
fn whole(model: Result<Model, Vec<Diagnostic>>, first: &Start) -> Vec<Diagnostic> {
    let model = match model {
        Ok(model) => model,
        Err(errors) => return errors,
    };
    let start = || {
        let compiled = compile(&model, &Options::default())?;
        let mut run = Simulator::new(compiled.into(), Settings::default())?;
        run.start(first)?;
        Ok(run.warnings().to_vec())
    };
    start().unwrap_or_else(|mut errors: Vec<Diagnostic>| {
        errors.splice(0..0, model.warnings.iter().cloned());
        errors
    })
}
