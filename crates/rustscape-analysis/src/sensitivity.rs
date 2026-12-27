//! How variables along a run depend on parameters.

use rustscape_compile::CompiledModel;
use rustscape_ir::{Diagnostic, ExprId, Op, Trigger};
use rustscape_solve::Simulator;

use crate::experiment::{check_name, set};
use crate::linear::{parameter_channel, symbol_channel};
use crate::matrix::Matrix;
use crate::names::Channel;
use crate::{Experiment, Outcome, error, warning};

/// Relative change of a parameter where pairs of runs are compared.
const CHANGE: f64 = 1e-4;

/// Variables at chosen times and their derivatives by parameters.
#[derive(Debug, Clone, PartialEq)]
pub struct Sensitivities {
    /// The times in seconds.
    pub times: Vec<f64>,
    /// The variables.
    pub outputs: Vec<Channel>,
    /// The parameters and inputs.
    pub parameters: Vec<Channel>,
    /// For each time, the value of each variable in SI units.
    pub values: Vec<Vec<f64>>,
    /// For each time, the derivative of each variable (row) by each parameter
    /// (column), in SI units.
    pub slopes: Vec<Matrix>,
    /// What to know about the run and the derivatives.
    pub warnings: Vec<Diagnostic>,
}

impl Sensitivities {
    /// The derivative of a variable by a parameter at every time, or nothing if
    /// one of them was not asked for.
    #[must_use]
    pub fn of(&self, output: &str, parameter: &str) -> Vec<f64> {
        let position = |list: &[Channel], name: &str| list.iter().position(|own| own.name == name);
        match (position(&self.outputs, output), position(&self.parameters, parameter)) {
            (Some(row), Some(column)) => {
                self.slopes.iter().map(|matrix| matrix[(row, column)]).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// Computes how variables along a run depend on adjustable parameters and
/// inputs. An input is moved by a constant amount during the whole run.
///
/// The derivatives are integrated together with the model and share its error
/// control. They include that initial values depend on parameters, and that
/// events happen earlier or later. Times are in seconds from the start and must
/// not decrease; the `stop` of the experiment is not used.
///
/// Models with delays, ramps or rate limits remember their past, and timers whose
/// time can change move without a condition that shows it. For those, the
/// derivatives come from pairs of precise runs with slightly different
/// parameters, and a warning says so.
///
/// # Errors
///
/// Fails if a name is unknown, the times are not in order, or a run fails.
pub fn sensitivities(
    experiment: &Experiment,
    outputs: &[&str],
    parameters: &[&str],
    times: &[f64],
) -> Outcome<Sensitivities> {
    let model = &experiment.model;
    let mut errors: Vec<Diagnostic> =
        parameters.iter().filter_map(|name| check_name(model, name).err()).collect();
    errors.extend(outputs.iter().filter_map(|name| output_channel(experiment, name).err()));
    let mut last = 0.0;
    for time in times {
        if !(time.is_finite() && *time >= last) {
            errors.push(error(format!("the time {time} s is not in order after {last} s")));
            break;
        }
        last = *time;
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let own = Request { experiment, outputs, parameters, times };
    let (values, slopes, warnings) =
        if remembers(experiment) { own.compare_runs()? } else { own.follow()? };
    let output = |name: &&str| output_channel(experiment, name).map_err(|error| vec![error]);
    Ok(Sensitivities {
        times: times.to_vec(),
        outputs: outputs.iter().map(output).collect::<Outcome<_>>()?,
        parameters: parameters.iter().map(|name| input_channel(model, name)).collect(),
        values,
        slopes,
        warnings,
    })
}

/// Whether runs have a memory that is not differentiated, so that pairs of them
/// must be compared.
pub(crate) fn remembers(experiment: &Experiment) -> bool {
    let runtime = experiment.model.runtime();
    !runtime.delays.is_empty()
        || !runtime.ramps.is_empty()
        || !runtime.slews.is_empty()
        || runtime.events.iter().any(|event| has_moving_timer(&experiment.model, &event.trigger))
        || experiment.prepare.is_some()
}

/// Whether the time of a timer depends on anything but the time of the run.
fn has_moving_timer(model: &CompiledModel, trigger: &Trigger) -> bool {
    let graph = model.graph();
    let moves = |root: ExprId| {
        let mut all = graph.reachable(&[root]).into_iter();
        all.any(|id| graph.op(id).is_atom() && !matches!(graph.op(id), Op::Constant(_) | Op::Time))
    };
    match trigger {
        Trigger::Timer(first, period) => moves(*first) || period.is_some_and(moves),
        Trigger::Any(items) | Trigger::All(items) => {
            items.iter().any(|item| has_moving_timer(model, item))
        }
        Trigger::While(trigger, _) => has_moving_timer(model, trigger),
        Trigger::Unless(yes, no) => has_moving_timer(model, yes) || has_moving_timer(model, no),
        _ => false,
    }
}

/// What to know about derivatives from pairs of runs.
pub(crate) fn from_pairs() -> Diagnostic {
    warning("sensitivities of this model come from pairs of slightly different runs").help(
        "it has delays, ramps, rate limits, timers whose time can change or simulation units, whose \
         memory is not differentiated",
    )
}

/// The same experiment with smaller tolerances for a run to a time, whose longest
/// step does not depend on where the run is looked at.
pub(crate) fn precise(experiment: &Experiment, precision: f64, stop: Option<f64>) -> Experiment {
    let mut experiment = experiment.clone();
    let settings = &mut experiment.settings;
    settings.relative_tolerance *= precision;
    settings.absolute_tolerance *= precision;
    if let Some(stop) = stop.filter(|stop| *stop > 0.0) {
        settings.max_step.get_or_insert(stop / 50.0);
    }
    experiment
}

/// By how much a parameter or input changes where pairs of runs are compared.
pub(crate) fn small_change(run: &Simulator, name: &str) -> f64 {
    let model = run.model();
    CHANGE * typical(current(run, name), &input_channel(model, name), model)
}

/// Moves a parameter, or an input during the whole run.
pub(crate) fn shift(run: &mut Simulator, name: &str, step: f64) -> Result<(), Diagnostic> {
    if let Some(function) = run.input_function(name).cloned() {
        return run.set_input_function(name, function.shifted(step));
    }
    let value = current(run, name) + step;
    set(run, name, value)
}

/// The name and unit of a variable.
pub(crate) fn output_channel(experiment: &Experiment, name: &str) -> Result<Channel, Diagnostic> {
    let model = &experiment.model;
    let mut symbols = (0..model.symbol_count()).filter(|k| model.name(model.symbol_at(*k)) == name);
    let symbol = symbols.next().ok_or_else(|| {
        error(format!("there is no variable `{name}`"))
            .help("only derivatives that the equations contain can be named")
    })?;
    Ok(symbol_channel(model, symbol))
}

/// The name and unit of an input or adjustable parameter.
pub(crate) fn input_channel(model: &CompiledModel, name: &str) -> Channel {
    match model.runtime().inputs.get(name) {
        Some(symbol) => symbol_channel(model, symbol.index()),
        None => parameter_channel(model, name),
    }
}

/// The current value of an input or adjustable parameter.
pub(crate) fn current(run: &Simulator, name: &str) -> f64 {
    run.input(name).or_else(|| run.parameter(name)).unwrap_or(0.0)
}

/// Typical size of a parameter with a value.
pub(crate) fn typical(value: f64, channel: &Channel, model: &CompiledModel) -> f64 {
    if value != 0.0 {
        return value.abs();
    }
    let model = model.model();
    let unit = model.parameter(&channel.name).map(|id| &model.parameters[id.index()].unit);
    let own = model.variable(&channel.name).map(|id| &model.variables[id.index()].unit);
    unit.or(own).map_or(1.0, rustscape_units::Unit::scale)
}

type Found = (Vec<Vec<f64>>, Vec<Matrix>, Vec<Diagnostic>);

struct Request<'a> {
    experiment: &'a Experiment,
    outputs: &'a [&'a str],
    parameters: &'a [&'a str],
    times: &'a [f64],
}

impl Request<'_> {
    /// A run whose longest step does not depend on how close the times are.
    fn prepare(&self, precision: f64) -> Outcome<Simulator> {
        precise(self.experiment, precision, self.times.last().copied()).simulator()
    }

    /// Starts a run and visits all times.
    fn visit(&self, run: &mut Simulator, mut read: impl FnMut(&Simulator)) -> Outcome<()> {
        run.start(&self.experiment.start)?;
        for time in self.times {
            run.advance(*time)?;
            read(run);
        }
        Ok(())
    }

    fn row(&self, run: &Simulator) -> Vec<f64> {
        self.outputs.iter().map(|name| run.value(name).unwrap_or(f64::NAN)).collect()
    }

    fn follow(&self) -> Outcome<Found> {
        let mut run = self.prepare(1.0)?;
        run.follow_sensitivities(self.parameters)?;
        let (mut values, mut slopes) = (Vec::new(), Vec::new());
        self.visit(&mut run, |run| {
            values.push(self.row(run));
            let mut matrix = Matrix::zeros(self.outputs.len(), self.parameters.len());
            for (row, output) in self.outputs.iter().enumerate() {
                for (column, parameter) in self.parameters.iter().enumerate() {
                    let slope = run.sensitivity(output, parameter);
                    matrix[(row, column)] = slope.unwrap_or(f64::NAN);
                }
            }
            slopes.push(matrix);
        })?;
        Ok((values, slopes, run.warnings().to_vec()))
    }

    /// Compares pairs of precise runs.
    fn compare_runs(&self) -> Outcome<Found> {
        let table = |changed: Option<(&str, f64)>| -> Outcome<(Vec<Vec<f64>>, Vec<Diagnostic>)> {
            let mut run = self.prepare(if changed.is_some() { 1e-3 } else { 1.0 })?;
            if let Some((name, step)) = changed {
                shift(&mut run, name, step).map_err(|error| vec![error])?;
            }
            let mut values = Vec::new();
            self.visit(&mut run, |run| values.push(self.row(run)))?;
            Ok((values, run.warnings().to_vec()))
        };
        let (values, mut warnings) = table(None)?;
        let mut slopes =
            vec![Matrix::zeros(self.outputs.len(), self.parameters.len()); self.times.len()];
        let run = self.prepare(1.0)?;
        for (column, name) in self.parameters.iter().enumerate() {
            let step = small_change(&run, name);
            let (above, _) = table(Some((name, step)))?;
            let (below, _) = table(Some((name, -step)))?;
            for ((matrix, above), below) in slopes.iter_mut().zip(above).zip(below) {
                for (row, (above, below)) in above.iter().zip(below).enumerate() {
                    matrix[(row, column)] = (above - below) / (2.0 * step);
                }
            }
        }
        warnings.push(from_pairs());
        Ok((values, slopes, warnings))
    }
}
