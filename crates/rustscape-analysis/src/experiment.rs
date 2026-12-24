//! What to simulate, shared by all analyses.

use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;
use rustscape_solve::{HostFunctions, InputFunction, Settings, Simulator, Start};

use crate::{Outcome, error};

/// A compiled model with everything that is needed to run it.
///
/// Analyses make as many runs from it as they need. All values are in SI units.
#[derive(Clone)]
pub struct Experiment {
    /// The model, shared by all runs.
    pub model: Arc<CompiledModel>,
    /// How runs are computed.
    pub settings: Settings,
    /// How runs begin.
    pub start: Start,
    /// When runs end, in seconds.
    pub stop: f64,
    /// The host functions of the model, if it has any.
    pub hosts: Option<HostFunctions>,
    /// Inputs that are functions of time.
    pub inputs: Vec<(String, InputFunction)>,
    /// Values of adjustable parameters and inputs that differ from those in the
    /// model.
    pub values: Vec<(String, f64)>,
    /// Is called for every new run, to supply what each needs for itself, such
    /// as a [`Companion`](rustscape_solve::Companion). Such things have a memory
    /// that is not in the equations, so sensitivities come from pairs of runs.
    pub prepare: Option<Prepare>,
}

/// Completes a run that has not started yet.
pub type Prepare = Arc<dyn Fn(&mut Simulator) -> Outcome<()> + Send + Sync>;

/// Changes an adjustable parameter or an input.
pub(crate) fn set(run: &mut Simulator, name: &str, value: f64) -> Result<(), Diagnostic> {
    if run.model().runtime().inputs.contains_key(name) {
        run.set_input(name, value)
    } else {
        check_name(run.model(), name)?;
        run.set_parameter(name, value)
    }
}

/// Checks that something is an adjustable parameter or an input.
pub(crate) fn check_name(model: &CompiledModel, name: &str) -> Result<(), Diagnostic> {
    let adjustable = model.adjustable().iter().any(|(other, _)| other == name);
    if adjustable || model.runtime().inputs.contains_key(name) {
        return Ok(());
    }
    let message = error(format!("`{name}` is neither an adjustable parameter nor an input"));
    let Some(id) = model.model().parameter(name) else { return Err(message) };
    let parameter = &model.model().parameters[id.index()];
    Err(message
        .at(&parameter.origin, "declared here")
        .help("list it in the compiler options to make it adjustable"))
}

impl Experiment {
    /// Runs of a model with default settings from its own initial values. They
    /// end at once unless [`until`](Self::until) says otherwise.
    #[must_use]
    pub fn new(model: Arc<CompiledModel>) -> Self {
        Self {
            model,
            settings: Settings::default(),
            start: Start::Targets,
            stop: 0.0,
            hosts: None,
            inputs: Vec::new(),
            values: Vec::new(),
            prepare: None,
        }
    }

    /// Sets the end of runs, in seconds.
    #[must_use]
    pub fn until(mut self, stop: f64) -> Self {
        self.stop = stop;
        self
    }

    /// Sets an adjustable parameter or an input, in SI units.
    #[must_use]
    pub fn with(mut self, name: &str, value: f64) -> Self {
        self.values.push((name.to_owned(), value));
        self
    }

    /// Chooses how runs are computed.
    #[must_use]
    pub fn with_settings(mut self, settings: Settings) -> Self {
        self.settings = settings;
        self
    }

    /// Chooses how runs begin.
    #[must_use]
    pub fn from_start(mut self, start: Start) -> Self {
        self.start = start;
        self
    }

    /// Supplies the host functions of the model.
    #[must_use]
    pub fn with_hosts(mut self, hosts: HostFunctions) -> Self {
        self.hosts = Some(hosts);
        self
    }

    /// Lets a function of time supply an input.
    #[must_use]
    pub fn with_input(mut self, name: &str, function: InputFunction) -> Self {
        self.inputs.push((name.to_owned(), function));
        self
    }

    /// Prepares a run that has not started yet.
    ///
    /// # Errors
    ///
    /// Fails if the settings make no sense or a value names neither an
    /// adjustable parameter nor an input.
    pub fn simulator(&self) -> Outcome<Simulator> {
        let mut run = Simulator::new(Arc::clone(&self.model), self.settings.clone())?;
        if let Some(hosts) = &self.hosts {
            run.set_host_functions(Arc::clone(hosts));
        }
        for (name, function) in &self.inputs {
            run.set_input_function(name, function.clone()).map_err(|error| vec![error])?;
        }
        for (name, value) in &self.values {
            set(&mut run, name, *value).map_err(|error| vec![error])?;
        }
        if let Some(prepare) = &self.prepare {
            prepare(&mut run)?;
        }
        Ok(run)
    }

    pub(crate) fn check_stop(&self) -> Outcome<()> {
        if self.stop.is_finite() && self.stop >= 0.0 {
            return Ok(());
        }
        Err(vec![error(format!("a run cannot end at {} s", self.stop))])
    }
}
