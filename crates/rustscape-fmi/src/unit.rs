//! A unit as its library sees it.

use std::path::Path;
use std::sync::Arc;

use rustscape_compile::{CompiledModel, compile};
use rustscape_ir::Diagnostic;
use rustscape_solve::{Exchange, Settings, Simulator};

use crate::interface::Interface;
use crate::package::{Package, token};

/// Stack for compiling, because the threads of other tools can have little.
const STACK: usize = 64 << 20;

/// A loaded unit: its model, ready for any number of instances.
pub struct Unit {
    pub(crate) model: Arc<CompiledModel>,
    pub(crate) package: Package,
    pub(crate) interface: Interface,
}

/// The messages with their places, one below the other.
pub(crate) fn text(messages: &[Diagnostic]) -> String {
    messages.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

impl Unit {
    /// Loads the model from the directory `resources` of an extracted unit.
    ///
    /// # Errors
    ///
    /// Fails if the file is missing or damaged, or if the token in the
    /// description of the unit is that of another model.
    pub fn load(resources: &Path, expected: &str) -> Result<Self, String> {
        let path = resources.join("model.json");
        let stored = std::fs::read_to_string(&path)
            .map_err(|problem| format!("cannot read `{}`: {problem}", path.display()))?;
        if token(&stored) != expected {
            return Err(format!(
                "the instantiation token does not belong to `{}`; the unit was changed after its \
                 export",
                path.display()
            ));
        }
        let work = move || {
            let package = Package::read(&stored)
                .map_err(|problem| format!("`{}` cannot be used: {problem}", path.display()))?;
            Self::new(package).map_err(|errors| text(&errors))
        };
        let thread = std::thread::Builder::new().stack_size(STACK).spawn(work);
        let thread = thread.map_err(|problem| format!("cannot start a thread: {problem}"))?;
        thread.join().map_err(|_| "internal error while the model was compiled".to_owned())?
    }

    pub(crate) fn new(package: Package) -> Result<Self, Vec<Diagnostic>> {
        let model = Arc::new(compile(&package.model, &package.compiler.options())?);
        let run = Simulator::new(Arc::clone(&model), package.solver.settings())?;
        let start = |name: &str| run.input(name).unwrap_or(0.0);
        let interface = Interface::new(&model, &package, start)?;
        Ok(Self { model, package, interface })
    }

    /// The number that other tools use for a variable.
    #[must_use]
    pub fn reference(&self, name: &str) -> Option<u32> {
        self.interface.find(name)
    }

    /// The names of all variables, in the order of their numbers.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.interface.entries.iter().map(|entry| &*entry.name)
    }

    /// Settings for a run by the unit itself.
    pub(crate) fn settings(&self, tolerance: Option<f64>, length: Option<f64>) -> Settings {
        let mut settings = self.package.solver.settings();
        if let Some(tolerance) = tolerance {
            settings.absolute_tolerance *= tolerance / settings.relative_tolerance;
            settings.relative_tolerance = tolerance;
        }
        // Runs are divided into many short steps here, so the solver cannot
        // derive the longest step from the length of a run.
        let length = length.unwrap_or(self.package.stop);
        settings.max_step = settings.max_step.or(Some(length / 50.0).filter(|step| *step > 0.0));
        settings
    }

    /// The model for another solver. Simultaneous equations are solved more
    /// precisely than that solver is likely to work, so that it sees smooth
    /// functions.
    pub(crate) fn exchange(&self) -> Result<Exchange, Vec<Diagnostic>> {
        let states = self.package.exchange.as_ref().ok_or_else(|| {
            vec![Diagnostic::error("not-exchangeable", "the unit was not exported for this")]
        })?;
        let mut settings = self.package.solver.settings();
        settings.relative_tolerance = settings.relative_tolerance.min(1e-10);
        settings.absolute_tolerance = settings.absolute_tolerance.min(1e-12);
        Exchange::new(Arc::clone(&self.model), settings, states.layout())
    }
}
