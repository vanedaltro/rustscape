//! Analyses that begin from a simulation.

use super::{Channel, CompiledModel, Error, Options, Outcome, Results, Simulation, UnitKind};
use crate::Diagnostic;
use crate::analysis::{
    self, Completion, Design, FitOptions, Measurement, Progress, Residual, Stop, Trial, Trim,
    Unknown,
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
    list.iter().map(|own| Channel::new(&own.name, &own.unit)).collect()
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
    let explain = |errors: Vec<Diagnostic>| match trials.first() {
        Some((first, _)) => first.model().source().explain(errors),
        None => errors.into(),
    };
    let trial = |(simulation, measurements): &(&Simulation, Vec<Measurement>)| {
        let experiment = simulation.experiment()?;
        Ok(Trial { experiment, measurements: measurements.clone() })
    };
    let list = trials.iter().map(trial).collect::<Result<Vec<_>, _>>().map_err(explain)?;
    let found = analysis::fit(&list, unknowns, options).map_err(explain)?;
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
        warnings: found.warnings,
    })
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

    /// Finds inputs and parameters that hold the model in a wanted condition.
    /// All numbers of the request are in SI units.
    ///
    /// # Errors
    ///
    /// Fails if a name is unknown, the numbers of fixed and free quantities
    /// differ, or the condition cannot be met.
    pub fn trim(&self, request: &Trim) -> Outcome<OperatingPoint> {
        let mut copy = self.copy().map_err(|errors| self.explain(errors))?;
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
        let own = analysis::SweepOptions {
            threads: options.threads,
            progress: options.progress.clone(),
            stop: options.stop.clone(),
        };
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
