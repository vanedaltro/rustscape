//! Finding parameters with which a model reproduces measurements.
//!
//! The sum of squared differences is minimised by the method of Levenberg and
//! Marquardt with derivatives from the sensitivities of the model.

use std::fmt;
use std::ops::ControlFlow;

use rustscape_ir::Diagnostic;
use rustscape_units::Unit;

use crate::decompose::{Decomposition, decompose, dot};
use crate::experiment::check_name;
use crate::matrix::Matrix;
use crate::names::Channel;
use crate::normal::student;
use crate::review::{self, Pattern};
use crate::sensitivity::{current, input_channel, sensitivities, typical};
use crate::{Experiment, Outcome, error, warning};

/// Measured values of one variable during one run.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// The variable.
    pub output: String,
    /// Times in seconds with values in SI units, in any order.
    pub points: Vec<(f64, f64)>,
    /// How large errors of the values are, as a standard deviation in SI units.
    /// Only the ratio between measurements matters. Without it, errors are
    /// taken as proportional to the typical size of the values.
    pub deviation: Option<f64>,
}

impl Measurement {
    /// Values of a variable, without any statement about their errors.
    #[must_use]
    pub fn new(output: &str, points: Vec<(f64, f64)>) -> Self {
        Self { output: output.to_owned(), points, deviation: None }
    }

    /// States how large errors are.
    #[must_use]
    pub fn with_deviation(mut self, deviation: f64) -> Self {
        self.deviation = Some(deviation);
        self
    }

    /// What differences are divided by.
    fn scale(&self) -> f64 {
        self.deviation.unwrap_or_else(|| {
            let largest =
                self.points.iter().fold(0.0_f64, |most, (_, value)| most.max(value.abs()));
            if largest > 0.0 { largest } else { 1.0 }
        })
    }
}

/// A run with what was measured in it.
#[derive(Clone)]
pub struct Trial {
    /// The run. It ends at the last measurement.
    pub experiment: Experiment,
    /// What was measured.
    pub measurements: Vec<Measurement>,
}

/// A parameter or input to find, which has the same value in all trials.
#[derive(Debug, Clone, PartialEq)]
pub struct Unknown {
    /// Its name.
    pub name: String,
    /// Where to begin, in SI units, or `None` for the value in the first trial.
    pub guess: Option<f64>,
    /// The lowest and the highest value allowed, in SI units.
    pub bounds: (f64, f64),
}

impl Unknown {
    /// A parameter that can have any value.
    #[must_use]
    pub fn new(name: &str) -> Self {
        let bounds = (f64::NEG_INFINITY, f64::INFINITY);
        Self { name: name.to_owned(), guess: None, bounds }
    }

    /// Begins from a value.
    #[must_use]
    pub fn from(mut self, guess: f64) -> Self {
        self.guess = Some(guess);
        self
    }

    /// Allows only values between two bounds.
    #[must_use]
    pub fn within(mut self, lower: f64, upper: f64) -> Self {
        self.bounds = (lower, upper);
        self
    }
}

/// When a search ends.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitOptions {
    /// The most times that all trials are computed.
    pub evaluations: usize,
    /// The search ends when a step would improve the sum of squares by less
    /// than this part, or change no parameter by more than this part.
    pub tolerance: f64,
    /// The probability that a confidence interval contains the true value.
    pub confidence: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self { evaluations: 100, tolerance: 1e-8, confidence: 0.95 }
    }
}

/// How far a search has come.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct FitProgress {
    /// How often all trials were computed.
    pub evaluations: usize,
    /// The smallest sum of squares so far.
    pub sum_of_squares: f64,
    /// The parameters that belong to it, in the order of the question and in SI
    /// units.
    pub values: Vec<f64>,
}

/// A parameter that was found.
#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    /// Its name.
    pub name: String,
    /// Its SI unit.
    pub unit: Unit,
    /// Its value in that unit.
    pub value: f64,
    /// Its standard deviation, or `None` if the measurements do not determine
    /// it or it ended at a bound.
    pub deviation: Option<f64>,
    /// The confidence interval, under the same conditions.
    pub interval: Option<(f64, f64)>,
    /// Whether it ended at a bound, beyond which the measurements ask for a value. It is
    /// not set for one that they do not determine.
    pub is_at_bound: bool,
}

/// The difference between a measured and a computed value.
#[derive(Debug, Clone, PartialEq)]
pub struct Residual {
    /// Position of the trial.
    pub trial: usize,
    /// Position of the measurement in the trial.
    pub measurement: usize,
    /// The time in seconds.
    pub time: f64,
    /// The measured value in SI units.
    pub measured: f64,
    /// The computed value in SI units.
    pub computed: f64,
}

/// The result of a search.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    /// The parameters in the order that was asked for.
    pub parameters: Vec<Estimate>,
    /// Covariance of the parameters in SI units. Rows and columns of parameters
    /// without a standard deviation are zero.
    pub covariance: Matrix,
    /// Every difference that is left, in the order of the measurements.
    pub residuals: Vec<Residual>,
    /// The sum of squares of all differences, each divided by the deviation of
    /// its measurement.
    pub sum_of_squares: f64,
    /// How often all trials were computed.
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
    /// What to know about the result, such as parameters that cannot be told
    /// from the measurements.
    pub warnings: Vec<Diagnostic>,
}

impl Fit {
    /// The value of a parameter in SI units.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.parameters.iter().find(|own| own.name == name).map(|own| own.value)
    }
}

impl fmt::Display for Fit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for Estimate { name, unit, value, interval, is_at_bound, .. } in &self.parameters {
            write!(f, "{name} = {value} {unit}")?;
            match interval {
                Some((low, high)) => writeln!(f, ", between {low} and {high}")?,
                None if *is_at_bound => writeln!(f, ", at a bound")?,
                None => writeln!(f, ", not determined")?,
            }
        }
        writeln!(f, "sum of squares {}", self.sum_of_squares)
    }
}

/// The differences at one point of the search, with their derivatives by the
/// parameters.
#[derive(Clone)]
struct Evaluation {
    errors: Vec<f64>,
    columns: Vec<Vec<f64>>,
    residuals: Vec<Residual>,
    /// What to know about the runs.
    warnings: Vec<Diagnostic>,
    /// The size of the computed values, on the scale of the differences.
    extent: f64,
}

impl Evaluation {
    fn sum(&self) -> f64 {
        dot(&self.errors, &self.errors)
    }
}

/// A search for the parameters with which trials agree best with their measurements,
/// in steps. [`fit_with`] makes the same steps, so the result has the same bits.
///
/// A program with one thread, such as a page, can do other work between two steps, and
/// ends the search with [`finish`](Self::finish) when it wants to.
///
/// ```
/// use rustscape_analysis::{FitOptions, FitSearch, Trial, Unknown};
///
/// fn search(trials: Vec<Trial>) -> rustscape_analysis::Outcome<f64> {
///     let mut search = FitSearch::new(trials, &[Unknown::new("R")], &FitOptions::default())?;
///     while search.advance()? {
///         println!("sum of squares {}", search.progress().sum_of_squares);
///     }
///     Ok(search.finish()?.parameters[0].value)
/// }
/// ```
#[derive(Clone)]
pub struct FitSearch {
    trials: Vec<Trial>,
    names: Vec<String>,
    channels: Vec<Channel>,
    bounds: Vec<(f64, f64)>,
    /// Typical size of each parameter, from its first guess.
    sizes: Vec<f64>,
    /// How strongly the differences react to each parameter: the largest length
    /// of its column so far (Moré 1978). Steps are measured in its reciprocal,
    /// so they do not depend on how good the first guesses are.
    strengths: Vec<f64>,
    evaluations: usize,
    options: FitOptions,
    /// The largest tolerance of the runs.
    precision: f64,
    /// The best parameters so far, and what they lead to, once that was computed.
    values: Vec<f64>,
    now: Option<Evaluation>,
    damping: Option<f64>,
    growth: f64,
    /// Whether steps are short because longer ones led to parameters with which
    /// a trial fails.
    blocked: bool,
    /// How the search ended, if it has.
    converged: Option<bool>,
}

impl fmt::Debug for FitSearch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FitSearch").field("progress", &self.progress()).finish_non_exhaustive()
    }
}

/// Finds the parameters with which the trials agree best with their
/// measurements.
///
/// The search begins at the guesses and finds a minimum near them, so good
/// guesses matter if there are several. A set of parameters with which a trial
/// fails is avoided.
///
/// Standard deviations and confidence intervals follow from the differences
/// that are left. They are right if errors are independent and normal and the
/// model is nearly linear within the intervals. Parameters that the
/// measurements do not determine are named in [`Fit::undetermined`], differences
/// that are not random in [`Fit::patterns`], and both in the warnings.
///
/// # Errors
///
/// Fails if something is not valid or a trial fails with the first guesses.
pub fn fit(trials: &[Trial], unknowns: &[Unknown], options: &FitOptions) -> Outcome<Fit> {
    fit_with(trials, unknowns, options, &mut |_| ControlFlow::Continue(()))
}

/// Like [`fit`], but tells after each computation of all trials how far the
/// search has come. If `report` answers with a break, the search ends, and the best
/// parameters so far are the result, which has not converged.
///
/// # Errors
///
/// Fails like [`fit`].
pub fn fit_with(
    trials: &[Trial],
    unknowns: &[Unknown],
    options: &FitOptions,
    report: &mut dyn FnMut(&FitProgress) -> ControlFlow<()>,
) -> Outcome<Fit> {
    let mut search = FitSearch::new(trials.to_vec(), unknowns, options)?;
    while search.advance()? {
        if report(&search.progress()).is_break() {
            break;
        }
    }
    search.finish()
}

impl FitSearch {
    /// Checks everything and begins at the guesses. Nothing is computed yet.
    ///
    /// # Errors
    ///
    /// Fails if something is not valid.
    pub fn new(trials: Vec<Trial>, unknowns: &[Unknown], options: &FitOptions) -> Outcome<Self> {
        prepare(trials, unknowns, options)
    }

    /// Computes all trials once more, with parameters that should be better. The first
    /// step computes them with the guesses. If it answers `false`, nothing was computed,
    /// since the search has ended.
    ///
    /// # Errors
    ///
    /// Fails if a trial fails with the first guesses.
    pub fn advance(&mut self) -> Outcome<bool> {
        let Some(now) = self.now.take() else {
            self.now = Some(self.evaluate(&self.values.clone())?);
            return Ok(true);
        };
        let more = self.step_from(&now);
        // It is only replaced by a better one.
        if self.now.is_none() {
            self.now = Some(now);
        }
        more
    }

    /// Looks for parameters that are better than those of `now`.
    fn step_from(&mut self, now: &Evaluation) -> Outcome<bool> {
        if self.converged.is_some() || self.evaluations >= self.options.evaluations {
            return Ok(false);
        }
        // Differences as small as the errors of the simulation say nothing.
        if now.sum().sqrt() <= self.precision * now.extent {
            self.converged = Some(true);
            return Ok(false);
        }
        self.strengthen(now);
        let values = self.values.clone();
        let moving = self.moving(&values, now);
        let largest = self.parts(now, &moving).sizes.first().map_or(0.0, |size| size.powi(2));
        if largest == 0.0 {
            self.converged = Some(true);
            return Ok(false);
        }
        let own = *self.damping.get_or_insert(1e-3 * largest);
        let next = self.step(&values, now, moving, own);
        let expected = now.sum() - predicted(&values, &next, now);
        let tolerance = self.options.tolerance;
        if expected <= tolerance * now.sum() && own <= 1e-2 * largest
            || distance(&values, &next) <= tolerance
            || own > MOST_DAMPING * largest
        {
            self.converged = Some(!self.blocked);
            return Ok(false);
        }
        let trial = self.evaluate(&next);
        // Other parameters would not help the host program.
        if let Err(errors) = &trial
            && errors.iter().any(|error| error.cause.is_some())
        {
            return Err(errors.clone());
        }
        self.blocked = trial.is_err() || self.blocked && own > 1e-2 * largest;
        let gain = trial.as_ref().map_or(-1.0, |trial| (now.sum() - trial.sum()) / expected);
        match trial {
            Ok(trial) if gain > 1e-4 => {
                self.damping = Some(own * (1.0 - (2.0 * gain - 1.0).powi(3)).max(1.0 / 3.0));
                self.growth = 2.0;
                (self.values, self.now) = (next, Some(trial));
            }
            _ => {
                self.damping = Some(own * self.growth);
                self.growth *= 2.0;
            }
        }
        Ok(true)
    }

    /// How far the search has come. Before the first step, the values are the guesses,
    /// and the sum of squares is not a number.
    #[must_use]
    pub fn progress(&self) -> FitProgress {
        FitProgress {
            evaluations: self.evaluations,
            sum_of_squares: self.now.as_ref().map_or(f64::NAN, Evaluation::sum),
            values: self.values.clone(),
        }
    }

    /// The result with the best parameters so far. It has converged only if the last step
    /// said that the search has ended, and not by the limit of evaluations.
    ///
    /// # Errors
    ///
    /// Fails if there was no step yet and a trial fails with the first guesses.
    pub fn finish(mut self) -> Outcome<Fit> {
        let now = match self.now.take() {
            Some(now) => now,
            None => self.evaluate(&self.values.clone())?,
        };
        let (values, converged) = (std::mem::take(&mut self.values), self.converged == Some(true));
        Ok(self.result(&values, now, converged))
    }
}

/// With more damping than this, relative to the size of the equations, steps
/// change nothing that could be measured.
const MOST_DAMPING: f64 = 1e16;

/// The largest change of a parameter relative to its value.
fn distance(values: &[f64], next: &[f64]) -> f64 {
    let relative = |(a, b): (&f64, &f64)| {
        if a.to_bits() == b.to_bits() { 0.0 } else { (b - a).abs() / a.abs().max(b.abs()) }
    };
    values.iter().zip(next).map(relative).fold(0.0, f64::max)
}

/// The sum of squares that a linear model expects.
fn predicted(values: &[f64], next: &[f64], now: &Evaluation) -> f64 {
    let mut errors = now.errors.clone();
    for (k, column) in now.columns.iter().enumerate() {
        let change = next[k] - values[k];
        errors.iter_mut().zip(column).for_each(|(error, slope)| *error += slope * change);
    }
    dot(&errors, &errors)
}

/// Checks everything and finds where to begin.
fn prepare(trials: Vec<Trial>, unknowns: &[Unknown], options: &FitOptions) -> Outcome<FitSearch> {
    let mut errors = Vec::new();
    let first = trials.first().ok_or_else(|| vec![error("there is nothing to fit to")])?;
    let (mut values, mut channels, mut sizes) = (Vec::new(), Vec::new(), Vec::new());
    let run = first.experiment.simulator()?;
    let model = &first.experiment.model;
    for (k, Unknown { name, guess, bounds: (low, high) }) in unknowns.iter().enumerate() {
        for trial in &trials {
            errors.extend(check_name(&trial.experiment.model, name).err());
        }
        if unknowns[..k].iter().any(|other| other.name == *name) {
            errors.push(error(format!("`{name}` is given more than once")));
        }
        if low.is_nan() || high.is_nan() || low >= high {
            errors.push(error(format!("the bounds of `{name}` leave no choice")));
            continue;
        }
        let value = guess.unwrap_or_else(|| current(&run, name));
        if !value.is_finite() {
            errors.push(error(format!("the guess for `{name}` must be finite")));
        }
        let value = value.max(*low).min(*high);
        channels.push(input_channel(model, name));
        sizes.push(typical(value, &channels[channels.len() - 1], model));
        values.push(value);
    }
    let mut count = 0;
    for Measurement { output, points, deviation } in trials.iter().flat_map(|t| &t.measurements) {
        count += points.len();
        if points.iter().any(|(time, value)| !(*time >= 0.0 && (time + value).is_finite())) {
            errors.push(error(format!("`{output}` was measured at an impossible time or value")));
        }
        if deviation.is_some_and(|own| !(own > 0.0 && own.is_finite())) {
            errors.push(error(format!("the deviation of `{output}` must be positive")));
        }
    }
    if count < unknowns.len() {
        let text =
            format!("{count} measured values cannot determine {} parameters", unknowns.len());
        errors.push(error(text));
    }
    if !(options.confidence > 0.0 && options.confidence < 1.0) {
        errors.push(error("the confidence must be between 0 and 1"));
    }
    if !(options.tolerance > 0.0 && options.tolerance < 1.0) {
        errors.push(error("the tolerance must be between 0 and 1"));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let tolerances = trials.iter().map(|trial| trial.experiment.settings.relative_tolerance);
    let precision = tolerances.fold(0.0, f64::max);
    Ok(FitSearch {
        trials,
        names: unknowns.iter().map(|own| own.name.clone()).collect(),
        channels,
        bounds: unknowns.iter().map(|own| own.bounds).collect(),
        sizes,
        strengths: vec![0.0; unknowns.len()],
        evaluations: 0,
        options: *options,
        precision,
        values,
        now: None,
        damping: None,
        growth: 2.0,
        blocked: false,
        converged: None,
    })
}

impl FitSearch {
    /// Computes all trials.
    fn evaluate(&mut self, values: &[f64]) -> Outcome<Evaluation> {
        self.evaluations += 1;
        let mut result = Evaluation {
            errors: Vec::new(),
            columns: vec![Vec::new(); self.names.len()],
            residuals: Vec::new(),
            warnings: Vec::new(),
            extent: 0.0,
        };
        for (position, Trial { experiment, measurements }) in self.trials.iter().enumerate() {
            let mut experiment = experiment.clone();
            let own = self.names.iter().zip(values);
            experiment.values.extend(own.map(|(name, value)| (name.clone(), *value)));
            let mut times: Vec<f64> =
                measurements.iter().flat_map(|own| own.points.iter().map(|p| p.0)).collect();
            times.sort_by(f64::total_cmp);
            times.dedup();
            let outputs: Vec<&str> = measurements.iter().map(|own| own.output.as_str()).collect();
            let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
            let found = sensitivities(&experiment, &outputs, &names, &times)?;
            for warning in found.warnings {
                if !result.warnings.contains(&warning) {
                    result.warnings.push(warning);
                }
            }
            for (row, measurement) in measurements.iter().enumerate() {
                let scale = measurement.scale();
                for &(time, measured) in &measurement.points {
                    let at = times.partition_point(|other| *other < time);
                    let computed = found.values[at][row];
                    result.errors.push((computed - measured) / scale);
                    result.extent = libm::hypot(result.extent, computed / scale);
                    for (k, column) in result.columns.iter_mut().enumerate() {
                        column.push(found.slopes[at][(row, k)] / scale);
                    }
                    let own =
                        Residual { trial: position, measurement: row, time, measured, computed };
                    result.residuals.push(own);
                }
            }
        }
        let mut all = result.errors.iter().chain(result.columns.iter().flatten());
        if all.all(|value| value.is_finite()) {
            return Ok(result);
        }
        Err(vec![error("a computed value or its derivative is not finite")])
    }

    /// The parameters that are not held by a bound.
    fn moving(&self, values: &[f64], now: &Evaluation) -> Vec<usize> {
        let is_free = |k: &usize| {
            // The sum of squares falls against this slope.
            let slope = dot(&now.columns[*k], &now.errors);
            let (low, high) = self.bounds[*k];
            !(values[*k] <= low && slope >= 0.0 || values[*k] >= high && slope <= 0.0)
        };
        (0..values.len()).filter(is_free).collect()
    }

    /// Notes how strongly the differences react to each parameter.
    fn strengthen(&mut self, now: &Evaluation) {
        for (strength, column) in self.strengths.iter_mut().zip(&now.columns) {
            *strength = strength.max(dot(column, column).sqrt());
        }
    }

    /// What one unit of a step means for a parameter.
    fn unit(&self, k: usize) -> f64 {
        if self.strengths[k] > 0.0 { self.strengths[k].recip() } else { self.sizes[k] }
    }

    /// The columns of some parameters, each in its unit, as a product.
    fn parts(&self, now: &Evaluation, moving: &[usize]) -> Decomposition {
        let column = |k: &usize| now.columns[*k].iter().map(|v| v * self.unit(*k)).collect();
        decompose(moving.iter().map(column).collect())
    }

    /// The next values for a damping. Without damping, the step leads to the
    /// minimum of a linear model; with much, it is short and downhill.
    ///
    /// A parameter that meets a bound on the way stays there, and the others
    /// look for their minimum again. The linear model improves in each part of
    /// the way.
    fn step(
        &self,
        values: &[f64],
        now: &Evaluation,
        mut moving: Vec<usize>,
        damping: f64,
    ) -> Vec<f64> {
        let mut next = values.to_vec();
        while !moving.is_empty() {
            // What is left when only the parameters that met a bound change.
            let mut errors = now.errors.clone();
            for k in (0..values.len()).filter(|k| !moving.contains(k)) {
                let change = next[k] - values[k];
                errors.iter_mut().zip(&now.columns[k]).for_each(|(e, slope)| *e += slope * change);
            }
            let parts = self.parts(now, &moving);
            let mut goal: Vec<f64> = moving.iter().map(|k| values[*k]).collect();
            for ((size, left), right) in parts.sizes.iter().zip(&parts.left).zip(&parts.right) {
                if *size == 0.0 {
                    continue;
                }
                let length = -dot(left, &errors) * size / (size * size + damping);
                for ((goal, k), part) in goal.iter_mut().zip(&moving).zip(right) {
                    *goal += length * part * self.unit(*k);
                }
            }
            // The part of the way to the first bound.
            let mut first: Option<(f64, usize, f64)> = None;
            for (at, (k, goal)) in moving.iter().zip(&goal).enumerate() {
                let bound = goal.max(self.bounds[*k].0).min(self.bounds[*k].1);
                if bound.to_bits() != goal.to_bits() {
                    let part = ((bound - next[*k]) / (goal - next[*k])).clamp(0.0, 1.0);
                    if first.is_none_or(|(least, ..)| part < least) {
                        first = Some((part, at, bound));
                    }
                }
            }
            let part = first.map_or(1.0, |(part, ..)| part);
            for (k, goal) in moving.iter().zip(&goal) {
                let (low, high) = self.bounds[*k];
                let there = if part < 1.0 { next[*k] + part * (goal - next[*k]) } else { *goal };
                next[*k] = there.max(low).min(high);
            }
            let Some((_, at, bound)) = first else { break };
            next[moving.remove(at)] = bound;
        }
        next
    }

    fn result(&self, values: &[f64], mut now: Evaluation, converged: bool) -> Fit {
        let precision = self.precision;
        let mut warnings = std::mem::take(&mut now.warnings);
        if !converged {
            let text = format!("the search was stopped after {} evaluations", self.evaluations);
            warnings.push(warning(text).with_code("search-stopped").help(
                "the parameters may not be the best ones; allow more evaluations, or begin elsewhere \
                 if a trial fails nearby",
            ));
        }
        let moving = self.moving(values, &now);
        let undetermined = self.undetermined(values, &now, &moving, precision);
        let is_open = |k: &usize| undetermined.iter().flatten().any(|own| own == k);
        let is_at_bound = |k: usize| !moving.contains(&k) && !is_open(&k);
        for k in (0..values.len()).filter(|k| is_at_bound(*k)) {
            let text = format!("`{}` ended at its bound {}", self.names[k], values[k]);
            let help = "the measurements may ask for a value beyond it";
            warnings.push(warning(text).with_code("at-bound").help(help));
        }
        warnings.extend(undetermined.iter().map(|group| self.not_determined(group)));
        let determined: Vec<usize> = moving.iter().copied().filter(|k| !is_open(k)).collect();

        // Each singular value tells how well one combination is known.
        let count = values.len();
        let freedom = now.errors.len().saturating_sub(moving.len());
        let mut covariance = Matrix::zeros(count, count);
        let sum_of_squares = now.sum();
        if freedom > 0 {
            #[allow(clippy::cast_precision_loss)]
            let variance = sum_of_squares / freedom as f64;
            let parts = self.parts(&now, &determined);
            for (size, right) in parts.sizes.iter().zip(&parts.right) {
                let part = |(k, part): (&usize, &f64)| (*k, part * self.unit(*k) / size);
                let own: Vec<(usize, f64)> = determined.iter().zip(right).map(part).collect();
                for (row, a) in &own {
                    for (column, b) in &own {
                        covariance[(*row, *column)] += variance * (a * b);
                    }
                }
            }
        } else {
            let text = "there are too few measured values to tell how sure this is";
            warnings.push(warning(text).with_code("too-few-values"));
        }
        let width = student(self.options.confidence, freedom);
        let estimate = |k: usize| {
            let known = freedom > 0 && determined.contains(&k);
            let deviation = known.then(|| covariance[(k, k)].sqrt());
            let interval = deviation.map(|own| (values[k] - width * own, values[k] + width * own));
            Estimate {
                name: self.channels[k].name.clone(),
                unit: self.channels[k].unit.clone(),
                value: values[k],
                deviation,
                interval,
                is_at_bound: is_at_bound(k),
            }
        };
        let parameters: Vec<Estimate> = (0..count).map(estimate).collect();
        warnings.extend(review::uncertain(&parameters, &covariance));
        let patterns = review::patterns(&now.residuals, precision);
        warnings.extend(patterns.iter().map(|own| {
            let output = &self.trials[own.trial].measurements[own.measurement].output;
            own.message(output, self.trials.len())
        }));
        let names = |group: &Vec<usize>| group.iter().map(|k| self.names[*k].clone()).collect();
        Fit {
            parameters,
            covariance,
            residuals: now.residuals,
            sum_of_squares,
            evaluations: self.evaluations,
            converged,
            undetermined: undetermined.iter().map(names).collect(),
            patterns,
            warnings,
        }
    }

    /// The parameters that the measurements do not determine, those that hide each
    /// other together.
    ///
    /// One at a bound can hide another one too: that is then known only for this value
    /// of the first, which the measurements did not choose.
    fn undetermined(
        &self,
        values: &[f64],
        now: &Evaluation,
        moving: &[usize],
        precision: f64,
    ) -> Vec<Vec<usize>> {
        // Derivatives are computed with about the precision of the simulation.
        let limit = (100.0 * precision).max(1e-6);
        let size = |k: usize| dot(&now.columns[k], &now.columns[k]).sqrt();
        // The influence of a change by the whole value or the first guess.
        let has_influence = |k: &usize| {
            let influence = size(*k) * self.sizes[*k].max(values[*k].abs());
            influence > limit * now.extent && influence > 0.0
        };
        let (own, idle): (Vec<usize>, Vec<usize>) = (0..values.len()).partition(has_influence);
        let unit = |k: &usize| now.columns[*k].iter().map(|value| value / size(*k)).collect();
        let parts = decompose(own.iter().map(unit).collect());
        let largest = parts.sizes.first().copied().unwrap_or(0.0);
        let hidden: Vec<&Vec<f64>> = (parts.sizes.iter().zip(&parts.right))
            .filter(|(size, _)| **size <= limit * largest)
            .map(|(_, right)| right)
            .collect();
        let groups = review::groups(&hidden, own.len());
        let groups =
            groups.into_iter().map(|group| group.into_iter().map(|k| own[k]).collect::<Vec<_>>());
        let groups = groups.filter(|group| group.iter().any(|k| moving.contains(k)));
        idle.into_iter().map(|k| vec![k]).chain(groups).collect()
    }

    /// The warning about parameters that are not determined.
    fn not_determined(&self, group: &[usize]) -> Diagnostic {
        let names: Vec<String> = group.iter().map(|k| format!("`{}`", self.names[*k])).collect();
        let (text, help) = if let [name] = names.as_slice() {
            let text = format!("{name} has no influence on the measured values");
            (text, "its value is only the first guess")
        } else {
            let text = format!(
                "the measurements determine only a combination of {}, not each of them",
                names.join(", ")
            );
            (text, "fix one of them, or measure something else")
        };
        warning(text).with_code("not-determined").help(help)
    }
}
