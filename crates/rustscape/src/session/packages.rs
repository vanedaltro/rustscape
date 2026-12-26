//! Packages of models that a project uses, and pages about them.

use std::path::{Path, PathBuf};

use super::{Outcome, Project};
use crate::Diagnostic;
use crate::documentation::{Diagram, Package as Described, Pages};
use crate::packages::{Install, MANIFEST, Package, Project as Packages, Report};

/// The nearest directory with a package manifest around a file or directory.
#[must_use]
pub fn find_package(path: impl AsRef<Path>) -> Option<PathBuf> {
    Packages::find(path.as_ref())
}

/// Chooses versions of the packages that the package in a directory needs,
/// fetches what is missing, and writes the choices to its lock file.
///
/// Nothing in a package is run or loaded; [`Package::native`] names files with
/// native code. The network is used only if [`Install::network`] allows it.
///
/// ```no_run
/// use rustscape::session::{Install, Project, install_packages};
///
/// let report = install_packages("bench", &Install { network: true, ..Install::default() })?;
/// for package in &report.packages {
///     println!("{} {}", package.name, package.version);
/// }
/// // The models of the package itself and those of everything that it needs.
/// let project = Project::open_package("bench")?;
/// # Ok::<(), rustscape::session::Error>(())
/// ```
///
/// # Errors
///
/// Fails if the directory has no manifest, no versions suit all packages, a
/// source cannot be read, the network is needed but not allowed, or the content
/// of a package is not what it was.
pub fn install_packages(directory: impl Into<PathBuf>, options: &Install) -> Outcome<Report> {
    Ok(Packages::open(directory)?.install(options)?)
}

/// The installed packages that the package in a directory needs, after a
/// comparison of their content with the lock file. This never uses the network.
///
/// # Errors
///
/// Fails if the directory has no manifest, or a package is missing or not what
/// it was.
pub fn installed_packages(directory: impl Into<PathBuf>) -> Outcome<Vec<Package>> {
    Ok(Packages::open(directory)?.packages()?)
}

/// Writes reference pages for the package in a directory: a page for each area
/// with the ports, parameters, units and equations of its public components,
/// with diagrams, examples and guides. Links are checked and examples are run;
/// [`Pages::messages`] has what is wrong with them. Nothing is written to files.
///
/// # Errors
///
/// Fails if the packages that it needs are not installed, or its models have
/// mistakes.
pub fn package_pages(directory: impl Into<PathBuf>) -> Outcome<Pages> {
    let own = Packages::open(directory)?;
    let packages = own.packages()?;
    let manifest = own.manifest();
    let described = Described {
        name: manifest.name.clone(),
        version: manifest.version.to_string(),
        description: manifest.description.clone(),
        license: manifest.license.clone(),
        models: own.models(),
        examples: Some(own.root().join(&manifest.examples)),
        guides: Some(own.root().join(&manifest.guides)),
        libraries: packages.iter().map(|package| package.models.clone()).collect(),
        needs: packages.iter().map(|own| format!("{} {}", own.name, own.version)).collect(),
        mechanics: Some(std::sync::Arc::new(crate::step::Vocabulary::default())),
    };
    Ok(described.pages()?)
}

impl Project {
    /// A project with the models of a package and of all packages that it needs,
    /// which must be [installed](install_packages).
    ///
    /// # Errors
    ///
    /// Fails if the directory has no manifest, or a package is missing or not
    /// what it was.
    pub fn open_package(directory: impl Into<PathBuf>) -> Outcome<Self> {
        let own = Packages::open(directory)?;
        let mut project = Self::open(own.models())?;
        for package in own.packages()? {
            project.add_library(package.models)?;
        }
        Ok(project)
    }

    /// Adds what a path can use because it lies in a package: the models of all
    /// packages that this one needs and, for a path outside of its models such
    /// as an example, those of the package itself. Returns whether there is such
    /// a package.
    ///
    /// # Errors
    ///
    /// Fails if a package is missing or not what it was.
    pub fn add_packages_around(&mut self, path: impl AsRef<Path>) -> Outcome<bool> {
        let path = path.as_ref();
        let Some(root) = Packages::find(path) else { return Ok(false) };
        let own = Packages::open(root)?;
        let models = own.models();
        let whole = |path: &Path| path.canonicalize().ok();
        let inside = whole(path)
            .zip(whole(&models))
            .is_some_and(|(path, models)| path.starts_with(&models) || models.starts_with(&path));
        if !inside && models.is_dir() {
            self.add_library(models)?;
        }
        for package in own.packages()? {
            self.add_library(package.models)?;
        }
        Ok(true)
    }

    /// Draws the parts and connections of a component. Without a name, it is the
    /// only component. `overrides` is as for [`model`](Self::model). Parts that
    /// consist of others are closed boxes, unless `levels` is more than one.
    ///
    /// ```
    /// use rustscape::session::Project;
    ///
    /// let text = "
    /// component follower
    ///   components
    ///     level = foundation.signal.sources.constant;
    ///     filter = foundation.signal.continuous.first_order;
    ///   end
    ///   connections
    ///     connect(level.y, filter.u);
    ///   end
    /// end";
    /// let project = Project::from_text("follower.scape", text);
    /// let diagram = project.diagram(None, &[], 1)?;
    /// assert_eq!((diagram.blocks.len(), diagram.wires.len()), (2, 1));
    /// assert!(diagram.svg().starts_with("<svg"));
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if there is no such component, it has mistakes, or it is in
    /// Verilog-A.
    pub fn diagram(
        &self,
        component: Option<&str>,
        overrides: &[(&str, &str)],
        levels: usize,
    ) -> Outcome<Diagram> {
        if self.is_program() {
            let text = "diagrams are for components in Scape, not for programs in Verilog-A";
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        let name = match component {
            Some(name) => name.to_owned(),
            None => self.only_component()?,
        };
        let files = self.files();
        Diagram::new(files, &name, overrides, levels).map_err(|errors| {
            errors.into_iter().map(|error| files.with_line(error)).collect::<Vec<_>>().into()
        })
    }
}

/// Whether a directory is a package itself.
#[must_use]
pub fn is_package(directory: impl AsRef<Path>) -> bool {
    directory.as_ref().join(MANIFEST).is_file()
}
