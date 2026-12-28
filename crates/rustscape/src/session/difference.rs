//! Differences between two versions of a model.

use std::path::Path;

use super::{Error, Netlist, Outcome, Project};
use crate::Diagnostic;
use crate::diagram::{Comparison, Sheet};
use crate::language::syntax::{Profile, decode};
use crate::packages::{MANIFEST, Project as Packages, read_revision};

/// Whether a file can belong to the models of a directory, as when the directory
/// itself is opened.
fn is_model(path: &str) -> bool {
    let hidden = path.split('/').any(|name| name.starts_with('.'));
    !hidden && (Profile::of_file(path).is_some() || Netlist::is_netlist(path))
}

impl Project {
    /// Adds the model files at a path as they are in a commit of the Git
    /// repository around it. `revision` is a name that Git knows, such as `HEAD~1`,
    /// `main` or a tag. The result is the full name of the commit.
    ///
    /// The files, the index and the branches of the repository stay as they are.
    /// If the path lies in a package, the models of the package come from the same
    /// commit, and those of other packages are the installed ones. If the commit
    /// has nothing at this path, nothing is added.
    ///
    /// ```no_run
    /// use rustscape::session::Project;
    ///
    /// let (mut old, new) = (Project::new(), Project::open("bench.scape")?);
    /// old.add_revision("bench.scape", "HEAD")?;
    /// print!("{}", old.difference(&new, Some("bench"))?.to_text());
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the path is in no repository, the repository does not know the
    /// revision, or a file is not text.
    pub fn add_revision(&mut self, path: impl AsRef<Path>, revision: &str) -> Outcome<String> {
        let mut path = path.as_ref().to_owned();
        let package = Packages::find(&path).map(Packages::open).transpose()?;
        if let Some(own) = &package {
            if path.join(MANIFEST).is_file() {
                path = own.models();
            }
            let whole = |path: &Path| path.canonicalize().ok();
            let models = own.models();
            let inside = whole(&path).zip(whole(&models)).is_some_and(|(path, models)| {
                path.starts_with(&models) || models.starts_with(&path)
            });
            if !inside && models.is_dir() {
                self.add_files(&models, revision)?;
            }
            for other in own.packages()? {
                self.add_library(other.models)?;
            }
        }
        self.add_files(&path, revision)
    }

    fn add_files(&mut self, path: &Path, revision: &str) -> Outcome<String> {
        let found = read_revision(path, revision, is_model)?;
        for (name, bytes) in &found.files {
            let text = decode(name, bytes)?;
            self.add_text(name, text);
        }
        Ok(found.commit)
    }

    /// Compares a component with the one in a newer version of the project.
    /// Without a name, it is the only component of each. If only one version has
    /// a component with this name, everything in it is new or removed.
    ///
    /// Parts and connections are compared by their names, and everything else by
    /// what it says, so spaces, comments and the order of declarations make no
    /// difference. [`Comparison::adaptive_svg`] draws the result.
    ///
    /// ```
    /// use rustscape::session::Project;
    ///
    /// let text = "
    /// component lamp
    ///   components
    ///     wire = foundation.electrical.elements.resistor(R = {10, 'Ohm'}); % The filament
    ///   end
    /// end";
    /// let old = Project::from_text("lamp.scape", text);
    /// let new = Project::from_text("lamp.scape", &text.replace("10", "20"));
    /// let found = old.difference(&new, None)?;
    /// assert_eq!(found.parts[0].name, "wire");
    /// assert_eq!(found.parts[0].values[0].new.as_deref(), Some("{20, 'Ohm'}"));
    ///
    /// let formatted = Project::from_text("lamp.scape", &text.replace(" = ", "="));
    /// assert!(old.difference(&formatted, None)?.is_same());
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if no version has the component, or if one that has it cannot be drawn
    /// because of mistakes or since it is not written in Scape.
    pub fn difference(&self, newer: &Self, component: Option<&str>) -> Outcome<Comparison> {
        let sheet = |project: &Self, version: &str| {
            let named = component.map_or_else(|| project.only_component(), |name| Ok(name.into()));
            project.sheet(&named?).map_err(|error| blamed(error, version))
        };
        let has = |project: &Self| component.is_none_or(|name| project.has(name));
        // If both lack it, the message is about the new version.
        let old = if has(self) { Some(sheet(self, "old")?) } else { None };
        let new = if has(newer) || old.is_none() { Some(sheet(newer, "new")?) } else { None };
        Ok(Comparison::new(old.as_ref(), new.as_ref())?)
    }

    fn has(&self, name: &str) -> bool {
        self.is_program() || self.files().listings().any(|own| own.name == name && !own.builtin)
    }

    fn sheet(&self, name: &str) -> Outcome<Sheet> {
        if self.is_program() {
            let text = "only components in Scape are compared, not programs in Verilog";
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        let files = self.shared();
        Sheet::new(files, name).map_err(|errors| {
            let errors = errors.into_iter().map(|error| files.with_line(error));
            errors.collect::<Vec<_>>().into()
        })
    }
}

/// Says in which version a mistake is.
fn blamed(error: Error, version: &str) -> Error {
    error.explained(|mut message| {
        message.message = format!("in the {version} version, {}", message.message);
        message
    })
}
