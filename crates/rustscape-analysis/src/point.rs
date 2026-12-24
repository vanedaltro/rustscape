//! Static operating points and how well they satisfy the equations.

use std::fmt;

use rustscape_compile::SymbolKind;
use rustscape_ir::Origin;
use rustscape_solve::{Analysis, Moment, Simulator, Start, Trim};
use rustscape_units::Unit;

use crate::gradient::{Atom, gradients};
use crate::names::{Channel, channel};
use crate::{Experiment, Outcome, error};

/// How well one scalar equation is satisfied.
#[derive(Debug, Clone, PartialEq)]
pub struct EquationReport {
    /// The component that the equation belongs to.
    pub component: String,
    /// The equation, unless it is too long, or what it belongs to.
    pub text: String,
    /// The element, for an equation between arrays.
    pub element: usize,
    /// Where it was written.
    pub origin: Origin,
    /// The difference of both sides, in SI units.
    pub error: f64,
    /// The same relative to the terms of the equation.
    pub relative_error: f64,
    /// Whether the relative error is within the tolerance of the run.
    pub satisfied: bool,
}

/// How far a state is from rest.
#[derive(Debug, Clone, PartialEq)]
pub struct RateReport {
    /// The state.
    pub name: String,
    /// Its SI unit. The rate is in that unit for each second.
    pub unit: Unit,
    /// Its time derivative.
    pub rate: f64,
}

/// How well a point satisfies the equations of a model.
#[derive(Debug, Clone, PartialEq)]
pub struct PointReport {
    /// Every scalar equation that holds in the current mode, in the order of
    /// the model.
    pub equations: Vec<EquationReport>,
    /// The time derivatives of all states. They are zero at rest.
    pub rates: Vec<RateReport>,
}

impl PointReport {
    /// Whether every equation is satisfied.
    #[must_use]
    pub fn is_satisfied(&self) -> bool {
        self.equations.iter().all(|equation| equation.satisfied)
    }

    /// The equation with the largest relative error.
    #[must_use]
    pub fn worst(&self) -> Option<&EquationReport> {
        let larger = |a: &&EquationReport, b: &&EquationReport| {
            a.relative_error.total_cmp(&b.relative_error)
        };
        self.equations.iter().max_by(larger)
    }
}

impl fmt::Display for PointReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for equation in &self.equations {
            let state = if equation.satisfied { "satisfied" } else { "NOT satisfied" };
            let EquationReport { component, text, error, relative_error, .. } = equation;
            writeln!(f, "{component}: {text}: {state}, error {error:e} ({relative_error:.1e})")?;
        }
        for RateReport { name, rate, .. } in &self.rates {
            writeln!(f, "{name} changes by {rate:e} per second")?;
        }
        Ok(())
    }
}

/// A static solution of a model.
pub struct OperatingPoint {
    /// A run that stands at the point. It can be continued or linearised, and
    /// has the values of all variables, inputs and parameters.
    pub run: Simulator,
    /// How well the equations are satisfied.
    pub report: PointReport,
}

impl OperatingPoint {
    /// The value of a variable, input or adjustable parameter, in SI units.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.run.value(name).or_else(|| self.run.parameter(name))
    }
}

/// Finds values at which every state of a model rests.
///
/// The settings, host functions and values of the experiment are used; how it
/// starts and stops is not. Models that ask are told that this is an operating
/// point. What they do at the end happens only with [`Simulator::finish`].
///
/// # Errors
///
/// Fails if the experiment is not valid or no such values were found.
pub fn operating_point(experiment: &Experiment) -> Outcome<OperatingPoint> {
    let mut run = experiment.simulator()?;
    run.set_analysis(Analysis::OperatingPoint);
    run.start(&Start::Steady)?;
    let report = report(&run)?;
    Ok(OperatingPoint { run, report })
}

/// Finds an operating point like [`operating_point`], but for an analysis of
/// small signals or noise around it. This makes a difference only for models that
/// ask for the kind of analysis: they first see its operating point, then the
/// analysis itself.
///
/// # Errors
///
/// Fails like [`operating_point`].
pub fn small_signal_point(experiment: &Experiment, analysis: Analysis) -> Outcome<OperatingPoint> {
    let mut run = experiment.simulator()?;
    run.set_analysis(analysis);
    run.start(&Start::Steady)?;
    let report = report(&run)?;
    run.enter_small_signals()?;
    Ok(OperatingPoint { run, report })
}

/// Finds inputs and parameters that hold a model in a wanted condition.
///
/// # Errors
///
/// Fails like [`operating_point`], and also if the request names something
/// unknown, has different numbers of fixed and free quantities, or cannot be
/// met. The message says what cannot be held and why.
pub fn trim(experiment: &Experiment, request: &Trim) -> Outcome<OperatingPoint> {
    let mut run = experiment.simulator()?;
    run.trim(request)?;
    let report = report(&run)?;
    Ok(OperatingPoint { run, report })
}

/// The current moment of a run, or an explanation that there is none.
pub(crate) fn moment(run: &Simulator) -> Outcome<Moment<'_>> {
    run.moment()
        .ok_or_else(|| vec![error("the run has not started").help("start it or advance it first")])
}

/// Checks how well the current values of a run satisfy every equation.
///
/// # Errors
///
/// Fails if the run has not started or an equation is too large to
/// differentiate.
pub fn report(run: &Simulator) -> Outcome<PointReport> {
    let moment = moment(run)?;
    let (compiled, values) = (run.model(), moment.values());
    let model = compiled.model();
    let (graph, roots) = compiled.equations(moment.mode());
    let sources = compiled.sources(moment.mode());
    let is_symbol = |atom| matches!(atom, Atom::Symbol(_));
    let found = gradients(&moment, &graph, &roots, &model.hosts, is_symbol);
    run.check_host()?;
    let found = found?;
    let tolerance = run.settings().relative_tolerance.max(1e-12);

    let mut equations: Vec<EquationReport> = Vec::new();
    let mut last = None;
    for ((source, value), slopes) in sources.iter().zip(&found.values).zip(&found.slopes) {
        let mut symbols = Vec::new();
        let mut size = f64::MIN_POSITIVE;
        for (atom, slope) in slopes {
            let Atom::Symbol(symbol) = *atom else { continue };
            symbols.push(symbol);
            let typical = compiled.scaling(compiled.symbol_at(symbol)).0;
            size += slope.abs() * (values[symbol].abs() + typical);
        }
        let element = match (last, equations.last()) {
            (Some(last), Some(before)) if source.is_some() && last == *source => before.element + 1,
            _ => 0,
        };
        last = Some(*source);
        let (component, text, origin) = describe(run, *source, &symbols);
        let relative_error = value.abs() / size;
        equations.push(EquationReport {
            component,
            text,
            element,
            origin,
            error: *value,
            relative_error,
            satisfied: relative_error <= tolerance,
        });
    }

    let system = moment.system();
    let rate = |state: &rustscape_compile::State| {
        let Channel { name, unit } = channel(system, model, state.symbol);
        RateReport { name, unit, rate: values[state.derivative.index()] }
    };
    Ok(PointReport { equations, rates: system.states().iter().map(rate).collect() })
}

/// The name of a component, or that of the model for the outermost one.
fn owner(run: &Simulator, name: &str) -> String {
    if name.is_empty() { run.model().model().name.clone() } else { name.to_owned() }
}

/// The component, text and place of an equation. One without a source belongs to
/// an operator, such as an integral, and is described by its symbols.
pub(crate) fn describe(
    run: &Simulator,
    source: Option<usize>,
    symbols: &[usize],
) -> (String, String, Origin) {
    let compiled = run.model();
    let model = compiled.model();
    if let Some(equation) = source.and_then(|source| model.equations.get(source)) {
        let text = model.equation_text(equation);
        let text = text.unwrap_or_else(|| "a long equation".to_owned());
        return (owner(run, &equation.owner), text, equation.origin.clone());
    }
    let names: Vec<String> =
        symbols.iter().map(|s| format!("`{}`", compiled.name(compiled.symbol_at(*s)))).collect();
    let text = format!("operator between {}", names.join(", "));
    let own = symbols.iter().map(|symbol| compiled.symbol_info(compiled.symbol_at(*symbol)));
    let own = own.min_by_key(|symbol| symbol.kind != SymbolKind::Unknown);
    let origin = own.map_or_else(
        || Origin::Generated { reason: model.name.clone(), from: Vec::new() },
        |symbol| model.variables[symbol.variable.index()].origin.clone(),
    );
    (owner(run, ""), text, origin)
}
