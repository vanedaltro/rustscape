//! Loading models.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::compiled::{Channel, CompiledModel};
use super::{CompileOptions, Error, Outcome};
use crate::fmi::import::{Imported, UnitOptions, Units};
use crate::language::model::Project as Files;
use crate::language::syntax::Profile;
use crate::{Diagnostic, Origin};

/// Model files that belong together.
///
/// A file defines the name that its path gives it: in the directory `models`,
/// the file `pumps/gear.scape` defines `pumps.gear`. Names under `foundation`
/// belong to the built-in library. Files are read when they are first needed,
/// and only once.
#[derive(Debug, Default)]
pub struct Project {
    /// Files and directories whose components are meant to be used.
    paths: Vec<PathBuf>,
    libraries: Vec<PathBuf>,
    texts: Vec<(String, String)>,
    units: Vec<Arc<Imported>>,
    files: OnceLock<Arc<Files>>,
}

/// Checks that something exists and can contain models.
fn check_path(path: &Path) -> Outcome<()> {
    let shown = path.display();
    let text = match std::fs::metadata(path) {
        Err(problem) => format!("cannot open `{shown}`: {problem}"),
        Ok(about) if !about.is_dir() && Profile::of_file(path).is_none() => {
            format!("`{shown}` is not a model file; they end in `.scape` or `.ssc`")
        }
        Ok(_) => return Ok(()),
    };
    Err(Diagnostic::error("unreadable", text).into())
}

impl Project {
    /// A project with only the built-in library.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// A project with a model file or a directory.
    ///
    /// # Errors
    ///
    /// Fails if it does not exist or is another kind of file.
    pub fn open(path: impl Into<PathBuf>) -> Outcome<Self> {
        let mut project = Self::new();
        project.add_path(path)?;
        Ok(project)
    }

    /// A project with one text, as if it stood in a file with this path below
    /// the root, such as `pumps/gear.scape`.
    #[must_use]
    pub fn from_text(path: &str, text: &str) -> Self {
        let mut project = Self::new();
        project.add_text(path, text);
        project
    }

    /// Adds a model file or a directory. A simulation unit, whose name ends in
    /// `.fmu`, is added as by [`add_unit`](Self::add_unit) without options.
    ///
    /// # Errors
    ///
    /// Fails if it does not exist or is another kind of file.
    pub fn add_path(&mut self, path: impl Into<PathBuf>) -> Outcome<()> {
        let path = path.into();
        if path.extension().is_some_and(|own| own.eq_ignore_ascii_case("fmu")) {
            return self.add_unit(path, None, UnitOptions::default()).map(|_| ());
        }
        check_path(&path)?;
        self.paths.push(path);
        self.files = OnceLock::new();
        Ok(())
    }

    /// Adds a file or directory with definitions that the models use.
    ///
    /// # Errors
    ///
    /// Fails if it does not exist or is another kind of file.
    pub fn add_library(&mut self, path: impl Into<PathBuf>) -> Outcome<()> {
        let path = path.into();
        check_path(&path)?;
        self.libraries.push(path);
        self.files = OnceLock::new();
        Ok(())
    }

    /// Adds a text as if it stood in a file with this path below the root.
    pub fn add_text(&mut self, path: impl Into<String>, text: impl Into<String>) {
        self.texts.push((path.into(), text.into()));
        self.files = OnceLock::new();
    }

    /// Adds a simulation unit of FMI 2.0 or 3.0 as a component, which gets the
    /// given name or that of the file. It can be used alone or as a part of
    /// others. Its variables become inputs, outputs and parameters.
    ///
    /// The file is read now, but nothing of it runs. Each run then loads the
    /// library in it, which is code of others with all rights of this program.
    /// `docs/fmi.md` describes how a unit and the solver work together.
    ///
    /// # Errors
    ///
    /// Fails if the unit cannot be read or used, or another one has this name.
    pub fn add_unit(
        &mut self,
        path: impl AsRef<Path>,
        name: Option<&str>,
        options: UnitOptions,
    ) -> Outcome<Arc<Imported>> {
        let unit = Arc::new(Imported::open(path.as_ref(), name, options)?);
        if self.units.iter().any(|own| own.name() == unit.name()) {
            let text = format!("there are two units with the name `{}`", unit.name());
            return Err(Diagnostic::error("duplicate-name", text)
                .help("give one another name")
                .into());
        }
        self.units.push(Arc::clone(&unit));
        self.files = OnceLock::new();
        Ok(unit)
    }

    /// The simulation units, in the order in which they were added.
    #[must_use]
    pub fn units(&self) -> &[Arc<Imported>] {
        &self.units
    }

    fn read(&self, libraries: &[PathBuf]) -> Files {
        let files = self.paths.iter().chain(libraries).fold(Files::new(), Files::root);
        let files = self.texts.iter().fold(files, |files, (path, text)| files.source(path, text));
        self.units.iter().fold(files, |files, unit| {
            // The place in messages.
            let path = format!("{} as {}", unit.path().display(), unit.name());
            files.external(unit.name(), path, unit.source(), unit.functions().to_vec())
        })
    }

    /// The files as the language front end sees them.
    #[must_use]
    pub fn files(&self) -> &Files {
        self.shared()
    }

    fn shared(&self) -> &Arc<Files> {
        self.files.get_or_init(|| Arc::new(self.read(&self.libraries)))
    }

    /// The names of all components that can be built, in alphabetical order,
    /// without those of libraries.
    #[must_use]
    pub fn components(&self) -> Vec<String> {
        if self.libraries.is_empty() {
            return self.files().components();
        }
        self.read(&[]).components()
    }

    /// Looks for mistakes in all files without building a complete model.
    /// Returns errors, warnings and notes in the order of files and lines.
    #[must_use]
    pub fn check(&self) -> Vec<Diagnostic> {
        let notes = self.units.iter().flat_map(|unit| unit.notes().iter().cloned());
        notes.chain(self.files().check()).collect()
    }

    /// Builds a component with everything it contains.
    ///
    /// Without a name, it is the only component. `overrides` changes
    /// parameters and start values as `--set` does on the command line: each
    /// has a name such as `R` or `gear.motor.R` and a value such as `4.7 kOhm`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such component, it has mistakes, or a value does not
    /// fit.
    pub fn model(&self, component: Option<&str>, overrides: &[(&str, &str)]) -> Outcome<Model> {
        let name = match component {
            Some(name) => name.to_owned(),
            None => self.only_component()?,
        };
        let given = overrides.iter().map(|(name, value)| ((*name).into(), (*value).into()));
        let files = Some(Arc::clone(self.shared()));
        let mut source = Source { files, given: given.collect(), units: Units::default() };
        match self.files().model(&name, overrides) {
            Ok(mut model) => {
                source.units = Units::find(&mut model, &self.units);
                for (unit, _) in source.units.members() {
                    let new = unit.notes().iter().filter(|note| !model.warnings.contains(note));
                    let new: Vec<Diagnostic> = new.cloned().collect();
                    model.warnings.extend(new);
                }
                Ok(Model { model: Arc::new(model), source: Arc::new(source) })
            }
            Err(errors) => Err(source.explain(errors)),
        }
    }

    /// The component that is meant if none is named.
    ///
    /// # Errors
    ///
    /// Fails if there is none or there are several.
    pub fn only_component(&self) -> Outcome<String> {
        if let ([path], []) = (&self.paths[..], &self.texts[..])
            && !path.is_dir()
        {
            // Even if it cannot be built, the messages about it are what is needed.
            return Ok(path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        }
        let places: Vec<String> =
            self.paths.iter().map(|path| path.display().to_string()).collect();
        let place = match places.as_slice() {
            [] => "this project".to_owned(),
            _ => format!("`{}`", places.join("`, `")),
        };
        let mut names = self.components();
        let is_unit = |name: &String| self.units.iter().any(|unit| unit.name() == name);
        if !names.iter().all(is_unit) {
            // They are meant to be parts of the others.
            names.retain(|name| !is_unit(name));
        }
        let text = match names.len() {
            1 => return Ok(names.remove(0)),
            0 => format!("there is no component in {place}"),
            _ => format!(
                "{place} has several components; name one of them:\n  {}",
                names.join("\n  ")
            ),
        };
        Err(Diagnostic::error("unknown-name", text).into())
    }
}

/// Where a model came from, for messages about it.
#[derive(Debug, Default)]
pub(super) struct Source {
    files: Option<Arc<Files>>,
    /// Names and texts of overrides.
    given: Vec<(String, String)>,
    /// The simulation units in the model.
    units: Units,
}

impl Source {
    pub fn units(&self) -> &Units {
        &self.units
    }

    /// Adds the source line to a message, if it is known.
    pub fn with_line(&self, message: Diagnostic) -> Diagnostic {
        let mut message = match &self.files {
            Some(files) => files.with_line(message),
            None => message,
        };
        if let (None, Some((Origin::Source { file, .. }, _))) =
            (&message.excerpt, message.labels.first())
        {
            // The place may be an override instead of a file.
            let is_place = |name: &str| **file == *format!("override of `{name}`");
            let value = self.given.iter().find(|(name, _)| is_place(name));
            message.excerpt = value.map(|(_, value)| value.as_str().into());
        }
        message
    }

    pub fn explain(&self, errors: impl Into<Error>) -> Error {
        errors.into().explained(|message| self.with_line(message))
    }
}

/// A model: the equations of a component with everything it contains.
///
/// It comes from a [`Project`], or from one that was built in Rust:
/// `Model::from(library.flatten(component)?)`.
#[derive(Debug, Clone)]
pub struct Model {
    model: Arc<crate::Model>,
    source: Arc<Source>,
}

impl From<crate::Model> for Model {
    fn from(model: crate::Model) -> Self {
        Self { model: Arc::new(model), source: Arc::default() }
    }
}

impl Model {
    /// The name of the component.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.model.name
    }

    /// What is probably wrong but does not prevent using the model.
    #[must_use]
    pub fn warnings(&self) -> Vec<Diagnostic> {
        self.model.warnings.iter().map(|own| self.source.with_line(own.clone())).collect()
    }

    /// All parameters with their declared units. Those that do not decide the
    /// shape of the model can be made adjustable.
    #[must_use]
    pub fn parameters(&self) -> Vec<Channel> {
        let own = self.model.parameters.iter();
        own.map(|own| Channel::new(&own.name, &own.unit)).collect()
    }

    /// The names of the declared outputs of the component, in alphabetical order.
    /// A model that was built in Rust declares none.
    #[must_use]
    pub fn outputs(&self) -> Vec<String> {
        let Some(files) = &self.source.files else { return Vec::new() };
        let given = self.source.given.iter();
        let given: Vec<(&str, &str)> = given.map(|(name, value)| (&**name, &**value)).collect();
        files.outputs(self.name(), &given)
    }

    /// The equations.
    #[must_use]
    pub fn equations(&self) -> &crate::Model {
        &self.model
    }

    pub(super) fn source(&self) -> &Source {
        &self.source
    }

    /// Prepares the model for running.
    ///
    /// Whether the equations can be solved is known only when a run starts,
    /// because it can depend on the mode that the model is in.
    ///
    /// # Errors
    ///
    /// Fails if an option names something that does not exist or cannot change.
    pub fn compile(&self, options: &CompileOptions) -> Outcome<CompiledModel> {
        let compiled = crate::compiler::compile(&self.model, &options.for_compiler());
        let compiled = compiled.map_err(|errors| self.source.explain(errors))?;
        Ok(CompiledModel::new(compiled, Arc::clone(&self.source)))
    }
}
