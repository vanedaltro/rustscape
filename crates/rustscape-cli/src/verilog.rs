//! Programs in Verilog-A.

use std::path::Path;

use rustscape::verilog::{Program, Project};

use crate::arguments::Arguments;
use crate::{Outcome, files, refuse};

/// A program with the include directories of a command.
pub fn project(arguments: &Arguments, path: &Path) -> Outcome<Project> {
    let mut project = Project::new().file(path);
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
