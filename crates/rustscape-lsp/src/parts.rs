//! Parts that no text in the project defines: robots, simulation units and
//! compiled compact models.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape::fmi::import::{Imported, UnitOptions};
use rustscape::language::model::Workspace;
use rustscape::multibody::{Import, Mechanisms, Robot};
use rustscape::osdi::Devices;
use rustscape::session::Project;
use rustscape::{Diagnostic, Guest};

use crate::project::Settings;

/// Where the texts are that describe units in Scape. They are no files, so an
/// editor cannot change them.
const UNITS: &str = "units/";

/// A simulation unit, and the name of its component if that is not the name of
/// the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    /// The file.
    pub path: PathBuf,
    /// The other name.
    pub name: Option<String>,
}

impl Unit {
    /// Reads `NAME=FILE` or `FILE`, as on the command line. The name of a
    /// directory can contain `=`.
    #[must_use]
    pub fn read(text: &str, base: &Path) -> Self {
        let is_name = |name: &str| !name.contains(['/', '\\', '.']);
        match text.split_once('=').filter(|(name, _)| is_name(name)) {
            Some((name, path)) => {
                Self { path: base.join(path), name: Some(name.trim().to_owned()) }
            }
            None => Self { path: base.join(text), name: None },
        }
    }
}

/// Whether a text describes a unit.
#[must_use]
pub fn is_unit(path: &str) -> bool {
    path.starts_with(UNITS)
}

/// The parts that were read, with what is wrong with their files.
#[derive(Debug, Default)]
pub struct Parts {
    /// The robots and compiled models.
    pub guests: Vec<Arc<dyn Guest>>,
    /// Messages, each with the file that was read.
    pub problems: Vec<(PathBuf, Diagnostic)>,
}

impl Parts {
    /// Reads the files of robots and units and adds the units to a project. No
    /// code in a unit runs. Compiled models were loaded before, because
    /// somebody named them when the server started.
    #[must_use]
    pub fn new(settings: &Settings, compiled: &Devices, files: &mut Workspace) -> Self {
        let Settings { robots, units, meshes, .. } = settings;
        let mut parts = Self::default();
        let mut mechanisms = Mechanisms::new();
        let import = Import { meshes: meshes.clone(), ..Import::default() };
        for path in robots {
            match Robot::open(path, &import) {
                Ok(robot) => {
                    // Without a folder, it is no surprise that meshes are left out.
                    if meshes.is_some() {
                        parts.add(path, robot.mechanism.warnings().iter().cloned());
                    }
                    mechanisms = mechanisms.with(robot.mechanism);
                }
                Err(problems) => parts.add(path, problems),
            }
        }
        if !robots.is_empty() {
            parts.guests.push(Arc::new(mechanisms));
        }
        if !compiled.is_empty() {
            parts.guests.push(Arc::new(compiled.clone()));
        }
        let mut names: Vec<String> = Vec::new();
        for Unit { path, name } in units {
            let unit = match Imported::open(path, name.as_deref(), UnitOptions::default()) {
                Ok(unit) => unit,
                Err(problem) => {
                    parts.add(path, [problem]);
                    continue;
                }
            };
            parts.add(path, unit.notes().iter().cloned());
            if names.iter().any(|name| name == unit.name()) {
                let text = format!("there are two units with the name `{}`", unit.name());
                let help = "give one another name, with `NAME=FILE`";
                parts.add(path, [Diagnostic::error("duplicate-name", text).help(help)]);
                continue;
            }
            names.push(unit.name().to_owned());
            let text = format!("{UNITS}{}.scape", unit.name());
            files.add_external(unit.name(), text, unit.source(), unit.functions().to_vec());
        }
        parts
    }

    fn add(&mut self, path: &Path, problems: impl IntoIterator<Item = Diagnostic>) {
        self.problems.extend(problems.into_iter().map(|problem| (path.to_owned(), problem)));
    }
}

/// Loads libraries of compiled models. **Their code runs with the rights of this
/// program**, so the names must come from the user and never from a project.
///
/// A name that is not complete could mean a file in whatever directory is open,
/// so it is refused. Returns what is wrong with the libraries that are left out.
#[must_use]
pub fn load(paths: &[PathBuf]) -> (Devices, Vec<String>) {
    let mut project = Project::new();
    let mut problems = Vec::new();
    for path in paths {
        if !path.is_absolute() {
            problems.push(format!(
                "the compiled models in `{}` are not loaded: give the complete path of the file, \
                 so that no project can put its own in this place",
                path.display()
            ));
        } else if let Err(error) = project.add_compiled_models(path) {
            problems.push(error.to_string());
        }
    }
    (Devices::new(project.compiled_models().to_vec()), problems)
}
