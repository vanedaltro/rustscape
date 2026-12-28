//! What analyses need to know about the current moment of a run.

use std::sync::Arc;

use rustscape_compile::{Mode, System};
use rustscape_ir::{ExprId, Graph};

use crate::plan::Context;
use crate::simulator::{Settings, Simulator};
use crate::tape::Tape;

/// The current moment of a run: the values of everything that the equations
/// refer to, and which equations hold.
///
/// Compiled expressions number their variables by symbol and their parameters
/// by position in [`CompiledModel::adjustable`].
///
/// [`CompiledModel::adjustable`]: rustscape_compile::CompiledModel::adjustable
#[derive(Clone, Copy)]
pub struct Moment<'a> {
    run: &'a Simulator,
    system: &'a Arc<System>,
    mode: &'a Mode,
}

impl Simulator {
    /// The current moment, or `None` before the start.
    #[must_use]
    pub fn moment(&self) -> Option<Moment<'_>> {
        if !self.state.started {
            return None;
        }
        let (system, mode) = (self.state.system.as_ref()?, self.state.mode.as_ref()?);
        Some(Moment { run: self, system, mode })
    }

    /// Whether the values fit the inputs and parameters. They do not between a
    /// change of one of those and the next step.
    #[must_use]
    pub fn is_current(&self) -> bool {
        !self.state.disturbed
    }

    /// The settings of the run.
    #[must_use]
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// The current value of an adjustable parameter, in SI units.
    #[must_use]
    pub fn parameter(&self, name: &str) -> Option<f64> {
        let position = self.model.adjustable().iter().position(|(other, _)| other == name)?;
        self.state.parameters.get(position).copied()
    }

    /// The value of an input at the current time, in SI units. Unlike
    /// [`Simulator::value`], it is known before the start.
    #[must_use]
    pub fn input(&self, name: &str) -> Option<f64> {
        let symbol = self.model.runtime().inputs.get(name)?.index();
        let given = self.state.inputs.iter().find(|given| given.is(symbol))?;
        Some(self.given_now(given))
    }

    /// The inputs that somebody has given another value than that of the model, with
    /// this value in SI units. Those that follow a function are left out, since only a
    /// call of it would tell the value.
    #[must_use]
    pub fn changed_inputs(&self) -> Vec<(String, f64)> {
        let targets = self.targets();
        let first = |symbol| targets.iter().find(|own| own.symbol == symbol);
        let changed = |(name, id): (&String, &rustscape_compile::SymbolId)| {
            let given = self.state.inputs.iter().find(|given| given.is(id.index()))?;
            let value = (!given.follows_function()).then(|| self.given_now(given))?;
            let default = first(*id).map_or(0.0, |own| own.value);
            (value.to_bits() != default.to_bits()).then(|| (name.clone(), value))
        };
        self.model.runtime().inputs.iter().filter_map(changed).collect()
    }

    /// The position of a variable, input or derivative that the model uses
    /// among the symbols, such as `r.i` or `der(x)`.
    #[must_use]
    pub fn symbol(&self, name: &str) -> Option<usize> {
        self.symbol_named(name).map(rustscape_compile::SymbolId::index)
    }
}

impl<'a> Moment<'a> {
    /// The equations, reduced for solving, that hold now.
    #[must_use]
    pub fn system(&self) -> &'a Arc<System> {
        self.system
    }

    /// Which conditions that decide the structure are true.
    #[must_use]
    pub fn mode(&self) -> &'a Mode {
        self.mode
    }

    /// Values of all symbols of the current system, in SI units. The first are
    /// those of the compiled model.
    #[must_use]
    pub fn values(&self) -> &'a [f64] {
        &self.run.state.values
    }

    /// Values of the adjustable parameters.
    #[must_use]
    pub fn parameters(&self) -> &'a [f64] {
        &self.run.state.parameters
    }

    /// Evaluates scalar expressions of a graph whose variables are symbols and
    /// whose parameters are the adjustable ones.
    ///
    /// # Panics
    ///
    /// Panics if the expressions refer to a symbol or parameter that does not
    /// exist, or contain array operations.
    #[must_use]
    pub fn evaluate(&self, graph: &Graph, roots: &[ExprId]) -> Vec<f64> {
        let (symbols, parameters) = (self.values().len(), self.parameters().len());
        let tape = Tape::new(graph, roots, symbols, parameters, &[]);
        let context = Context { fixed: &[], ..self.run.context() };
        context.run(&tape, self.values())
    }
}
