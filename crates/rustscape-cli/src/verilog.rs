//! Programs in Verilog-A.

use std::path::Path;

use rustscape::verilog::{Modules, Program, Project};

use crate::arguments::Arguments;
use crate::{Outcome, files, refuse};

/// A program with the include directories of a command.
pub fn project(arguments: &Arguments, path: &Path) -> Outcome<Project> {
    for name in ["--verilog", "--discipline"] {
        if arguments.raw(name).is_some() {
            return refuse(format!(
                "`{name}` is for models in Scape; give their file or directory instead of `{}`",
                path.display()
            ));
        }
    }
    with_libraries(arguments, Project::new().file(path))
}

/// The modules that the models of a command use, if there are any.
pub fn modules(arguments: &Arguments) -> Outcome<Option<Modules>> {
    let mut project = Project::new();
    let files = arguments.texts("--verilog")?;
    for file in &files {
        let Some(path) = files::verilog(file.as_ref()) else {
            return refuse(format!("`--verilog` needs a file that ends in `.va`, not `{file}`"));
        };
        project = project.file(path?);
    }
    let mut modules = Modules::new(with_libraries(arguments, project)?);
    for text in arguments.texts("--discipline")? {
        match text.split_once('=').map(|(name, domain)| (name.trim(), domain.trim())) {
            Some((name, domain)) if !name.is_empty() && !domain.is_empty() => {
                modules = modules.discipline(name, domain);
            }
            _ => return refuse(format!("`--discipline` needs NAME=DOMAIN, not `{text}`")),
        }
    }
    if files.is_empty() && !arguments.texts("--discipline")?.is_empty() {
        return refuse("`--discipline` has a meaning only with `--verilog`");
    }
    Ok((!files.is_empty()).then_some(modules))
}

fn with_libraries(arguments: &Arguments, mut project: Project) -> Outcome<Project> {
    for library in arguments.texts("--library")? {
        project = project.include_directory(files::root(library)?);
    }
    Ok(project)
}

/// The module to simulate if none is named: the only one, or the one with the
/// name of the file.
pub fn only_module(program: &Program, path: &Path) -> Outcome<String> {
    let modules = program.modules();
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    match modules.as_slice() {
        [name] => Ok((*name).to_owned()),
        // The messages of the program say what is wrong with it.
        [] => Ok(name.into_owned()),
        names if names.contains(&&*name) => Ok(name.into_owned()),
        names => refuse(format!(
            "`{}` has several modules; name one of them:\n  {}",
            path.display(),
            names.join("\n  ")
        )),
    }
}
