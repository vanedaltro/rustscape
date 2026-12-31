//! Analyses that begin from a simulation.

use std::ops::ControlFlow;

use super::{Channel, CompiledModel, Error, Options, Outcome, Results, Simulation, UnitKind};
use crate::Diagnostic;
use crate::analysis::{
    self, Analysis, Completion, Design, FitOptions, FitProgress, MOST_STATES, Measurement,
    NoiseSource, Pattern, Progress, Residual, Stop, Trial, Trim, Unknown,
};
use crate::solver::{Progress as Ended, Start};

/// How well one equation is satisfied at a point.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct EquationCheck {
    /// The component that the equation belongs to.
    pub component: String,
    /// The equation, unless it is too long, or what it belongs to.
    pub text: String,
    /// The difference of both sides, in SI units.
    pub error: f64,
    /// The same relative to the terms of the equation.
    pub relative_error: f64,
    /// Whether this is within the tolerance of the run.
    pub satisfied: bool,
}

/// A name with a value in its SI unit.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Quantity {
    /// The name.
    pub name: String,
    /// The SI unit.
    pub unit: String,
    /// The value.
    pub value: f64,
}

/// A static solution of a model.
#[derive(Debug)]
#[non_exhaustive]
pub struct OperatingPoint {
    /// A run that stands at the point. It has the values of everything, and can
    /// be continued or linearised.
    pub simulation: Simulation,
    /// Whether every equation is satisfied.
    pub satisfied: bool,
    /// Every equation that holds at the point.
    pub equations: Vec<EquationCheck>,
    /// The states with their rates of change for each second. They are zero at
    /// rest. The unit is that of the state.
    pub rates: Vec<Quantity>,
}

/// A matrix, stored row by row.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Matrix {
    /// Number of rows.
    pub rows: usize,
    /// Number of columns.
    pub columns: usize,
    /// All entries, one row after another.
    pub values: Vec<f64>,
}

impl From<&analysis::Matrix> for Matrix {
    fn from(matrix: &analysis::Matrix) -> Self {
        let (rows, columns) = (matrix.rows(), matrix.columns());
        let values = (0..rows).flat_map(|row| matrix.row(row).iter().copied()).collect();
        Self { rows, columns, values }
    }
}

impl Matrix {
    /// An entry, if it exists.
    #[must_use]
    pub fn get(&self, row: usize, column: usize) -> Option<f64> {
        let inside = row < self.rows && column < self.columns;
        inside.then(|| self.values.get(row * self.columns + column).copied()).flatten()
    }
}

/// A linear model with as few states as possible, in SI units:
///
/// ```text
/// dx/dt = A x + B u
///     y = C x + D u
/// ```
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StateSpace {
    /// The states `x`.
    pub states: Vec<Channel>,
    /// The inputs `u`.
    pub inputs: Vec<Channel>,
    /// The outputs `y`.
    pub outputs: Vec<Channel>,
    /// How states change with states.
    pub a: Matrix,
    /// How states change with inputs.
    pub b: Matrix,
    /// How outputs depend on states.
    pub c: Matrix,
    /// How outputs depend directly on inputs.
    pub d: Matrix,
}

/// A linear model with all variables of the equations, in SI units:
///
/// ```text
/// E dx/dt = A x + B u
///       y = C x + D u
/// ```
///
/// `E` is singular if there are algebraic equations. This form exists also
/// where [`Linear::state_space`] finds none.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Descriptor {
    /// The variables `x`.
    pub variables: Vec<Channel>,
    /// The inputs `u`.
    pub inputs: Vec<Channel>,
    /// The outputs `y`.
    pub outputs: Vec<Channel>,
    /// Factors of the rates of change.
    pub e: Matrix,
    /// Factors of the variables in the equations.
    pub a: Matrix,
    /// Factors of the inputs in the equations.
    pub b: Matrix,
    /// Factors of the variables in the outputs.
    pub c: Matrix,
    /// Factors of the inputs in the outputs.
    pub d: Matrix,
}

/// The density of noise at an output, for positive frequencies only.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct NoiseSpectrum {
    /// The frequencies in Hz.
    pub frequencies: Vec<f64>,
    /// Where the noise is observed.
    pub output: Channel,
    /// Where equivalent noise would have to enter, if this was asked for.
    pub input: Option<Channel>,
    /// The density at each frequency, in the square of the SI unit of the output
    /// for each hertz.
    pub density: Vec<f64>,
    /// The density at the input that would cause that of the output, in the
    /// square of its SI unit for each hertz. It is infinite where the input has
    /// no effect.
    pub input_density: Option<Vec<f64>>,
    /// All sources. Those of one component with the same label count as one.
    pub sources: Vec<NoiseSource>,
    /// What each source (row) adds to the density at each frequency (column).
    pub contributions: Matrix,
}

/// Noise at an output over a band of frequencies.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct NoiseTotal {
    /// The begin and the end of the band in Hz.
    pub band: (f64, f64),
    /// Where the noise is observed.
    pub output: Channel,
    /// The root of the mean square of all noise, in the SI unit of the output.
    pub rms: f64,
    /// The mean square of all noise, in the square of this unit.
    pub power: f64,
    /// All sources. Those of one component with the same label count as one.
    pub sources: Vec<NoiseSource>,
    /// The mean square that each source causes. Their sum is `power`.
    pub powers: Vec<f64>,
}

/// The response of one output to one input over a range of frequencies.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FrequencyResponse {
    /// The frequencies in Hz.
    pub frequencies: Vec<f64>,
    /// The real part of the ratio of both amplitudes, in SI units.
    pub real: Vec<f64>,
    /// The imaginary part.
    pub imaginary: Vec<f64>,
    /// The size of the ratio in decibels.
    pub gain_db: Vec<f64>,
    /// How far the output is ahead, in degrees, without jumps by whole turns.
    pub phase: Vec<f64>,
}

/// How small changes of outputs follow small changes of inputs.
#[derive(Debug, Clone)]
pub struct Linear {
    linear: analysis::Linear,
    model: CompiledModel,
}

fn channels(list: &[analysis::Channel]) -> Vec<Channel> {
    list.iter().map(channel).collect()
}

/// Reads the name of what a point is needed for: `operating-point`, `transient`,
/// `frequency` or `noise`.
///
/// # Errors
///
/// Fails for any other text.
pub fn analysis_kind(name: &str) -> Outcome<Analysis> {
    Ok(match name {
        "operating-point" => Analysis::OperatingPoint,
        "transient" => Analysis::Transient,
        "frequency" => Analysis::Frequency,
        "noise" => Analysis::Noise,
        _ => {
            let text = format!("`{name}` is not a kind of analysis");
            let help = "these are `operating-point`, `transient`, `frequency` and `noise`";
            return Err(Diagnostic::error("invalid-setting", text).help(help).into());
        }
    })
}

fn channel(own: &analysis::Channel) -> Channel {
    Channel::new(&own.name, &own.unit)
}

impl Linear {
    /// The linear model for functions of the engine, with the matrices of the
    /// form that always exists.
    #[must_use]
    pub fn inner(&self) -> &analysis::Linear {
        &self.linear
    }

    /// What to know about the point, such as conditions on their threshold.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.linear.warnings
    }

    fn explain(&self, errors: Vec<Diagnostic>) -> Error {
        self.model.source().explain(errors)
    }

    /// The matrices of the smallest form.
    ///
    /// # Errors
    ///
    /// Fails if there is none, for example because an output needs the rate of
    /// change of an input.
    pub fn state_space(&self) -> Outcome<StateSpace> {
        let space = self.linear.state_space().map_err(|errors| self.explain(errors))?;
        Ok(StateSpace {
            states: channels(&space.states),
            inputs: channels(&space.inputs),
            outputs: channels(&space.outputs),
            a: (&space.a).into(),
            b: (&space.b).into(),
            c: (&space.c).into(),
            d: (&space.d).into(),
        })
    }

    /// The matrices with all variables of the equations.
    ///
    /// # Errors
    ///
    /// Fails if a signal is delayed, which these matrices cannot express, and
    /// above [`MOST_STATES`] variables. [`inner`](Self::inner) has both, with
    /// matrices that leave out zeros.
    pub fn descriptor(&self) -> Outcome<Descriptor> {
        let own = &self.linear;
        if !own.delays.is_empty() {
            let text = "matrices cannot express the delayed signals of this model";
            let help = "`frequency_response` takes them into account";
            return Err(Diagnostic::error("invalid-request", text).help(help).into());
        }
        let count = own.variables.len();
        if count > MOST_STATES {
            let text = format!("matrices for {count} variables would be too large");
            let help = format!("there can be {MOST_STATES}; `state_space` has fewer states");
            return Err(Diagnostic::error("too-large", text).help(help).into());
        }
        let dense = |matrix: &analysis::SparseMatrix| Matrix::from(&matrix.to_dense());
        Ok(Descriptor {
            variables: channels(&own.variables),
            inputs: channels(&own.inputs),
            outputs: channels(&own.outputs),
            e: dense(&own.e),
            a: dense(&own.a),
            b: dense(&own.b),
            c: dense(&own.c),
            d: dense(&own.d),
        })
    }

    /// The poles in radians per second, as real and imaginary parts.
    ///
    /// # Errors
    ///
    /// Fails if they cannot be computed, as for a model with delays.
    pub fn poles(&self) -> Outcome<Vec<(f64, f64)>> {
        let poles = self.linear.poles().map_err(|errors| self.explain(errors))?;
        Ok(poles.iter().map(|pole| (pole.re, pole.im)).collect())
    }

    /// The zeros from an input to an output in radians per second, as real and
    /// imaginary parts.
    ///
    /// # Errors
    ///
    /// Fails if a name was not chosen for the linear model, or like
    /// [`poles`](Self::poles).
    pub fn zeros(&self, output: &str, input: &str) -> Outcome<Vec<(f64, f64)>> {
        let (output, input) = self.positions(output, input)?;
        let zeros = self.linear.zeros(output, input).map_err(|errors| self.explain(errors))?;
        Ok(zeros.iter().map(|zero| (zero.re, zero.im)).collect())
    }

    /// The response of an output to small oscillations of an input at
    /// frequencies in Hz.
    ///
    /// # Errors
    ///
    /// Fails if a name was not chosen for the linear model, a frequency is
    /// negative, or the response is unbounded.
    pub fn frequency_response(
        &self,
        output: &str,
        input: &str,
        frequencies: &[f64],
    ) -> Outcome<FrequencyResponse> {
        let (output, input) = self.positions(output, input)?;
        let found = self.linear.frequency_response(frequencies);
        let found = found.map_err(|errors| self.explain(errors))?;
        let values = found.values(output, input);
        Ok(FrequencyResponse {
            frequencies: frequencies.to_vec(),
            real: values.iter().map(|value| value.re).collect(),
            imaginary: values.iter().map(|value| value.im).collect(),
            gain_db: found.gain_db(output, input),
            phase: found.phase(output, input),
        })
    }

    fn positions(&self, output: &str, input: &str) -> Outcome<(usize, usize)> {
        let find = |list: &[analysis::Channel], what: &str, name: &str| {
            list.iter().position(|own| own.name == name).ok_or_else(|| {
                let text = format!("`{name}` is not among the {what} of the linear model");
                Diagnostic::error("unknown-name", text)
            })
        };
        let output = find(&self.linear.outputs, "outputs", output)?;
        Ok((output, find(&self.linear.inputs, "inputs", input)?))
    }
}

/// How a study is computed. Only `keep` changes what comes out.
#[derive(Clone, Default)]
pub struct SweepOptions {
    /// Number of threads, or zero for one on each processor.
    pub threads: usize,
    /// Whether to keep the results of each run, recorded as the options of the
    /// simulation say, and not only the values at the end.
    pub keep: bool,
    /// Stops the study early from another thread.
    pub stop: Stop,
    /// Is told how many samples are finished, and how many there are.
    pub progress: Option<Progress>,
}

impl SweepOptions {
    pub(super) fn for_analysis(&self) -> analysis::SweepOptions {
        analysis::SweepOptions {
            threads: self.threads,
            progress: self.progress.clone(),
            stop: self.stop.clone(),
        }
    }
}

/// How a sample of a study ended.
#[derive(Debug, Clone)]
pub enum SampleOutcome<T> {
    /// It was computed.
    Done(T),
    /// It failed. The others go on.
    Failed(Error),
    /// The study was stopped before the sample was finished.
    Cancelled,
}

/// One sample of a study.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Sample<T = RunEnd> {
    /// Its number in the design.
    pub index: usize,
    /// The names and values that belong to it, in SI units.
    pub values: Vec<(String, f64)>,
    /// How it ended.
    pub outcome: SampleOutcome<T>,
}

impl<T> Sample<T> {
    /// The result, if the sample was computed.
    #[must_use]
    pub fn done(&self) -> Option<&T> {
        match &self.outcome {
            SampleOutcome::Done(result) => Some(result),
            _ => None,
        }
    }
}

/// What a sweep keeps of a run.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RunEnd {
    /// The chosen outputs at the end, in SI units.
    pub outputs: Vec<f64>,
    /// The recorded results, if they were to be kept.
    pub results: Option<Results>,
}

/// Outputs at chosen times and their derivatives by parameters.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Sensitivities {
    /// The times in seconds.
    pub times: Vec<f64>,
    /// The outputs.
    pub outputs: Vec<Channel>,
    /// The parameters and inputs.
    pub parameters: Vec<Channel>,
    /// The outputs in SI units: a row for each time, a column for each output.
    pub values: Matrix,
    /// For each time, the derivative of each output (row) by each parameter
    /// (column), in SI units.
    pub slopes: Vec<Matrix>,
    /// What to know about the derivatives.
    pub warnings: Vec<Diagnostic>,
}

impl Sensitivities {
    /// The derivative of an output by a parameter at every time.
    ///
    /// # Errors
    ///
    /// Fails if one of them was not asked for.
    pub fn of(&self, output: &str, parameter: &str) -> Outcome<Vec<f64>> {
        let find = |list: &[Channel], name: &str| {
            list.iter().position(|own| own.name == name).ok_or_else(|| {
                Diagnostic::error("unknown-name", format!("nothing was computed for `{name}`"))
            })
        };
        let (row, column) = (find(&self.outputs, output)?, find(&self.parameters, parameter)?);
        Ok(self.slopes.iter().filter_map(|matrix| matrix.get(row, column)).collect())
    }
}

/// A parameter that was found from measurements.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Estimate {
    /// Its name.
    pub name: String,
    /// Its SI unit, in which all numbers are.
    pub unit: String,
    /// Its value.
    pub value: f64,
    /// Its standard deviation, or `None` if the measurements do not determine
    /// it or it ended at a bound.
    pub deviation: Option<f64>,
    /// The confidence interval, under the same conditions.
    pub interval: Option<(f64, f64)>,
    /// Whether it ended at a bound.
    pub is_at_bound: bool,
}

/// The parameters with which a model agrees best with measurements.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Fit {
    /// The parameters in the order that was asked for.
    pub parameters: Vec<Estimate>,
    /// Covariance of the parameters in SI units.
    pub covariance: Matrix,
    /// Every difference that is left, in the order of the measurements.
    pub residuals: Vec<Residual>,
    /// The sum of squares of all differences, each divided by the deviation of
    /// its measurement.
    pub sum_of_squares: f64,
    /// How often all runs were computed.
    pub evaluations: usize,
    /// Whether the search ended at a minimum and not by a limit.
    pub converged: bool,
    /// Parameters that the measurements do not determine. One that stands alone has no
    /// influence on them. Of several together, only a combination has, so that they
    /// hide each other.
    pub undetermined: Vec<Vec<String>>,
    /// Measurements whose differences are not random. The model does not follow
    /// them, or their errors depend on each other, and intervals are too narrow.
    pub patterns: Vec<Pattern>,
    /// What to know about the result.
    pub warnings: Vec<Diagnostic>,
}

/// Finds the parameters with which several simulations agree best with what was
/// measured in each. A parameter has the same value in all of them.
///
/// Each run begins like its simulation and ends at the last measurement.
///
/// # Errors
///
/// Fails if something is not valid or a run fails with the first guesses.
pub fn fit(
    trials: &[(&Simulation, Vec<Measurement>)],
    unknowns: &[Unknown],
    options: &FitOptions,
) -> Outcome<Fit> {
    fit_with(trials, unknowns, options, &mut |_| ControlFlow::Continue(()))
}

/// Like [`fit`], but tells after each computation of all runs how far the search
/// has come. If `report` answers with a break, the search ends, and the best
/// parameters so far are the result, which has not converged.
///
/// ```
/// use std::ops::ControlFlow;
///
/// use rustscape::analysis::{FitOptions, Measurement, Unknown};
/// use rustscape::session::{CompileOptions, Options, Project, fit_with};
///
/// let text = "component lag
///   parameters
///     tau = {2, 's'};
///   end
///   variables
///     x = {value = {1, '1'}, priority = priority.high};
///   end
///   equations
///     tau*der(x) == -x;
///   end
/// end";
/// let model = Project::from_text("lag.scape", text).model(None, &[])?;
/// let options = CompileOptions { adjustable: vec!["tau".to_owned()], ..Default::default() };
/// let run = model.compile(&options)?.simulate(&Options::until(3.0))?;
/// let points = [1.0_f64, 2.0, 3.0].map(|time| (time, (-time / 3.0).exp())).to_vec();
/// let trials = [(&run, vec![Measurement::new("x", points)])];
/// let mut seen = Vec::new();
/// let found = fit_with(&trials, &[Unknown::new("tau")], &FitOptions::default(), &mut |own| {
///     seen.push(own.sum_of_squares);
///     if own.evaluations < 3 { ControlFlow::Continue(()) } else { ControlFlow::Break(()) }
/// })?;
/// assert!(seen.len() == 3 && seen[2] < seen[0]);
/// assert!(found.evaluations == 3 && !found.converged);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
///
/// # Errors
///
/// Fails like [`fit`].
pub fn fit_with(
    trials: &[(&Simulation, Vec<Measurement>)],
    unknowns: &[Unknown],
    options: &FitOptions,
    report: &mut dyn FnMut(&FitProgress) -> ControlFlow<()>,
) -> Outcome<Fit> {
    let mut search = FitSearch::new(trials, unknowns, options)?;
    while search.advance()? {
        if report(&search.progress()).is_break() {
            break;
        }
    }
    search.finish()
}

/// A search as that of [`fit_with`], but in steps, so that a program with one thread can
/// do other work between them. The result has the same bits.
///
/// ```
/// use rustscape::analysis::{FitOptions, Measurement, Unknown};
/// use rustscape::session::{CompileOptions, FitSearch, Options, Project};
///
/// let text = "component lag
///   parameters
///     tau = {2, 's'};
///   end
///   variables
///     x = {value = {1, '1'}, priority = priority.high};
///   end
///   equations
///     tau*der(x) == -x;
///   end
/// end";
/// let model = Project::from_text("lag.scape", text).model(None, &[])?;
/// let run = model.compile(&CompileOptions::adjustable(&["tau"]))?.simulate(&Options::until(3.0))?;
/// let points = [1.0_f64, 2.0, 3.0].map(|time| (time, (-time / 3.0).exp())).to_vec();
/// let trials = [(&run, vec![Measurement::new("x", points)])];
/// let mut search = FitSearch::new(&trials, &[Unknown::new("tau")], &FitOptions::default())?;
/// while search.advance()? {
///     println!("sum of squares {}", search.progress().sum_of_squares);
/// }
/// assert!((search.finish()?.parameters[0].value - 3.0).abs() < 1e-4);
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug)]
pub struct FitSearch {
    search: analysis::FitSearch,
    /// The model of the first trial, whose text messages are about.
    model: CompiledModel,
}

impl FitSearch {
    /// Checks everything and begins at the guesses. Nothing is computed yet.
    ///
    /// # Errors
    ///
    /// Fails if something is not valid.
    pub fn new(
        trials: &[(&Simulation, Vec<Measurement>)],
        unknowns: &[Unknown],
        options: &FitOptions,
    ) -> Outcome<Self> {
        let Some((first, _)) = trials.first() else {
            // This says that there is nothing to fit to.
            let none = analysis::FitSearch::new(Vec::new(), unknowns, options);
            return Err(none.err().unwrap_or_default().into());
        };
        let model = first.model().clone();
        let trial = |(simulation, measurements): &(&Simulation, Vec<Measurement>)| {
            let experiment = simulation.experiment()?;
            Ok(Trial { experiment, measurements: measurements.clone() })
        };
        let list = trials.iter().map(trial).collect::<Result<Vec<_>, _>>();
        let search = list.and_then(|list| analysis::FitSearch::new(list, unknowns, options));
        let search = search.map_err(|errors| model.source().explain(errors))?;
        Ok(Self { search, model })
    }

    /// Computes all runs once more, with parameters that should be better. The first step
    /// computes them with the guesses. If it answers `false`, nothing was computed, since
    /// the search has ended.
    ///
    /// # Errors
    ///
    /// Fails if a run fails with the first guesses.
    pub fn advance(&mut self) -> Outcome<bool> {
        self.search.advance().map_err(|errors| self.model.source().explain(errors))
    }

    /// How far the search has come. Before the first step, the values are the guesses,
    /// and the sum of squares is not a number.
    #[must_use]
    pub fn progress(&self) -> FitProgress {
        self.search.progress()
    }

    /// The result with the best parameters so far. It has converged only if a step
    /// answered that the search has ended, and not by the limit of evaluations.
    ///
    /// # Errors
    ///
    /// Fails if there was no step yet and a run fails with the first guesses.
    pub fn finish(self) -> Outcome<Fit> {
        let found = self.search.finish().map_err(|errors| self.model.source().explain(errors))?;
        let estimate = |own: analysis::Estimate| Estimate {
            name: own.name,
            unit: own.unit.to_string(),
            value: own.value,
            deviation: own.deviation,
            interval: own.interval,
            is_at_bound: own.is_at_bound,
        };
        Ok(Fit {
            parameters: found.parameters.into_iter().map(estimate).collect(),
            covariance: (&found.covariance).into(),
            residuals: found.residuals,
            sum_of_squares: found.sum_of_squares,
            evaluations: found.evaluations,
            converged: found.converged,
            undetermined: found.undetermined,
            patterns: found.patterns,
            warnings: found.warnings,
        })
    }
}

/// Frequencies in Hz that grow by a constant factor, with about `per_decade` of
/// them for each factor of ten. Both ends are included.
///
/// # Errors
///
/// Fails if the range makes no sense, or there would be more than ten million.
pub fn logarithmic(lowest: f64, highest: f64, per_decade: u32) -> Outcome<Vec<f64>> {
    let list = analysis::logarithmic(lowest, highest, per_decade);
    if !list.is_empty() {
        return Ok(list);
    }
    let range = format!("from {lowest:?} to {highest:?} Hz with {per_decade} per decade");
    let makes_sense = lowest > 0.0 && highest > lowest && highest.is_finite() && per_decade > 0;
    let (text, help) = if makes_sense {
        let text = format!("there are too many frequencies {range}");
        (text, "ten million are possible; choose fewer or a smaller range")
    } else {
        let text = format!("there are no frequencies {range}");
        (text, "begin above zero, end above the begin, and ask for one per decade or more")
    };
    Err(Diagnostic::error("invalid-argument", text).help(help).into())
}

impl Simulation {
    /// Finds values at which every state of the model rests.
    ///
    /// # Errors
    ///
    /// Fails if no such values were found.
    pub fn operating_point(&self) -> Outcome<OperatingPoint> {
        let mut copy = self.copy().map_err(|errors| self.explain(errors))?;
        copy.start_from(&Start::Steady)?;
        copy.into_point()
    }

    /// Like [`operating_point`](Self::operating_point), but for an analysis of
    /// small signals ([`Analysis::Frequency`]) or noise ([`Analysis::Noise`])
    /// around it. This makes a difference only for programs in Verilog-A that ask
    /// for the kind of analysis.
    ///
    /// # Errors
    ///
    /// Fails if no such values were found.
    pub fn operating_point_for(&self, analysis: Analysis) -> Outcome<OperatingPoint> {
        let mut copy = self.copy().map_err(|errors| self.explain(errors))?;
        copy.run.set_analysis(analysis);
        copy.log.journal.lose("it was made for an operating point");
        copy.start_from(&Start::Steady)?;
        copy.run.enter_small_signals().map_err(|errors| copy.explain(errors))?;
        copy.into_point()
    }

    /// Finds inputs and parameters that hold the model in a wanted condition.
    /// All numbers of the request are in SI units.
    ///
    /// # Errors
    ///
    /// Fails if a name is unknown, the numbers of fixed and free quantities
    /// differ, or the condition cannot be met.
    pub fn trim(&self, request: &Trim) -> Outcome<OperatingPoint> {
        let mut copy = self.copy().map_err(|errors| self.explain(errors))?;
        copy.log.journal.lose("it was made for an operating point");
        let found = copy.run.trim(request).and_then(|()| copy.keep_recorded());
        found.map_err(|errors| copy.explain(errors))?;
        copy.supplied.release(request.free.iter().map(|own| own.name.as_str()));
        copy.into_point()
    }

    fn into_point(self) -> Outcome<OperatingPoint> {
        let report = analysis::report(&self.run).map_err(|errors| self.explain(errors))?;
        let satisfied = report.is_satisfied();
        let check = |own: analysis::EquationReport| EquationCheck {
            component: own.component,
            text: own.text,
            error: own.error,
            relative_error: own.relative_error,
            satisfied: own.satisfied,
        };
        let rate = |own: analysis::RateReport| Quantity {
            name: own.name,
            unit: own.unit.to_string(),
            value: own.rate,
        };
        Ok(OperatingPoint {
            simulation: self,
            satisfied,
            equations: report.equations.into_iter().map(check).collect(),
            rates: report.rates.into_iter().map(rate).collect(),
        })
    }

    /// The linear model of small changes around the present values, from inputs
    /// or adjustable parameters to variables.
    ///
    /// # Errors
    ///
    /// Fails if the run has not started or not gone on since an input or
    /// parameter was changed, a name is unknown, or an equation has no finite
    /// slope at this point.
    pub fn linearise(&self, inputs: &[&str], outputs: &[&str]) -> Outcome<Linear> {
        let units = self.model().source().units();
        if let Some(name) = inputs.iter().find(|name| units.takes(name)) {
            let text =
                format!("`{name}` acts through a simulation unit, which gives no slopes for it");
            return Err(Diagnostic::error("no-linear-equivalent", text)
                .help("sensitivities or a sweep compare several runs instead")
                .into());
        }
        let linear = analysis::linearise(&self.run, inputs, outputs);
        let mut linear = linear.map_err(|errors| self.explain(errors))?;
        let simulations = units.members().filter(|(unit, _)| unit.kind() == UnitKind::CoSimulation);
        linear.warnings.extend(simulations.map(|(unit, path)| {
            let name = if path.is_empty() { unit.name() } else { path };
            let text = format!(
                "the outputs of `{name}`, a unit for Co-Simulation, are constant between two \
                 exchanges, so small changes do not act through it"
            );
            Diagnostic::warning("no-linear-equivalent", text)
        }));
        Ok(Linear { linear, model: self.model().clone() })
    }

    /// The density of the noise at an output around the present values, at
    /// frequencies in Hz. With an `input`, noise is also referred to that.
    ///
    /// Every source acts through the linear model of this point, and different
    /// sources are independent. [`operating_point_for`](Self::operating_point_for)
    /// gives a point at rest.
    ///
    /// # Errors
    ///
    /// Fails for the reasons of [`linearise`](Self::linearise), if a frequency is
    /// invalid or the response is unbounded there, or if the density of a source
    /// is negative or infinite.
    pub fn noise(
        &self,
        output: &str,
        input: Option<&str>,
        frequencies: &[f64],
    ) -> Outcome<NoiseSpectrum> {
        let found = analysis::noise(&self.run, output, input, frequencies);
        let found = found.map_err(|errors| self.explain(errors))?;
        let count = found.sources.len();
        Ok(NoiseSpectrum {
            density: found.density(),
            input_density: found.input_density(),
            contributions: Matrix {
                rows: count,
                columns: frequencies.len(),
                values: (0..count).flat_map(|source| found.contribution(source)).collect(),
            },
            output: channel(&found.output),
            input: found.input.as_ref().map(channel),
            frequencies: found.frequencies,
            sources: found.sources,
        })
    }

    /// Adds up the noise at an output between two frequencies in Hz. The lower
    /// one can be zero. The result has about six correct digits.
    ///
    /// # Errors
    ///
    /// Fails for the reasons of [`noise`](Self::noise), if the band is invalid,
    /// or if the noise in it has no limit.
    pub fn noise_total(&self, output: &str, lowest: f64, highest: f64) -> Outcome<NoiseTotal> {
        let found = analysis::noise_total(&self.run, output, (lowest, highest));
        let found = found.map_err(|errors| self.explain(errors))?;
        Ok(NoiseTotal {
            band: found.band,
            output: channel(&found.output),
            rms: found.rms(),
            power: found.power(),
            sources: found.sources,
            powers: found.powers,
        })
    }

    /// The oscillation of an output that the sources of a program in Verilog-A
    /// cause together, at frequencies in Hz. Only those count that act in the
    /// named analysis, which is usually `ac`, as in `ac_stim("ac", 1)`.
    ///
    /// The size of a value is the amplitude in the SI unit of the output, its
    /// angle the phase.
    ///
    /// # Errors
    ///
    /// Fails for the reasons of [`linearise`](Self::linearise), or if a frequency
    /// is invalid or the response is unbounded there.
    pub fn stimulated(
        &self,
        output: &str,
        analysis: &str,
        frequencies: &[f64],
    ) -> Outcome<FrequencyResponse> {
        let found = analysis::stimulated(&self.run, analysis, &[output], frequencies);
        let values = found.map_err(|errors| self.explain(errors))?.concat();
        Ok(FrequencyResponse {
            frequencies: frequencies.to_vec(),
            real: values.iter().map(|value| value.re).collect(),
            imaginary: values.iter().map(|value| value.im).collect(),
            gain_db: values.iter().map(|value| 20.0 * value.abs().log10()).collect(),
            phase: analysis::continuous_phase(&values),
        })
    }

    /// Computes a run to the `stop` time for each sample of a design, and keeps
    /// the values of some outputs at the end.
    ///
    /// The results are in the order of the design and the same for any number of
    /// threads. A sample that fails does not stop the others.
    ///
    /// # Errors
    ///
    /// Fails before anything is computed if the design does not fit the model or
    /// an output does not exist.
    pub fn sweep(
        &self,
        design: &Design,
        outputs: &[&str],
        options: &SweepOptions,
    ) -> Outcome<Vec<Sample>> {
        for output in outputs {
            self.model().known_unit(output)?;
        }
        let mut pattern = self.options().clone();
        if !options.keep {
            // Two rows of everything are cheaper than all rows of a few.
            pattern.interval = Some(pattern.stop).filter(|stop| *stop > 0.0);
            pattern.events = false;
        }
        self.sweep_as(&pattern, design, options, |simulation| {
            if simulation.run()? == Ended::Cancelled {
                // The study knows that it was stopped.
                return Ok(RunEnd { outputs: Vec::new(), results: None });
            }
            let values = outputs.iter().map(|name| simulation.value(name, None));
            let outputs = values.collect::<Outcome<Vec<f64>>>()?;
            Ok(RunEnd { outputs, results: options.keep.then(|| simulation.results()) })
        })
    }

    /// Like [`sweep`](Self::sweep), but leaves it to `compute` what to do with
    /// the simulation of each sample, which has not started yet. This is the way
    /// to study operating points or linear models.
    ///
    /// # Errors
    ///
    /// Fails before anything is computed if the design does not fit the model.
    pub fn sweep_with<T: Send>(
        &self,
        design: &Design,
        options: &SweepOptions,
        compute: impl Fn(&mut Simulation) -> Outcome<T> + Sync,
    ) -> Outcome<Vec<Sample<T>>> {
        self.sweep_as(self.options(), design, options, compute)
    }

    fn sweep_as<T: Send>(
        &self,
        pattern: &Options,
        design: &Design,
        options: &SweepOptions,
        compute: impl Fn(&mut Simulation) -> Outcome<T> + Sync,
    ) -> Outcome<Vec<Sample<T>>> {
        let experiment = self.experiment().map_err(|errors| self.explain(errors))?;
        let own = options.for_analysis();
        let (model, mut supplied) = (self.model().clone(), self.supplied.clone());
        supplied.release(design.names().iter().map(String::as_str));
        let samples = analysis::sweep_owned(&experiment, design, &own, |run| {
            let made = Simulation::around(model.clone(), pattern.clone(), run);
            Ok(made
                .map_err(|errors| model.source().explain(errors))
                .and_then(|made| compute(&mut made.with_functions(&supplied))))
        });
        let samples = samples.map_err(|errors| self.explain(errors))?;
        let convert = |sample: analysis::Sample<Outcome<T>>| Sample {
            index: sample.index,
            values: sample.values,
            outcome: match sample.result {
                Completion::Done(Ok(result)) => SampleOutcome::Done(result),
                Completion::Done(Err(error)) => SampleOutcome::Failed(error),
                Completion::Failed(errors) => {
                    SampleOutcome::Failed(self.model().source().explain(errors))
                }
                Completion::Cancelled => SampleOutcome::Cancelled,
            },
        };
        Ok(samples.into_iter().map(convert).collect())
    }

    /// Computes how outputs along a run depend on adjustable parameters and
    /// inputs. An input is moved by a constant amount during the whole run. The
    /// times are in seconds and must not decrease.
    ///
    /// # Errors
    ///
    /// Fails if a name is unknown, the times are not in order, or a run fails.
    pub fn sensitivities(
        &self,
        outputs: &[&str],
        parameters: &[&str],
        times: &[f64],
    ) -> Outcome<Sensitivities> {
        let found = self
            .experiment()
            .and_then(|own| analysis::sensitivities(&own, outputs, parameters, times));
        let found = found.map_err(|errors| self.model().source().explain(errors))?;
        Ok(Sensitivities {
            outputs: channels(&found.outputs),
            parameters: channels(&found.parameters),
            values: Matrix {
                rows: found.times.len(),
                columns: outputs.len(),
                values: found.values.concat(),
            },
            slopes: found.slopes.iter().map(Matrix::from).collect(),
            times: found.times,
            warnings: found.warnings,
        })
    }

    /// Finds the parameters with which this simulation agrees best with
    /// measurements; see [`fit`].
    ///
    /// # Errors
    ///
    /// Fails like [`fit`].
    pub fn fit(
        &self,
        measurements: &[Measurement],
        unknowns: &[Unknown],
        options: &FitOptions,
    ) -> Outcome<Fit> {
        fit(&[(self, measurements.to_vec())], unknowns, options)
    }
}
