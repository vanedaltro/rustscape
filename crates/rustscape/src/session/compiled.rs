//! Compiled models and what is in them.

use std::sync::{Arc, OnceLock};

use super::project::Source;
use super::{Error, Options, Outcome, Simulation, quantity};
use crate::analysis::si_unit;
use crate::diagram::Diagram;
use crate::results::EnergyMeter;
use crate::solver::{Settings, Simulator, Start};
use crate::units::Unit;
use crate::{Diagnostic, compiler};

/// The name and unit of a variable, input or parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Channel {
    /// Full hierarchical name.
    pub name: String,
    /// The unit it was declared with.
    pub unit: String,
    /// The SI unit, in which all numbers without a unit are.
    pub si_unit: String,
}

impl Channel {
    pub(super) fn new(name: &str, unit: &Unit) -> Self {
        let si_unit = si_unit(unit, 0).to_string();
        Self { name: name.to_owned(), unit: unit.to_string(), si_unit }
    }
}

/// A function that the program must supply.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Signature {
    /// Its name.
    pub name: String,
    /// The SI units of its arguments.
    pub arguments: Vec<String>,
    /// The SI unit of its result.
    pub result: String,
}

#[derive(Debug)]
struct Shared {
    compiled: Arc<compiler::CompiledModel>,
    source: Arc<Source>,
    /// One for all runs, so that a snapshot fits every one of them.
    meter: OnceLock<EnergyMeter>,
}

/// A model prepared for running.
///
/// A copy is cheap and shares everything. It can be used by several threads at
/// once, and simulations keep what they need of it.
#[derive(Debug, Clone)]
pub struct CompiledModel(Arc<Shared>);

impl CompiledModel {
    pub(super) fn new(compiled: compiler::CompiledModel, source: Arc<Source>) -> Self {
        Self(Arc::new(Shared { compiled: compiled.into(), source, meter: OnceLock::new() }))
    }

    /// The model for functions of the compiler and the solver.
    #[must_use]
    pub fn inner(&self) -> &Arc<compiler::CompiledModel> {
        &self.0.compiled
    }

    /// Adds the lines of the model to errors of [`compiler`], [`crate::solver`] or
    /// [`crate::realtime`] that came from [`CompiledModel::inner`].
    #[must_use]
    pub fn explain(&self, errors: Vec<Diagnostic>) -> Error {
        self.source().explain(errors)
    }

    pub(super) fn source(&self) -> &Source {
        &self.0.source
    }

    /// How runs of this model begin: with the initial values of a model in Scape,
    /// and at the operating point of a program in Verilog-A.
    #[must_use]
    pub fn start(&self) -> &Start {
        self.source().start()
    }

    pub(super) fn meter(&self) -> &EnergyMeter {
        self.0.meter.get_or_init(|| EnergyMeter::new(&self.0.compiled))
    }

    pub(super) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The number of unknowns before any event has changed the equations.
    pub(super) fn unknowns(&self) -> usize {
        let inner = self.inner();
        inner.system(&inner.mode(|_, _| false)).map_or(0, |system| system.unknowns().len())
    }

    /// The name of the component.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.compiled.model().name
    }

    /// The parts of the model and the connections between them, like
    /// [`Model::diagram`](super::Model::diagram).
    ///
    /// # Errors
    ///
    /// Fails like [`Model::diagram`](super::Model::diagram).
    pub fn diagram(&self, levels: usize) -> Outcome<Diagram> {
        self.source().diagram(self.name(), levels)
    }

    /// The inputs, which a run or a function supplies.
    #[must_use]
    pub fn inputs(&self) -> Vec<Channel> {
        self.channels(self.0.compiled.runtime().inputs.keys())
    }

    /// The parameters that can change without compiling again.
    #[must_use]
    pub fn parameters(&self) -> Vec<Channel> {
        self.channels(self.0.compiled.adjustable().iter().map(|(name, _)| name))
    }

    fn channels<'a>(&self, names: impl Iterator<Item = &'a String>) -> Vec<Channel> {
        names.filter_map(|name| Some(Channel::new(name, &self.unit(name)?))).collect()
    }

    /// Everything that a run computes: variables, inputs, and the derivatives
    /// that the model uses, such as `der(x)`.
    #[must_use]
    pub fn variables(&self) -> Vec<Channel> {
        let compiled = &self.0.compiled;
        let symbols = (0..compiled.symbol_count()).map(|k| compiled.symbol_at(k));
        let named = symbols.map(|id| (compiled.name(id), self.symbol_unit(id)));
        // Names with `#` are internal.
        let shown = named.filter(|(name, _)| !name.contains('#'));
        shown.map(|(name, unit)| Channel::new(&name, &unit)).collect()
    }

    /// The functions that the program must supply. Those of simulation units
    /// and compiled models are not among them.
    #[must_use]
    pub fn functions(&self) -> Vec<Signature> {
        let text = |unit: &Unit| si_unit(unit, 0).to_string();
        let hosts = self.0.compiled.model().hosts.iter().enumerate();
        hosts
            .filter(|(k, _)| !self.source().units().supplies(*k))
            .map(|(_, host)| host)
            .map(|host| Signature {
                name: host.name.clone(),
                arguments: host.arguments.iter().map(text).collect(),
                result: text(&host.result),
            })
            .collect()
    }

    fn symbol_unit(&self, id: compiler::SymbolId) -> Unit {
        let symbol = self.0.compiled.symbol_info(id);
        let own = &self.0.compiled.model().variables[symbol.variable.index()].unit;
        if symbol.order == 0 { own.clone() } else { si_unit(own, symbol.order) }
    }

    pub(super) fn unit_at(&self, symbol: usize) -> Unit {
        self.symbol_unit(self.0.compiled.symbol_at(symbol))
    }

    /// The declared unit of a variable, input or parameter.
    pub(super) fn unit(&self, name: &str) -> Option<Unit> {
        let compiled = &self.0.compiled;
        let model = compiled.model();
        if compiled.adjustable().iter().any(|(own, _)| own == name) {
            let id = model.parameter(name)?;
            return Some(model.parameters[id.index()].unit.clone());
        }
        if let Some(id) = compiled.runtime().inputs.get(name) {
            return Some(self.symbol_unit(*id));
        }
        let mut symbols = (0..compiled.symbol_count()).map(|k| compiled.symbol_at(k));
        symbols.find(|id| compiled.name(*id) == name).map(|id| self.symbol_unit(id))
    }

    pub(super) fn known_unit(&self, name: &str) -> Result<Unit, Diagnostic> {
        self.unit(name).ok_or_else(|| {
            let text = format!("there is no variable, input or adjustable parameter `{name}`");
            let message = Diagnostic::error("unknown-name", text);
            let divided = self
                .0
                .compiled
                .phasors()
                .is_some_and(|phasors| phasors.parts().any(|part| part.name == name));
            if divided {
                let text = format!("with phasors, it consists of parts such as `{name}.re`");
                return message.help(text);
            }
            match self.0.compiled.model().parameter(name) {
                Some(_) => message.help("name the parameter as adjustable when compiling"),
                None => message.help("only derivatives that the equations contain can be named"),
            }
        })
    }

    /// Converts a value of something in the model from a unit to SI units.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name or the unit does not fit.
    pub fn to_si(&self, name: &str, value: f64, unit: &str) -> Outcome<f64> {
        Ok(quantity::to_si(name, &self.known_unit(name)?, value, Some(unit))?)
    }

    /// Converts a value of something in the model from SI units to a unit.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name or the unit does not fit.
    pub fn from_si(&self, name: &str, value: f64, unit: &str) -> Outcome<f64> {
        Ok(quantity::from_si(name, &self.known_unit(name)?, value, Some(unit))?)
    }

    /// Looks for mistakes that show only when the equations are solved, such as
    /// missing ones, by solving for the start of a run. Returns warnings.
    ///
    /// # Errors
    ///
    /// Fails if a run could not start.
    pub fn check(&self) -> Outcome<Vec<Diagnostic>> {
        let explain = |errors: Vec<Diagnostic>| self.source().explain(errors);
        let run = Simulator::new(Arc::clone(&self.0.compiled), Settings::default());
        let mut run = run.map_err(explain)?;
        if self.functions().is_empty() && !self.source().units().is_empty() {
            self.source().units().attach(&mut run, None);
        }
        run.start(self.start()).map_err(explain)?;
        let warnings = run.warnings().iter();
        Ok(warnings.map(|message| self.source().with_line(message.clone())).collect())
    }

    /// Prepares a run. Nothing is computed until it starts.
    ///
    /// # Errors
    ///
    /// Fails if an option makes no sense or a pattern matches nothing.
    pub fn simulate(&self, options: &Options) -> Outcome<Simulation> {
        Simulation::new(self, options)
    }
}
