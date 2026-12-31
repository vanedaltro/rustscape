//! Loading models.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::compiled::{Channel, CompiledModel};
use super::faults::{CHOSEN, blame};
use super::foreign::{Foreign, HERE, foreign};
use super::netlist::Netlist;
use super::outside::{Outside, is_library, not_loaded};
use super::parts::{Circuits, Netlists};
use super::{CompileOptions, Error, Outcome};
use crate::diagram::Diagram;
use crate::fmi::import::{Imported, UnitOptions};
use crate::language::model::{ChosenFault, Project as Files};
use crate::language::syntax::Profile;
use crate::multibody::{Import, Mechanism, Mechanisms, Robot};
use crate::osdi::{Devices, Library};
use crate::solver::Start;
use crate::spice::{self, Dialect};
use crate::step::Vocabulary;
use crate::verilog;
use crate::{Diagnostic, Origin};

/// Model files that belong together.
///
/// A file defines the name that its path gives it: in the directory `models`,
/// the file `pumps/gear.scape` defines `pumps.gear`. Names under `foundation`
/// belong to the built-in library. Files are read when they are first needed,
/// and only once.
///
/// A file in Verilog-A, which ends in `.va`, is a project of its own. Its modules
/// are the components, and [`add_library`](Self::add_library) names directories
/// for included files. Modules that components in Scape use are added with
/// [`add_verilog`](Self::add_verilog) instead.
///
/// A netlist in the language of SPICE is a namespace with its subcircuits: the
/// `.subckt lowpass` in `filters/active.cir` is the component
/// `filters.active.lowpass`. Its pins are electrical nodes, and its parameters
/// have no unit. It can include files next to it and in the directories of the
/// project.
#[derive(Debug, Clone, Default)]
pub struct Project {
    /// Files and directories whose components are meant to be used.
    paths: Vec<PathBuf>,
    libraries: Vec<PathBuf>,
    texts: Vec<(String, String)>,
    /// Texts that count more than the files on the disk with these paths.
    changed: Vec<(PathBuf, String)>,
    /// Files in Verilog-A whose modules the components use.
    modules: Vec<PathBuf>,
    /// Disciplines with their domains.
    disciplines: Vec<(String, String)>,
    units: Vec<Arc<Imported>>,
    /// Compiled models from the libraries that were named.
    devices: Devices,
    /// What the simulator says about itself, to them and in Verilog-A.
    simulator: Vec<(String, f64)>,
    dialect: Dialect,
    /// Mechanisms that the components use.
    mechanisms: Vec<Mechanism>,
    /// What texts of mechanisms may say, with the STEP files that they name.
    words: Arc<Vocabulary>,
    /// Functions of the program that equations can call.
    functions: Vec<Function>,
    /// Libraries of compiled models that were found but not named.
    unnamed: OnceLock<Vec<Diagnostic>>,
    files: OnceLock<Arc<Files>>,
    program: OnceLock<Arc<verilog::Program>>,
}

/// A function of the program.
#[derive(Debug, Clone)]
struct Function {
    name: String,
    /// The units of the arguments.
    arguments: Vec<String>,
    result: String,
}

impl Function {
    fn declare(&self, files: Files) -> Result<Files, Diagnostic> {
        let units: Vec<&str> = self.arguments.iter().map(String::as_str).collect();
        files.supplied(&self.name, &units, &self.result)
    }
}

/// Opening a program checks that this build can read it.
fn is_verilog(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "va") || is_digital(path) || is_mixed(path)
}

fn is_mixed(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "vams")
}

fn is_digital(path: &Path) -> bool {
    path.extension().is_some_and(|ending| ending == "v")
}

fn unreadable(text: String) -> Error {
    Diagnostic::error("unreadable", text).into()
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
    Err(unreadable(text))
}

/// Checks that a file in Verilog-A can be read.
fn open_verilog(path: &Path) -> Outcome<()> {
    match std::fs::File::open(path) {
        Ok(_) => Ok(()),
        Err(problem) => Err(unreadable(format!("cannot open `{}`: {problem}", path.display()))),
    }
}

/// The path that a file has when somebody looks for it in `root`, which is a directory or
/// a file. There are many ways to one file, such as `tests/../models/tank.scape`.
fn below(root: &Path, path: &Path) -> Option<PathBuf> {
    if path.starts_with(root) {
        return Some(path.to_owned());
    }
    let whole = root.canonicalize().ok()?;
    // The file itself is perhaps not there yet.
    let own = path.parent()?.canonicalize().ok()?.join(path.file_name()?);
    let rest = own.strip_prefix(whole).ok()?;
    Some(if rest.as_os_str().is_empty() { root.to_owned() } else { root.join(rest) })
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

    /// Reads the STEP files and meshes that texts name with these words. So
    /// several projects share what was computed from the files, and texts can
    /// name files that only the program has; see
    /// [`Vocabulary::with_files`](crate::step::Vocabulary::with_files).
    pub fn use_words(&mut self, words: Arc<Vocabulary>) {
        self.words = words;
        self.forget();
    }

    /// Adds a model file or a directory. A simulation unit, whose name ends in
    /// `.fmu`, is added as by [`add_unit`](Self::add_unit) without options, and a
    /// library of compiled models, whose name ends in `.osdi`, as by
    /// [`add_compiled_models`](Self::add_compiled_models), which loads it.
    ///
    /// # Errors
    ///
    /// Fails if it does not exist or is another kind of file.
    pub fn add_path(&mut self, path: impl Into<PathBuf>) -> Outcome<()> {
        let path = path.into();
        if path.extension().is_some_and(|own| own.eq_ignore_ascii_case("fmu")) {
            return self.add_unit(path, None, UnitOptions::default()).map(|_| ());
        }
        if is_library(&path) {
            return self.add_compiled_models(path).map(|_| ());
        }
        let others = !(self.paths.is_empty()
            && self.texts.is_empty()
            && self.modules.is_empty()
            && self.units.is_empty()
            && self.devices.is_empty()
            && self.functions.is_empty());
        if is_verilog(&path) {
            foreign()?;
        }
        if self.is_program() || is_verilog(&path) && others {
            let text = "a program in Verilog is a project of its own";
            return Err(Diagnostic::error("invalid-request", text)
                .help("add it as Verilog-A to use its modules together with components")
                .into());
        }
        if is_verilog(&path) {
            open_verilog(&path)?;
        } else {
            check_path(&path)?;
        }
        self.paths.push(path);
        self.forget();
        Ok(())
    }

    /// Adds a file or directory with definitions that the models use.
    ///
    /// # Errors
    ///
    /// Fails if it does not exist or is another kind of file.
    pub fn add_library(&mut self, path: impl Into<PathBuf>) -> Outcome<()> {
        let path = path.into();
        if !(Netlist::is_netlist(&path) && path.is_file()) {
            check_path(&path)?;
        }
        self.libraries.push(path);
        self.forget();
        Ok(())
    }

    /// Adds a file in Verilog-A whose modules the components use, and which can
    /// use theirs. Libraries are also searched for the files that it includes.
    /// To a program in digital Verilog, it adds another file of this language.
    ///
    /// # Errors
    ///
    /// Fails if it cannot be opened or does not end in `.va`, or in `.v` for
    /// digital Verilog, or if the project itself is a program in Verilog-A.
    pub fn add_verilog(&mut self, path: impl Into<PathBuf>) -> Outcome<()> {
        foreign()?;
        let path = path.into();
        if self.is_digital() {
            if !is_digital(&path) {
                let shown = path.display();
                return Err(unreadable(format!(
                    "`{shown}` is not in digital Verilog; such files end in `.v`"
                )));
            }
            open_verilog(&path)?;
            self.modules.push(path);
            self.forget();
            return Ok(());
        }
        if self.is_program() {
            let text = "a program in Verilog-A is a project of its own";
            let help = "a program includes the files that it needs";
            return Err(Diagnostic::error("invalid-request", text).help(help).into());
        }
        if !is_verilog(&path) || is_digital(&path) || is_mixed(&path) {
            let shown = path.display();
            return Err(unreadable(format!(
                "`{shown}` is not in Verilog-A; such files end in `.va`"
            )));
        }
        open_verilog(&path)?;
        self.modules.push(path);
        self.forget();
        Ok(())
    }

    /// Says which domain nets of a discipline have in the files of
    /// [`add_verilog`](Self::add_verilog). The usual disciplines have one.
    pub fn add_discipline(&mut self, name: impl Into<String>, domain: impl Into<String>) {
        self.disciplines.push((name.into(), domain.into()));
        self.forget();
    }

    /// Adds a mechanism that components use under its name. Its ports are nodes
    /// of `foundation.mechanical`, and for each joint with one motion there is a
    /// parameter for its position at the start, such as `elbow_start`.
    pub fn add_mechanism(&mut self, mechanism: Mechanism) {
        self.mechanisms.push(mechanism);
        self.forget();
    }

    /// Adds a robot from a file in URDF as a mechanism with the name of the
    /// robot. Its first link is fixed to the ground, and each driven joint has a
    /// port with its name. Its meshes are left out, since no folder with their
    /// files is given; [`add_robot_with`](Self::add_robot_with) has this choice
    /// and others.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or has mistakes.
    pub fn add_robot(&mut self, path: impl AsRef<Path>) -> Outcome<()> {
        self.add_robot_with(path, &Import::default())
    }

    /// Adds a robot like [`add_robot`](Self::add_robot), with choices such as
    /// the folder that has the files of its meshes.
    ///
    /// # Errors
    ///
    /// Fails if the file or the folder cannot be read, or has mistakes. What is
    /// wrong with a mesh is a warning of the model.
    pub fn add_robot_with(&mut self, path: impl AsRef<Path>, import: &Import) -> Outcome<()> {
        self.add_mechanism(Robot::open(path, import)?.mechanism);
        Ok(())
    }

    /// Declares a function that the program supplies to each simulation with
    /// [`set_function`](super::Simulation::set_function). Equations of components
    /// in Scape call it by its name.
    ///
    /// `arguments` and `result` are units, such as `m/s`, or `1` for a number.
    /// The function gets and returns numbers in SI units.
    ///
    /// # Errors
    ///
    /// Fails if the name is not one or is taken, if a unit is not known, and for
    /// a program in Verilog.
    pub fn add_function(&mut self, name: &str, arguments: &[&str], result: &str) -> Outcome<()> {
        if self.is_program() {
            let text = "a program in Verilog cannot call functions of the program";
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        let own = Function {
            name: name.to_owned(),
            arguments: arguments.iter().map(|unit| (*unit).to_owned()).collect(),
            result: result.to_owned(),
        };
        // This finds every mistake now, so that reading has none.
        let known = self.functions.iter().try_fold(Files::new(), |files, own| own.declare(files));
        own.declare(known?)?;
        self.functions.push(own);
        self.forget();
        Ok(())
    }

    /// After a change, everything is read again.
    fn forget(&mut self) {
        self.files = OnceLock::new();
        self.program = OnceLock::new();
        self.unnamed = OnceLock::new();
    }

    /// Whether the project is a program in digital Verilog.
    #[must_use]
    pub fn is_digital(&self) -> bool {
        self.paths.first().is_some_and(|path| is_digital(path))
    }

    /// Whether the project is a program in Verilog-AMS with a digital and an
    /// analog part. Its file ends in `.vams`.
    #[must_use]
    pub fn is_mixed(&self) -> bool {
        self.paths.first().is_some_and(|path| is_mixed(path))
    }

    /// Where the analog part of such a program comes from.
    pub(super) fn source_of(
        program: &Arc<verilog::Program>,
        overrides: &[(&str, &str)],
    ) -> Result<Source, Diagnostic> {
        let proof = foreign()?;
        let given = overrides.iter().map(|(name, value)| ((*name).into(), (*value).into()));
        let text = Text::Verilog(Arc::clone(program), proof);
        Ok(Source { text, given: given.collect(), start: Start::Steady, ..Source::default() })
    }

    /// Whether the project is a program in Verilog, digital or not.
    pub(super) fn is_program(&self) -> bool {
        self.paths.first().is_some_and(|path| is_verilog(path))
    }

    /// The program in Verilog, if the project is one.
    pub(super) fn program(&self) -> Option<&Arc<verilog::Program>> {
        (HERE && self.is_program())
            .then(|| self.program.get_or_init(|| Arc::new(self.program_files().parse())))
    }

    /// Where a program finds data: here, next to its text and in the libraries.
    pub(super) fn directories(&self) -> Vec<PathBuf> {
        let mut result = vec![PathBuf::new()];
        result.extend(self.paths.first().and_then(|path| path.parent()).map(Path::to_owned));
        result.extend(self.libraries.iter().cloned());
        result
    }

    fn program_files(&self) -> verilog::Project {
        let mut files = verilog::Project::new().file(&self.paths[0]);
        if self.is_digital() {
            files = self.modules.iter().fold(files, verilog::Project::file);
        }
        self.with_directories(files)
    }

    fn with_directories(&self, project: verilog::Project) -> verilog::Project {
        let directories = self.libraries.iter().filter(|path| !path.is_file());
        let project = directories.fold(project, verilog::Project::include_directory);
        let netlists = self.paths.iter().chain(&self.libraries);
        let circuits = Circuits::new(self.netlist_options(), netlists, &self.texts);
        let project = project.circuits(Arc::new(circuits));
        let values = self.simulator.iter();
        values.fold(project, |project, (name, value)| project.simulator_value(name, *value))
    }

    /// Adds a text as if it stood in a file with this path below the root.
    pub fn add_text(&mut self, path: impl Into<String>, text: impl Into<String>) {
        self.texts.push((path.into(), text.into()));
        self.forget();
    }

    /// Takes this text for a file in Scape below one of the directories, whether that
    /// file is on the disk or not.
    pub(super) fn change_text(&mut self, path: impl Into<PathBuf>, text: impl Into<String>) {
        self.changed.push((path.into(), text.into()));
        self.forget();
    }

    /// Gives the files the texts that count more than theirs.
    fn covered(&self, files: Files, libraries: &[PathBuf]) -> Files {
        let mut files = files;
        // New files first, since they need all files to be read again.
        let mut old = Vec::new();
        for (path, text) in &self.changed {
            let roots = self.paths.iter().chain(libraries);
            let mut names: Vec<PathBuf> = roots.filter_map(|root| below(root, path)).collect();
            names.sort();
            names.dedup();
            let shown = |path: &PathBuf| path.to_string_lossy().into_owned();
            if path.is_file() {
                old.extend(names.iter().map(|own| (shown(own), text)));
            } else if let Some(own) = names.first() {
                files = files.source(shown(own), text);
            }
        }
        old.into_iter().fold(files, |files, (path, text)| {
            let new = files.with_text(&path, text);
            new.unwrap_or(files)
        })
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
        foreign()?;
        if self.is_program() {
            let text = "a program in Verilog is a project of its own and cannot use units";
            return Err(Diagnostic::error("invalid-request", text).into());
        }
        let unit = Arc::new(Imported::open(path.as_ref(), name, options)?);
        if self.units.iter().any(|own| own.name() == unit.name()) {
            let text = format!("there are two units with the name `{}`", unit.name());
            return Err(Diagnostic::error("duplicate-name", text)
                .help("give one another name")
                .into());
        }
        self.units.push(Arc::clone(&unit));
        self.forget();
        Ok(unit)
    }

    /// The simulation units, in the order in which they were added.
    #[must_use]
    pub fn units(&self) -> &[Arc<Imported>] {
        &self.units
    }

    /// Loads a library of compiled compact models, as a compiler such as `OpenVAF`
    /// writes them from Verilog-A, in version 0.4 or 0.5 of the interface OSDI.
    /// Its models become components with their names, for models in Scape and
    /// for modules of [`add_verilog`](Self::add_verilog).
    ///
    /// **The library is native code, which runs from now on and can do anything
    /// this program can.** Checks find mistakes, but do not make it harmless.
    /// Therefore only this method and [`add_path`](Self::add_path) with the file
    /// itself load one. A library in a directory of the project is never loaded,
    /// and [`check`](Self::check) says so. See `docs/osdi.md`.
    ///
    /// # Errors
    ///
    /// Fails if the file is no such library, or another one has a model with the
    /// same name.
    pub fn add_compiled_models(&mut self, path: impl AsRef<Path>) -> Outcome<Arc<Library>> {
        foreign()?;
        if self.is_program() {
            let text =
                "a program in Verilog is a project of its own and cannot use compiled models";
            return Err(Diagnostic::error("invalid-request", text)
                .help("add it as Verilog-A to use them in its modules")
                .into());
        }
        let library = Devices::load(path)?;
        for model in library.models() {
            let is_same = |own: &&Arc<Library>| own.models().any(|own| own.name() == model.name());
            if let Some(other) = self.devices.libraries().iter().find(is_same) {
                let text = format!(
                    "there are two compiled models with the name `{}`, in `{}` and in `{}`",
                    model.name(),
                    other.path().display(),
                    library.path().display()
                );
                return Err(Diagnostic::error("duplicate-name", text).into());
            }
        }
        let mut libraries = self.devices.libraries().to_vec();
        libraries.push(Arc::clone(&library));
        self.devices = Devices::with_simulator_values(libraries, self.simulator.clone());
        self.forget();
        Ok(library)
    }

    /// The libraries of compiled models, in the order in which they were added.
    #[must_use]
    pub fn compiled_models(&self) -> &[Arc<Library>] {
        self.devices.libraries()
    }

    /// Answers compiled models and those in Verilog-A that ask the simulator for
    /// a value with `$simparam`, such as `gmin`. Without an answer, they use the
    /// default that they name themselves, or refuse to work if there is none.
    pub fn set_simulator_value(&mut self, name: impl Into<String>, value: f64) {
        let name = name.into();
        self.simulator.retain(|(other, _)| *other != name);
        self.simulator.push((name, value));
        let libraries = self.devices.libraries().to_vec();
        self.devices = Devices::with_simulator_values(libraries, self.simulator.clone());
        self.forget();
    }

    /// Notes about libraries of compiled models that are in the directories of
    /// the project, but that nobody has named.
    fn unnamed(&self) -> &[Diagnostic] {
        self.unnamed
            .get_or_init(|| not_loaded(self.paths.iter().chain(&self.libraries), &self.devices))
    }

    /// Says for which program the netlists among the files were written. Without
    /// this, it is ngspice.
    pub fn set_dialect(&mut self, dialect: Dialect) {
        self.dialect = dialect;
        self.forget();
    }

    /// How netlists among the files are read.
    fn netlist_options(&self) -> spice::Options {
        let roots = self.paths.iter().chain(&self.libraries).filter(|path| path.is_dir());
        spice::Options {
            dialect: self.dialect,
            libraries: roots.cloned().collect(),
            parameters: Vec::new(),
        }
    }

    fn read(&self, libraries: &[PathBuf], modules: &[PathBuf], mechanisms: &[Mechanism]) -> Files {
        let files = Files::new()
            .supplier(Arc::new(Netlists(self.netlist_options())))
            .mechanics(self.words.clone());
        let files = self.paths.iter().chain(libraries).fold(files, Files::root);
        let files = self.texts.iter().fold(files, |files, (path, text)| files.source(path, text));
        let files = if HERE { self.covered(files, libraries) } else { files };
        let units = self.units.iter().filter(|_| HERE);
        let files = units.fold(files, |files, unit| {
            // The place in messages.
            let path = format!("{} as {}", unit.path().display(), unit.name());
            files.external(unit.name(), path, unit.source(), unit.functions().to_vec())
        });
        let files = if mechanisms.is_empty() {
            files
        } else {
            let mechanisms = mechanisms.iter().cloned();
            files.foreign(mechanisms.fold(Mechanisms::new(), Mechanisms::with))
        };
        let known = |files: Files, own: &Function| own.declare(files).unwrap_or_default();
        let files = self.functions.iter().fold(files, known);
        let files = if !HERE || self.devices.is_empty() {
            files
        } else {
            files.foreign(self.devices.clone())
        };
        if !HERE || modules.is_empty() {
            return files;
        }
        let modules = modules.iter().fold(verilog::Project::new(), verilog::Project::file);
        let modules = verilog::Modules::new(self.with_directories(modules));
        let disciplines = self.disciplines.iter();
        files.foreign(disciplines.fold(modules, |all, (name, domain)| all.discipline(name, domain)))
    }

    /// The files as the front end for Scape sees them.
    #[must_use]
    pub fn files(&self) -> &Files {
        self.shared()
    }

    pub(super) fn shared(&self) -> &Arc<Files> {
        self.files
            .get_or_init(|| Arc::new(self.read(&self.libraries, &self.modules, &self.mechanisms)))
    }

    /// The names of all components that can be built, in alphabetical order,
    /// without those of libraries, modules and mechanisms that were added to them.
    #[must_use]
    pub fn components(&self) -> Vec<String> {
        if let Some(program) = self.program() {
            let mut names: Vec<String> = program.modules().into_iter().map(Into::into).collect();
            names.sort();
            return names;
        }
        if self.libraries.is_empty() && self.modules.is_empty() && self.mechanisms.is_empty() {
            return self.files().components();
        }
        self.read(&[], &[], &[]).components()
    }

    /// Looks for mistakes in all files without building a complete model.
    /// Returns errors, warnings and notes in the order of files and lines.
    #[must_use]
    pub fn check(&self) -> Vec<Diagnostic> {
        let notes = self.units.iter().flat_map(|unit| unit.notes().iter().cloned());
        let found = self.program().map_or_else(|| self.files().check(), |program| program.check());
        notes.chain(found).chain(self.unnamed().iter().cloned()).collect()
    }

    /// Builds a component with everything it contains.
    ///
    /// Without a name, it is the only component. `overrides` changes
    /// parameters and start values as `--set` does on the command line: each
    /// has a name such as `R` or `gear.motor.R` and a value such as `4.7 kOhm`.
    /// In a program in Verilog-A, values are written as there, such as `4.7k`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such component, it has mistakes, or a value does not
    /// fit, and for digital Verilog, which has no equations.
    pub fn model(&self, component: Option<&str>, overrides: &[(&str, &str)]) -> Outcome<Model> {
        self.build(component, overrides, &[])
    }

    pub(super) fn build(
        &self,
        component: Option<&str>,
        overrides: &[(&str, &str)],
        faults: &[&str],
    ) -> Outcome<Model> {
        if self.is_program() && !faults.is_empty() {
            let text = "a program in Verilog states no faults";
            return Err(Diagnostic::error("invalid-request", text)
                .help("use its modules in a component, whose parts and wires can have faults")
                .into());
        }
        if self.is_digital() {
            let text = "a program in digital Verilog has no equations";
            return Err(Diagnostic::error("invalid-request", text)
                .help("`rustscape run` or `Project::digital` runs it")
                .into());
        }
        if self.is_mixed() {
            let text = "a program in Verilog-AMS has more than equations";
            return Err(Diagnostic::error("invalid-request", text)
                .help("`rustscape run` or `Project::mixed` runs it")
                .into());
        }
        let name = match component {
            Some(name) => name.to_owned(),
            None => self.only_component()?,
        };
        let given = overrides.iter().map(|(name, value)| ((*name).into(), (*value).into()));
        let given = given.collect();
        let (text, made) = if let Some(program) = self.program() {
            let proof = foreign()?;
            // Values for instances become part of the text.
            let made = if overrides.iter().any(|(name, _)| name.contains('.')) {
                self.program_files().model(&name, overrides)
            } else {
                program.model(&name, overrides, &verilog::Conditions::default())
            };
            (Text::Verilog(Arc::clone(program), proof), made.map(|model| (model, Vec::new())))
        } else {
            {
                let made = self.files().model_with_faults(&name, overrides, faults);
                (Text::Scape(Arc::clone(self.shared())), made)
            }
        };
        // Programs in Verilog-A begin at their operating point.
        let start = if self.is_program() { Start::Steady } else { Start::Targets };
        let mut source = Source { text, given, start, ..Source::default() };
        match made {
            Ok((mut model, faults)) => {
                source.faults = faults;
                source.units = Outside::find(&mut model, &self.units, &self.devices);
                for (unit, _) in source.units.members() {
                    let new = unit.notes().iter().filter(|note| !model.warnings.contains(note));
                    let new: Vec<Diagnostic> = new.cloned().collect();
                    model.warnings.extend(new);
                }
                model.warnings.extend(self.unnamed().iter().cloned());
                Ok(Model { model: Arc::new(model), source: Arc::new(source) })
            }
            Err(mut errors) => {
                // The unknown name may be that of a compiled model.
                if errors.iter().any(|error| error.code.as_deref() == Some("unknown-name")) {
                    errors.extend(self.unnamed().iter().cloned());
                }
                Err(source.explain(errors))
            }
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
            && !self.is_program()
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
        if let Some(program) = self.program() {
            let own = self.paths[0].file_stem().unwrap_or_default().to_string_lossy();
            // A file without modules has mistakes, which are what is needed.
            if names.is_empty() && !program.check().is_empty() || names.iter().any(|n| **n == *own)
            {
                return Ok(own.into_owned());
            }
        }
        let kind = if self.is_program() { "module" } else { "component" };
        let compiled = || self.devices.libraries().iter().flat_map(|library| library.models());
        let is_unit = |name: &String| {
            self.units.iter().any(|unit| unit.name() == name)
                || compiled().any(|model| model.name() == name)
        };
        if !names.iter().all(is_unit) {
            // They are meant to be parts of the others.
            names.retain(|name| !is_unit(name));
        }
        let text = match names.len() {
            1 => return Ok(names.remove(0)),
            0 => format!("there is no {kind} in {place}"),
            _ => {
                format!("{place} has several {kind}s; name one of them:\n  {}", names.join("\n  "))
            }
        };
        Err(Diagnostic::error("unknown-name", text).into())
    }
}

/// Where a model came from, for messages about it.
#[derive(Debug)]
pub(super) struct Source {
    text: Text,
    /// Names and texts of overrides.
    given: Vec<(String, String)>,
    /// How runs begin.
    start: Start,
    /// The simulation units and compiled models in the model.
    units: Outside,
    netlist: Option<(Arc<spice::Netlist>, Foreign)>,
    /// The faults that were chosen.
    faults: Vec<ChosenFault>,
}

#[derive(Debug)]
enum Text {
    Scape(Arc<Files>),
    Verilog(Arc<verilog::Program>, Foreign),
    /// The model was built by a program, from this component.
    Built(Box<crate::Library>, crate::ComponentId),
    /// Nothing but the equations is known.
    None,
}

impl From<(Arc<spice::Netlist>, Foreign)> for Source {
    fn from(netlist: (Arc<spice::Netlist>, Foreign)) -> Self {
        Self { netlist: Some(netlist), ..Self::default() }
    }
}

impl Default for Source {
    fn default() -> Self {
        let (start, units) = (Start::Targets, Outside::default());
        Self {
            text: Text::None,
            given: Vec::new(),
            start,
            units,
            netlist: None,
            faults: Vec::new(),
        }
    }
}

impl Source {
    pub fn start(&self) -> &Start {
        &self.start
    }

    pub fn units(&self) -> &Outside {
        &self.units
    }

    pub fn faults(&self) -> &[ChosenFault] {
        &self.faults
    }

    /// Adds the source line to a message, if it is known.
    pub fn with_line(&self, message: Diagnostic) -> Diagnostic {
        let message = match &self.netlist {
            Some((netlist, _)) => netlist.explain(message),
            None => message,
        };
        let mut message = match &self.text {
            Text::Scape(files) => files.with_line(message),
            Text::Verilog(program, _) => program.with_line(message),
            Text::Built(..) | Text::None => message,
        };
        if let (None, Some((Origin::Source { file, .. }, _))) =
            (&message.excerpt, message.labels.first())
        {
            // The place may be an override instead of a file.
            let is_place = |name: &str| **file == *format!("override of `{name}`");
            let value = self.given.iter().find(|(name, _)| is_place(name));
            message.excerpt = value.map(|(_, value)| value.as_str().into());
            let is_fault = |own: &&ChosenFault| **file == *format!("fault `{}`", own.name);
            if let Some(fault) = self.faults.iter().find(is_fault) {
                message.excerpt = Some(fault.text.as_str().into());
            }
        }
        message
    }

    /// Notes the chosen faults in an error about a model that never ran.
    fn blamed(&self, errors: Vec<Diagnostic>) -> Vec<Diagnostic> {
        blame(errors, self.faults.iter().map(|own| (own.name.clone(), CHOSEN.to_owned())))
    }

    /// The parts and connections of the component with this name.
    pub fn diagram(&self, name: &str, levels: usize) -> Outcome<Diagram> {
        match &self.text {
            Text::Scape(files) => {
                let given = self.given.iter();
                let given: Vec<(&str, &str)> = given.map(|(own, text)| (&**own, &**text)).collect();
                Diagram::new(files, name, &given, levels).map_err(|errors| self.explain(errors))
            }
            Text::Built(library, component) => Ok(Diagram::of(library, *component, levels)?),
            Text::Verilog(..) | Text::None => {
                let text = format!("`{name}` was not made from components, so it has no diagram");
                Err(Diagnostic::error("not-drawable", text).into())
            }
        }
    }

    pub fn explain(&self, errors: impl Into<Error>) -> Error {
        errors.into().explained(|message| self.with_line(message))
    }
}

/// A model: the equations of a component with everything it contains.
///
/// It comes from a [`Project`], or from a component that was built in Rust:
/// `Model::built(&library, component)?`, or `Model::from(library.flatten(component)?)`
/// if nobody asks for its diagram.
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
    pub(super) fn from_parts(model: crate::Model, source: Arc<Source>) -> Self {
        Self { model: Arc::new(model), source }
    }

    pub(super) fn parts(&self) -> (&crate::Model, Arc<Source>) {
        (&self.model, Arc::clone(&self.source))
    }

    /// The model of a component that was built in Rust. It keeps a copy of the
    /// library for [`diagram`](Self::diagram).
    ///
    /// # Errors
    ///
    /// Fails like [`Library::flatten`](crate::Library::flatten).
    pub fn built(library: &crate::Library, component: crate::ComponentId) -> Outcome<Self> {
        let model = library.flatten(component)?;
        let text = Text::Built(Box::new(library.clone()), component);
        let source = Source { text, ..Source::default() };
        Ok(Self { model: Arc::new(model), source: Arc::new(source) })
    }

    /// The parts of the model and the connections between them, as
    /// [`Project::diagram`] draws them. Chosen faults are not in it.
    ///
    /// # Errors
    ///
    /// Fails if the model does not come from a component, as programs in Verilog-A
    /// and netlists do not, or so many levels have too many parts.
    pub fn diagram(&self, levels: usize) -> Outcome<Diagram> {
        self.source.diagram(self.name(), levels)
    }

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
        // Names with `#` are internal.
        let own = own.filter(|own| !own.name.contains('#'));
        own.map(|own| Channel::new(&own.name, &own.unit)).collect()
    }

    /// The names of the declared outputs of the component, in alphabetical order.
    /// A model that was built in Rust or is a program in Verilog-A declares none.
    #[must_use]
    pub fn outputs(&self) -> Vec<String> {
        let Text::Scape(files) = &self.source.text else { return Vec::new() };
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
        let compiled =
            compiled.map_err(|errors| self.source.explain(self.source.blamed(errors)))?;
        Ok(CompiledModel::new(compiled, Arc::clone(&self.source)))
    }
}
