//! Writes models as units.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::{Diagnostic, Model};
use rustscape_solve::{Exchange, Layout, Settings};

use crate::package::{PATH, Package, States, token};
use crate::platform::{Library, runtime_name};
use crate::standard::DESCRIPTION;
use crate::unit::Unit;
use crate::{archive, description};

type Outcome<T> = Result<T, Vec<Diagnostic>>;

/// How many modes are tried in the search for equations that can be solved.
const MODES: usize = 16;

/// Must be with every copy of the runtime.
const LICENSE: &str = include_str!("../LICENSE");

/// How other tools can use a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kinds {
    /// For Co-Simulation, and also for Model Exchange if the model has no
    /// operators that need the solver, such as delays.
    #[default]
    Automatic,
    /// With the solver inside.
    CoSimulation,
    /// For the solver of the other tool.
    ModelExchange,
    /// For both.
    Both,
}

/// How to export a model.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    /// What the unit is for.
    pub kinds: Kinds,
    /// The name of the libraries in the unit, a C identifier. Without one, it is
    /// made from the name of the model.
    pub name: Option<String>,
    /// Variables that are outputs. The others can be read too.
    pub outputs: Vec<String>,
    /// Options of the compiler. The adjustable parameters are tunable in the
    /// unit.
    pub compiler: rustscape_compile::Options,
    /// Settings of the solver for Co-Simulation.
    pub settings: Settings,
    /// The usual length of a run in seconds.
    pub stop: f64,
    /// Runtime libraries, one for each platform. Only these files are read, and
    /// they are not loaded.
    pub runtimes: Vec<PathBuf>,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            kinds: Kinds::default(),
            name: None,
            outputs: Vec::new(),
            compiler: rustscape_compile::Options::default(),
            settings: Settings::default(),
            stop: 10.0,
            runtimes: Vec::new(),
        }
    }
}

/// A finished unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Export {
    /// The bytes of the file, whose name should end in `.fmu`.
    pub archive: Vec<u8>,
    /// The name of the libraries in it.
    pub name: String,
    /// The platforms on which it runs, such as `x86_64-linux`.
    pub platforms: Vec<String>,
    /// Whether it can be used for Co-Simulation.
    pub co_simulation: bool,
    /// Whether it can be used for Model Exchange.
    pub model_exchange: bool,
    /// Names of the continuous states for Model Exchange.
    pub states: Vec<String>,
    /// What the user should know, such as why Model Exchange is not possible.
    pub notes: Vec<Diagnostic>,
}

impl Export {
    /// Writes the unit to a file, whose name should end in `.fmu`.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), Diagnostic> {
        let path = path.as_ref();
        std::fs::write(path, &self.archive).map_err(|problem| {
            let text = format!("cannot write `{}`: {problem}", path.display());
            Diagnostic::error("unwritable", text)
        })
    }
}

/// The runtime library that was installed with the running program: beside it,
/// or in the directory `lib` beside its directory.
///
/// # Errors
///
/// Fails if there is none.
pub fn installed_runtime() -> Result<PathBuf, Diagnostic> {
    let name = runtime_name();
    let program = std::env::current_exe().ok();
    let program = program.map(|path| path.canonicalize().unwrap_or(path));
    let directory = program.as_deref().and_then(Path::parent);
    let places = directory.map(|own| [own.join(&name), own.join("../lib").join(&name)]);
    if let Some(found) = places.iter().flatten().find(|path| path.is_file()) {
        return Ok(found.clone());
    }
    let text = format!("the runtime for units, `{name}`, is not installed with this program");
    Err(Diagnostic::error("no-runtime", text).help(
        "name the file, or build it from the source of rustscape with \
         `cargo xtask fmu install DIRECTORY`",
    ))
}

/// A C identifier from any name.
fn identifier(name: &str) -> String {
    let allowed = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let text: String = name.chars().take(64).map(allowed).collect();
    let starts = text.starts_with(|c: char| c.is_ascii_alphabetic());
    if starts { text } else { format!("model_{text}") }
}

fn name(model: &Model, options: &ExportOptions) -> Result<String, Diagnostic> {
    let Some(name) = &options.name else { return Ok(identifier(&model.name)) };
    if *name == identifier(name) {
        return Ok(name.clone());
    }
    let text = format!("`{name}` cannot be the name of the libraries in a unit");
    Err(Diagnostic::error("invalid-setting", text)
        .help("use a letter, and then up to 63 letters, digits and `_`"))
}

fn libraries(options: &ExportOptions) -> Outcome<Vec<Library>> {
    if options.runtimes.is_empty() {
        return Err(vec![
            Diagnostic::error("no-runtime", "a unit needs a runtime library for each platform")
                .help("`installed_runtime` finds the one for this system"),
        ]);
    }
    let mut found: Vec<Library> = Vec::new();
    for path in &options.runtimes {
        let library = Library::read(path).map_err(|error| vec![error])?;
        for platform in &library.platforms {
            if found.iter().any(|other| other.platforms.contains(platform)) {
                let text = format!("there are two runtime libraries for {platform}");
                return Err(vec![Diagnostic::error("unsuitable-runtime", text)]);
            }
        }
        found.push(library);
    }
    Ok(found)
}

/// Looks for a mode in which the equations can be solved at all, because a tool
/// would find mistakes only when it runs the unit.
fn check_equations(model: &CompiledModel) -> Outcome<()> {
    let mut problem = None;
    for mode in model.modes(MODES).0 {
        match model.system(&mode) {
            Ok(_) => return Ok(()),
            Err(errors) => _ = problem.get_or_insert(errors),
        }
    }
    problem.map_or(Ok(()), Err)
}

/// What Model Exchange needs to know, or why it is not possible.
fn states(model: Arc<CompiledModel>, settings: Settings) -> Outcome<States> {
    let layout = Layout::new(&model)?;
    let Layout { names, numbered } = layout.clone();
    let run = Exchange::new(model, settings, layout)?;
    Ok(States { names, numbered, indicators: run.indicator_count() })
}

fn check(model: &Model, options: &ExportOptions) -> Outcome<()> {
    if let Some(host) = model.hosts.first() {
        let text = format!("the model calls `{}`, a function of the program", host.name);
        return Err(vec![
            Diagnostic::error("not-exportable", text)
                .help("a unit contains only equations; write the function in the model or a table"),
        ]);
    }
    if !(options.stop.is_finite() && options.stop >= 0.0) {
        let text = format!("a run cannot last {} s", options.stop);
        return Err(vec![Diagnostic::error("invalid-setting", text)]);
    }
    Ok(())
}

/// Writes a model as a unit.
///
/// The same model and options give the same bytes. The unit contains no paths,
/// only the names of source files for messages.
///
/// # Errors
///
/// Fails if the model has mistakes, calls functions of the program, cannot be
/// used in the wanted way, or a runtime library is missing or unsuitable.
pub fn export(model: &Model, options: &ExportOptions) -> Outcome<Export> {
    check(model, options)?;
    let name = name(model, options).map_err(|error| vec![error])?;
    let libraries = libraries(options)?;
    let compiled = Arc::new(rustscape_compile::compile(model, &options.compiler)?);
    check_equations(&compiled)?;
    let mut package =
        Package::new(model, (&options.compiler).into(), (&options.settings).into(), options.stop);
    package.outputs.clone_from(&options.outputs);
    package.simulation = options.kinds != Kinds::ModelExchange;
    let mut notes = Vec::new();
    if options.kinds != Kinds::CoSimulation {
        match states(compiled, options.settings.clone()) {
            Ok(states) => package.exchange = Some(states),
            Err(errors) if options.kinds == Kinds::Automatic => {
                notes.extend(errors.into_iter().map(|mut error| {
                    error.severity = rustscape_ir::Severity::Note;
                    error.message = format!("not for Model Exchange: {}", error.message);
                    error.help = None;
                    error
                }));
            }
            Err(errors) => return Err(errors),
        }
    }
    let (stored, package) = package.store().map_err(|error| vec![error])?;
    let token = token(&stored);
    let unit = Unit::new(package)?;
    let description = description::write(&unit.package, &unit.interface, &name, &token);

    let mut files = vec![
        (DESCRIPTION.to_owned(), description.as_bytes()),
        (PATH.to_owned(), stored.as_bytes()),
        ("documentation/licenses/license.txt".to_owned(), LICENSE.as_bytes()),
    ];
    let mut platforms = Vec::new();
    for library in &libraries {
        for platform in &library.platforms {
            let path = format!("binaries/{platform}/{name}.{}", library.extension);
            files.push((path, &library.contents));
            platforms.push(platform.clone());
            if let Some(licences) = &library.licences {
                files.push((format!("documentation/licenses/{platform}.txt"), licences));
            }
        }
    }
    files.sort_by(|(a, _), (b, _)| (a != DESCRIPTION, a).cmp(&(b != DESCRIPTION, b)));
    platforms.sort_unstable();
    let archive = archive::write(&files).map_err(|problem| {
        vec![Diagnostic::error("internal", format!("the unit cannot be packed: {problem}"))]
    })?;
    let states = unit.package.exchange.as_ref();
    Ok(Export {
        archive,
        name,
        platforms,
        co_simulation: unit.package.simulation,
        model_exchange: states.is_some(),
        states: states.map_or_default(|states| states.names.clone()),
        notes,
    })
}
