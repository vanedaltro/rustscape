//! Units of other tools as components.
//!
//! [`Imported::open`] reads a unit of FMI 2.0 or 3.0 and writes a component for
//! it, with an input, output or parameter for each variable. Nothing of the
//! unit runs then. A model that contains the component finds its units with
//! [`Units::find`], and [`Units::attach`] makes instances for a run.
//!
//! In Model Exchange the solver integrates the states of the unit together with
//! all others and finds its events. In Co-Simulation the unit has a solver of
//! its own: inputs and outputs are exchanged at fixed times, and are constant
//! in between.
//!
//! The library of a unit is code of others and runs with all rights of this
//! program. [`Isolation`] runs it in a process of its own, so that a crash does
//! not end this one.

mod crew;
mod document;
mod driver;
mod isolated;
mod native;
mod plan;
mod quantity;
mod runner;
mod text;
#[cfg_attr(target_arch = "wasm32", path = "unpack_absent.rs")]
mod unpack;
mod wire;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::Diagnostic;
use rustscape_lang::model::ExternalFunction;

pub use crew::{Attached, Units};
pub use document::Version;
pub use isolated::{ARGUMENT as HOST_ARGUMENT, Isolation, host};
pub use unpack::Limits;

use document::Description;
use driver::Worker;
use native::{Setup, Shared, Trouble};
use plan::{Plan, Port, Result as Dependence, Source};
use text::Text;
use unpack::{Archive, Directory};

/// Who integrates the equations of a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The solver of the model.
    ModelExchange,
    /// A solver in the unit.
    CoSimulation,
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ModelExchange => "Model Exchange",
            Self::CoSimulation => "Co-Simulation",
        })
    }
}

/// How to use a unit.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnitOptions {
    /// The interface to use. Without it, this is Model Exchange if the unit has
    /// it.
    pub kind: Option<Kind>,
    /// Seconds between two communication points of Co-Simulation. Without it,
    /// this is what the unit suggests, or a thousandth of the time that it
    /// suggests to simulate.
    pub step: Option<f64>,
    /// The relative tolerance for a solver in the unit. Without it, this is what
    /// the unit suggests, or 1e-6.
    pub tolerance: Option<f64>,
    /// Names of other variables of the unit that shall be outputs too.
    pub outputs: Vec<String>,
    /// Runs the unit in a process of its own.
    pub isolation: Option<Isolation>,
    /// How large the archive may be.
    pub limits: Limits,
}

/// A variable of a unit as a part of the component.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct UnitPort {
    /// Its name in the component.
    pub name: String,
    /// Its name in the unit.
    pub original: String,
    /// The unit of its value.
    pub unit: String,
    /// The value at the start.
    pub start: f64,
    /// What the unit says about it.
    pub description: String,
}

/// A unit that was read and can be used as a component.
pub struct Imported {
    name: String,
    path: PathBuf,
    about: Description,
    plan: Plan,
    text: Text,
    tolerance: f64,
    isolation: Option<Isolation>,
    limits: Limits,
    /// What derivatives and outputs depend on, each only once. The first has
    /// everything.
    groups: Vec<Dependence>,
    /// The group of each derivative.
    slopes: Vec<usize>,
    /// The group and the position among all outputs, for those that change
    /// continuously.
    smooths: Vec<(usize, usize)>,
    /// The extracted files, as soon as a run needs them.
    files: Mutex<Option<Arc<Files>>>,
    library: Shared,
}

#[derive(Debug)]
struct Files {
    library: PathBuf,
    resources: PathBuf,
    _directory: Directory,
}

/// A worker that keeps its files.
struct Kept {
    worker: Box<dyn Worker>,
    _files: Arc<Files>,
}

impl Worker for Kept {
    fn ask(&mut self, request: &driver::Request) -> native::Outcome<driver::Reply> {
        self.worker.ask(request)
    }
}

impl fmt::Debug for Imported {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Imported")
            .field("name", &self.name)
            .field("path", &self.path)
            .field("kind", &self.plan.kind)
            .finish_non_exhaustive()
    }
}

/// The directories below `binaries` for this system, in the words of both
/// versions of the standard.
fn directories() -> Vec<String> {
    use std::env::consts::{ARCH, OS};
    let system = if OS == "macos" { "darwin" } else { OS };
    let mut names = vec![format!("{ARCH}-{system}")];
    let old = match (system, ARCH) {
        ("darwin", _) => Some("darwin64"),
        ("linux", "x86_64") => Some("linux64"),
        ("linux", "x86") => Some("linux32"),
        ("windows", "x86_64") => Some("win64"),
        ("windows", "x86") => Some("win32"),
        _ => None,
    };
    names.extend(old.map(str::to_owned));
    names
}

/// Puts equal dependences together.
fn grouped(plan: &Plan) -> (Vec<Dependence>, Vec<usize>, Vec<(usize, usize)>) {
    let everything = Dependence {
        states: (0..plan.states.len()).collect(),
        inputs: (0..plan.continuous_inputs).collect(),
    };
    let mut groups = vec![everything.clone()];
    let mut places = std::collections::HashMap::from([(everything, 0)]);
    let mut place = |own: &Dependence| {
        *places.entry(own.clone()).or_insert_with(|| {
            groups.push(own.clone());
            groups.len() - 1
        })
    };
    let slopes = plan.derivatives.iter().map(&mut place).collect();
    let mut smooths = Vec::new();
    for (k, output) in plan.outputs.iter().enumerate() {
        if let Source::Continuous(_, own) = &output.source {
            smooths.push((place(own), k));
        }
    }
    (groups, slopes, smooths)
}

impl Imported {
    /// Reads a unit without running anything of it. The component gets the given
    /// name, or that of the file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, does not follow the standard, or needs
    /// something that is not supported.
    pub fn open(path: &Path, name: Option<&str>, options: UnitOptions) -> Result<Self, Diagnostic> {
        let shown = path.display().to_string();
        let mut archive = Archive::open(path, options.limits).map_err(|problem| {
            let text = format!("cannot open the unit `{shown}`: {problem}");
            let readable = std::fs::File::open(path).is_ok();
            Diagnostic::error(if readable { "invalid-fmu" } else { "unreadable" }, text)
        })?;
        let invalid = |problem: String| {
            Diagnostic::error("invalid-fmu", format!("the unit `{shown}` is damaged: {problem}"))
        };
        let description = archive.description().map_err(invalid)?;
        let file = format!("{shown}/{}", crate::standard::DESCRIPTION);
        let about = Description::parse(&file, &description)?;
        let plan = plan::plan(&about, &options)?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let name = match name {
            Some(name) if plan::component_name(name) != name => {
                let text = format!("`{name}` cannot be the name of a component");
                return Err(Diagnostic::error("invalid-setting", text));
            }
            Some(name) => name.to_owned(),
            None => plan::component_name(&stem),
        };
        let tolerance = options.tolerance.or(about.experiment.tolerance).unwrap_or(1e-6);
        if !(tolerance.is_finite() && tolerance > 0.0) {
            let text = "the tolerance of a unit must be positive";
            return Err(Diagnostic::error("invalid-setting", text));
        }
        let text = text::write(&plan, &name, &about.text)?;
        let (groups, slopes, smooths) = grouped(&plan);
        Ok(Self {
            name,
            path: path.to_owned(),
            about,
            plan,
            text,
            tolerance,
            isolation: options.isolation,
            limits: options.limits,
            groups,
            slopes,
            smooths,
            files: Mutex::default(),
            library: Shared::default(),
        })
    }

    /// The name of the component.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The component in Scape.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.text.source
    }

    /// The functions that only the component can call.
    #[must_use]
    pub fn functions(&self) -> &[ExternalFunction] {
        &self.text.functions
    }

    /// What is unusual about the unit but does not prevent using it.
    #[must_use]
    pub fn notes(&self) -> &[Diagnostic] {
        &self.plan.notes
    }

    /// The version of the standard that the unit follows.
    #[must_use]
    pub fn version(&self) -> Version {
        self.about.version
    }

    /// The interface that is used.
    #[must_use]
    pub fn kind(&self) -> Kind {
        self.plan.kind
    }

    /// Seconds between two communication points of Co-Simulation.
    #[must_use]
    pub fn step(&self) -> Option<f64> {
        (self.plan.kind == Kind::CoSimulation).then_some(self.plan.step)
    }

    /// The name of the model in the unit, what it is, and the tool that made it.
    #[must_use]
    pub fn origin(&self) -> [&str; 3] {
        [&self.about.name, &self.about.text, &self.about.tool]
    }

    /// Whether a run can return to an earlier time.
    #[must_use]
    pub fn can_return(&self) -> bool {
        self.plan.interface.can_save
    }

    /// The inputs of the component.
    #[must_use]
    pub fn inputs(&self) -> Vec<UnitPort> {
        self.plan.inputs.iter().map(shown).collect()
    }

    /// The outputs of the component.
    #[must_use]
    pub fn outputs(&self) -> Vec<UnitPort> {
        self.plan.outputs.iter().map(|own| shown(&own.port)).collect()
    }

    /// The parameters of the component.
    #[must_use]
    pub fn parameters(&self) -> Vec<UnitPort> {
        self.plan.parameters.iter().map(shown).collect()
    }

    /// Extracts what a run needs.
    fn extract(&self) -> Result<Files, String> {
        let mut archive = Archive::open(&self.path, self.limits)?;
        let suffix = std::env::consts::DLL_SUFFIX;
        let file = format!("{}{suffix}", self.plan.interface.library);
        let names = archive.names()?;
        let place = directories()
            .into_iter()
            .map(|directory| format!("binaries/{directory}/"))
            .find(|place| names.iter().any(|name| *name == format!("{place}{file}")));
        let Some(place) = place else {
            let mut known: Vec<&str> = names
                .iter()
                .filter_map(|name| name.strip_prefix("binaries/")?.split('/').next())
                .filter(|name| !name.is_empty())
                .collect();
            known.sort_unstable();
            known.dedup();
            let own = directories().remove(0);
            return Err(match known.as_slice() {
                [] => format!("it contains no compiled library, but `{own}` is needed"),
                _ => format!("it has no library for `{own}`, only for {}", known.join(", ")),
            });
        };
        let directory =
            archive.extract(|name| name.starts_with("resources/") || name.starts_with(&place))?;
        let library = place.split('/').chain([&*file]).filter(|part| !part.is_empty());
        let library = library.fold(directory.path().to_owned(), |path, part| path.join(part));
        let resources = directory.path().join("resources");
        std::fs::create_dir_all(&resources).map_err(|problem| problem.to_string())?;
        let own = directories().remove(0);
        let platforms = crate::platform::platforms(&library)?;
        if !platforms.contains(&own) {
            let text = match platforms.as_slice() {
                [] => "is no library for a known platform".to_owned(),
                _ => format!("was made for {}, not for {own}", platforms.join(", ")),
            };
            return Err(format!("its file `{place}{file}` {text}"));
        }
        Ok(Files { library, resources, _directory: directory })
    }

    fn files(&self) -> Result<Arc<Files>, String> {
        let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(files) = &*files {
            return Ok(Arc::clone(files));
        }
        let made = Arc::new(self.extract()?);
        *files = Some(Arc::clone(&made));
        Ok(made)
    }

    /// Makes an instance for the place `name` in a model.
    fn worker(&self, name: &str) -> native::Outcome<Box<dyn Worker>> {
        let files = self.files().map_err(Trouble::Broken)?;
        let plan = &self.plan;
        let setup = Setup {
            version: self.about.version,
            kind: plan.kind,
            library: files.library.clone(),
            resources: files.resources.clone(),
            token: self.about.token.clone(),
            name: if name.is_empty() { self.name.clone() } else { name.to_owned() },
            categories: self.about.error_categories.clone(),
            once_per_process: plan.interface.once_per_process,
            states: plan.states.len(),
            indicators: plan.indicators,
            inputs: plan.input_slots.clone(),
            continuous_inputs: plan.continuous_input_slots,
            parameters: plan.parameter_slots.clone(),
            outputs: plan.continuous_slots.clone(),
            held: plan.held_slots.clone(),
        };
        let worker =
            isolated::worker(setup, self.isolation.as_ref(), |path| self.library.load(path))?;
        Ok(Box::new(Kept { worker, _files: files }))
    }
}

fn shown(port: &Port) -> UnitPort {
    UnitPort {
        name: port.name.clone(),
        original: port.original.clone(),
        unit: port.unit.shown.clone(),
        start: port.unit.to_shown(port.start),
        description: port.description.clone(),
    }
}
