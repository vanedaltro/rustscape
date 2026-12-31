//! Questions about parameters that measurements tell, and what is measured.

mod answer;
mod chance;
mod check;
mod trial;

use std::collections::BTreeMap;
use std::ops::ControlFlow;

use serde_json::{Map, Value};

use super::{Names, Read, Scale, badly_written, wrong};
use crate::analysis::{DesignValues, FitOptions, FitProgress, Measurement, Pattern, Unknown};
use crate::compiler::InputDerivative;
use crate::session::{
    CompileOptions, Error, Fit, FitSearch, MeasuredTable, Model, Options, Outcome, Simulation,
    TableReading, quantity,
};
use crate::{Diagnostic, VariableKind};

#[cfg(feature = "site")]
pub(in crate::session) use chance::of_ratio as chance_of_ratio;
pub use check::{FitChecks, TrialChecks};
pub use trial::{FitInput, FitPoint, FitSeries, FitTrial, PointUse};

/// A file with measurements and what to do with it, as texts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrialTexts {
    /// A name for messages and the answer. Without one it is that of the file.
    pub name: Option<String>,
    /// The name of the file.
    pub file: String,
    /// What each column is, such as `time = t in ms`, `T = surface in degC +- 0.5 K`
    /// for a variable, or `u = supply in V` for an input.
    pub columns: Vec<String>,
    /// Parameters and inputs that are different in this trial, such as `load = 5 kg`.
    pub set: Vec<String>,
    /// Whether it only checks the fit.
    pub only_checks: bool,
    /// Spans of time that are left out, such as `10 .. 20 s`, in the time of the file.
    pub leave_out: Vec<String>,
    /// Spans of time that only check the fit.
    pub check: Vec<String>,
    /// When the run begins, in the time of the file, or `first` for the first row.
    pub start: Option<String>,
    /// What is known about how the file is written.
    pub reading: TableReading,
}

/// A question about parameters as texts, from options or a file. `docs/command-line.md`
/// describes how they are written, and the file.
///
/// ```
/// use rustscape::analysis::FitOptions;
/// use rustscape::session::{AnswerFormat, CompileOptions, FitTexts, Options, Project};
///
/// let text = "
/// component cooling
///   parameters
///     tau = {20, 's'};
///   end
///   variables
///     T = {value = {80, 'K'}, priority = priority.high};
///   end
///   equations
///     tau*der(T) == -T;
///   end
/// end";
/// let model = Project::from_text("cooling.scape", text).model(None, &[])?;
///
/// let mut texts = FitTexts::default();
/// texts.read(r#"{
///     "vary": ["tau = 1 .. 100 s"],
///     "trials": [{ "file": "a.csv", "columns": ["time = t in min", "T = dT in K"] }]
/// }"#)?;
/// // Files are read by the program, which can also have them in memory.
/// let mut read = |_: &str| Ok(b"t;dT\n0;80,0\n0,5;4,0\n1;0,2\n".to_vec());
/// let (compile, run) = (CompileOptions::default(), Options::default());
/// let question = texts.question(&model, &compile, &run, false, &mut read)?;
/// let found = question.fit(&FitOptions::default())?;
/// assert!((found.fit.parameters[0].value - 10.0).abs() < 0.1);
/// assert!(question.write(&found, AnswerFormat::Text).contains("tau = 10"));
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FitTexts {
    /// The parameters to find: `R`, `R from 5 kOhm`, `R = 1 .. 40 kOhm` or both.
    pub vary: Vec<String>,
    /// What was measured.
    pub trials: Vec<TrialTexts>,
}

/// A list of texts in the file with the question.
fn list(name: &str, value: &Value) -> Read<Vec<String>> {
    let texts = value.as_array().and_then(|list| {
        list.iter().map(|own| own.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>()
    });
    texts.ok_or_else(|| badly_written(format!("`{name}` in the question must be a list of texts")))
}

impl TrialTexts {
    /// A trial from an object in a file.
    fn read(given: &Map<String, Value>) -> Read<Self> {
        let mut own = Self::default();
        for (name, value) in given {
            let text = || {
                value.as_str().map(str::to_owned).ok_or_else(|| {
                    badly_written(format!("`{name}` of a trial in the question must be a text"))
                })
            };
            match &**name {
                "name" => own.name = Some(text()?),
                "file" => own.file = text()?,
                "columns" => own.columns = list(name, value)?,
                "set" => own.set = list(name, value)?,
                "use" => {
                    own.only_checks = match &*text()? {
                        "fit" => false,
                        "check" => true,
                        other => {
                            let text =
                                format!("`use` of a trial is `fit` or `check`, not `{other}`");
                            return wrong(text);
                        }
                    }
                }
                "leave_out" => own.leave_out = list(name, value)?,
                "check" => own.check = list(name, value)?,
                "start" => own.start = Some(text()?),
                "reading" => {
                    let Value::Object(choices) = value else {
                        return wrong("`reading` of a trial in the question must be an object");
                    };
                    for (choice, value) in choices {
                        let texts = match value {
                            Value::String(text) => vec![text.clone()],
                            Value::Number(number) => vec![number.to_string()],
                            _ => list(choice, value)?,
                        };
                        for text in texts {
                            let done = own.reading.set(choice, &text);
                            done.map_err(|error| badly_written(error.message()))?;
                        }
                    }
                }
                _ => {
                    return wrong(format!(
                        "`{name}` has no meaning for a trial; there are `name`, `file`, `columns`, \
                         `set`, `use`, `leave_out`, `check`, `start` and `reading`"
                    ));
                }
            }
        }
        if own.file.is_empty() {
            return wrong("each trial in the question needs a `file`");
        }
        Ok(own)
    }
}

impl FitTexts {
    /// Adds what a file in JSON has.
    ///
    /// # Errors
    ///
    /// Fails with the code `invalid-question` if the text is no such file.
    pub fn read(&mut self, text: &str) -> Outcome<()> {
        let all: Map<String, Value> = serde_json::from_str(text)
            .map_err(|problem| badly_written(format!("the file with the question: {problem}")))?;
        for (name, value) in all {
            match &*name {
                "vary" => self.vary.extend(list(&name, &value)?),
                "trials" => {
                    let trials = value.as_array().and_then(|list| {
                        list.iter().map(Value::as_object).collect::<Option<Vec<_>>>()
                    });
                    let Some(trials) = trials else {
                        let text = "`trials` in the question must be a list of objects";
                        return Err(badly_written(text).into());
                    };
                    for own in trials {
                        self.trials.push(TrialTexts::read(own)?);
                    }
                }
                _ => {
                    let text = format!(
                        "`{name}` has no meaning in a question; there are `vary` and `trials`"
                    );
                    return Err(badly_written(text).into());
                }
            }
        }
        Ok(())
    }

    /// The question for a model. It reads the tables with `load`, which gets the names
    /// of files, and compiles the model so that it can change what the texts name. The
    /// length of runs follows from the measurements. With `only_si`, answers are in SI
    /// units and not in those of the declarations.
    ///
    /// # Errors
    ///
    /// Fails with the code `invalid-question` if a text is not written like a question,
    /// and with others if it does not fit the model or a table, or a table has
    /// something with two meanings.
    pub fn question(
        &self,
        model: &Model,
        compile: &CompileOptions,
        run: &Options,
        only_si: bool,
        load: &mut dyn FnMut(&str) -> Outcome<Vec<u8>>,
    ) -> Outcome<FitQuestion> {
        if self.vary.is_empty() || self.trials.iter().all(|own| own.only_checks) {
            let text = "a fit needs a parameter to find and measurements to fit to";
            return Err(badly_written(text).into());
        }
        let compiled = model.compile(&self.compile_options(model, compile))?;
        let names = Names::new(model, &compiled, only_si);
        let (mut unknowns, mut scales) = (Vec::new(), Vec::new());
        for text in &self.vary {
            let own = names.unknown(text)?;
            scales.push(names.scale(&own.name)?);
            unknowns.push(own);
        }
        let mut trials = Vec::new();
        let mut notes = Vec::new();
        for texts in &self.trials {
            let table = MeasuredTable::read(&texts.file, &load(&texts.file)?, &texts.reading)?;
            let maker =
                trial::Maker { names: &names, compiled: &compiled, run, unknowns: &unknowns };
            trials.push(maker.trial(texts, &table, &mut notes)?);
        }
        Ok(FitQuestion { unknowns, scales, trials, notes })
    }

    /// Options with which everything that the texts name can be changed.
    fn compile_options(&self, model: &Model, given: &CompileOptions) -> CompileOptions {
        let mut own = given.clone();
        let equations = model.equations();
        let set = self.trials.iter().flat_map(|own| &own.set);
        for text in self.vary.iter().chain(set) {
            let name = name_of(text);
            if equations.parameter(name).is_some() && !own.adjustable.iter().any(|own| own == name)
            {
                own.adjustable.push(name.to_owned());
            }
        }
        for text in self.trials.iter().flat_map(|own| &own.columns) {
            let name = name_of(text);
            let variable = equations.variable(name).map(|id| &equations.variables[id.index()]);
            let is_input = variable.is_some_and(|own| own.kind == VariableKind::Input);
            // Straight lines have a rate of change.
            if is_input && !own.input_derivatives.iter().any(|(own, _)| own == name) {
                own.input_derivatives.push((name.to_owned(), InputDerivative::Supplied));
            }
        }
        own
    }
}

/// What a text such as `R = 1 .. 40 kOhm` or `R from 5 kOhm` is about.
fn name_of(text: &str) -> &str {
    let name = text.split_once('=').map_or(text, |(name, _)| name);
    name.split_once(" from ").map_or(name, |(name, _)| name).trim()
}

impl Names {
    /// A parameter to find.
    fn unknown(&self, text: &str) -> Read<Unknown> {
        if text.contains('=') {
            let own = self.parameter(text)?;
            let DesignValues::Between(low, high) = own.values else {
                return wrong(format!("`{text}` needs a range, as in `R = 1 .. 40 kOhm`"));
            };
            if low >= high {
                return wrong(format!("the range of `{text}` ends before it begins"));
            }
            if own.guess.is_some_and(|guess| !(low..=high).contains(&guess)) {
                return wrong(format!("`{text}` starts from a value outside its range"));
            }
            return Ok(Unknown { name: own.name, guess: own.guess, bounds: (low, high) });
        }
        let own = Unknown::new(name_of(text));
        self.unit(&own.name)?;
        match text.split_once(" from ") {
            Some((_, guess)) => Ok(own.clone().from(self.value(&own.name, guess)?)),
            None => Ok(own),
        }
    }
}

/// A question about the parameters of a certain model, with the measurements.
#[derive(Debug)]
pub struct FitQuestion {
    unknowns: Vec<Unknown>,
    scales: Vec<Scale>,
    trials: Vec<FitTrial>,
    notes: Vec<Diagnostic>,
}

/// How far the model is from some of the measured values of a variable.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct FitError {
    /// How many values there are.
    pub count: usize,
    /// The root of the mean square of the differences, in the SI unit.
    pub mean: f64,
    /// The largest difference without its sign, in the SI unit.
    pub largest: f64,
}

impl FitError {
    fn new(differences: &[f64]) -> Option<Self> {
        let count = differences.len();
        #[allow(clippy::cast_precision_loss)]
        let square = differences.iter().map(|own| own * own).sum::<f64>() / count as f64;
        let largest = differences.iter().fold(0.0_f64, |most, own| most.max(own.abs()));
        (count > 0).then(|| Self { count, mean: square.sqrt(), largest })
    }

    /// The error of both together.
    #[allow(clippy::cast_precision_loss)]
    fn with(self, other: Self) -> Self {
        let square = |own: Self| own.mean * own.mean * own.count as f64;
        let count = self.count + other.count;
        let mean = ((square(self) + square(other)) / count as f64).sqrt();
        Self { count, mean, largest: self.largest.max(other.largest) }
    }
}

/// Whether an error in new data is more than twice that in the fitted data, and too
/// large for chance: a ratio of two variances is that large once in 30000 times.
fn is_much_larger(checked: FitError, fitted: FitError, parameters: usize) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let (new, known) = (checked.count as f64, fitted.count as f64);
    #[allow(clippy::cast_precision_loss)]
    let freedom = (known - parameters as f64).max(1.0);
    let deviation = fitted.mean * (known / freedom).sqrt();
    if deviation == 0.0 {
        return checked.mean > 0.0;
    }
    let ratio = checked.mean / deviation;
    ratio > 2.0 && chance::of_ratio(ratio * ratio, new, freedom) < 1.0 / 30_000.0
}

/// How well the model follows one measured variable.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FittedSeries {
    /// What the model computes for each point of [`FitSeries::points`], in the SI unit,
    /// if the run lasts so long.
    pub computed: Vec<Option<f64>>,
    /// The error where the fit has seen the values.
    pub fitted: Option<FitError>,
    /// The error where it has not.
    pub checked: Option<FitError>,
    /// Whether the second one is much larger, and more so than by chance.
    pub fails_check: bool,
    /// What is not random about the differences, if anything is.
    pub pattern: Option<Pattern>,
}

/// The answer to a [`FitQuestion`].
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FoundFit {
    /// The parameters and what is known about them. Positions of trials and
    /// measurements in it count only those that the fit has seen.
    pub fit: Fit,
    /// The probability of its intervals.
    pub confidence: f64,
    /// For each trial of the question, its variables. Empty if the run failed.
    pub trials: Vec<Vec<FittedSeries>>,
    /// What to know about the measurements and the result.
    pub notes: Vec<Diagnostic>,
}

impl FitQuestion {
    /// The parameters to find, in SI units.
    #[must_use]
    pub fn unknowns(&self) -> &[Unknown] {
        &self.unknowns
    }

    /// The units in which the answer has the parameters.
    #[must_use]
    pub fn units(&self) -> Vec<String> {
        self.scales.iter().map(|own| own.unit.clone()).collect()
    }

    /// A value of a parameter in the unit of the answer.
    ///
    /// # Panics
    ///
    /// Panics if there is no parameter with this position.
    #[must_use]
    pub fn parameter(&self, position: usize, value: f64) -> f64 {
        self.scales[position].show(value)
    }

    /// A value of a parameter in another unit, such as the one that a text has.
    ///
    /// # Errors
    ///
    /// Fails if this is no unit, or one of another dimension.
    ///
    /// # Panics
    ///
    /// Panics if there is no parameter with this position.
    pub fn parameter_in(&self, position: usize, value: f64, unit: &str) -> Outcome<f64> {
        let own = quantity::parse(&self.scales[position].unit)?;
        let name = &self.unknowns[position].name;
        Ok(quantity::from_si(name, &own, value, Some(unit))?)
    }

    /// The trials with what was measured.
    #[must_use]
    pub fn trials(&self) -> &[FitTrial] {
        &self.trials
    }

    /// Finds the parameters.
    ///
    /// # Errors
    ///
    /// Fails like [`fit`](crate::session::fit).
    pub fn fit(&self, options: &FitOptions) -> Outcome<FoundFit> {
        self.fit_with(options, &mut |_| ControlFlow::Continue(()))
    }

    /// Like [`fit`](Self::fit), but tells after each computation of all runs how far the
    /// search has come, as [`crate::session::fit_with`] does.
    ///
    /// # Errors
    ///
    /// Fails like [`fit`](crate::session::fit).
    pub fn fit_with(
        &self,
        options: &FitOptions,
        report: &mut dyn FnMut(&FitProgress) -> ControlFlow<()>,
    ) -> Outcome<FoundFit> {
        let mut search = self.search(options)?;
        while search.advance()? {
            if report(&search.progress()).is_break() {
                break;
            }
        }
        Ok(self.found(search.finish()?, options.confidence))
    }

    /// The same search in steps. What it finds becomes an answer with
    /// [`found`](Self::found).
    ///
    /// # Errors
    ///
    /// Fails if something is not valid.
    pub fn search(&self, options: &FitOptions) -> Outcome<FitSearch> {
        let given: Vec<(&Simulation, Vec<Measurement>)> = (self.trials.iter())
            .map(|trial| (&trial.run, trial.measurements().map(|(_, own)| own).collect()))
            .filter(|(_, own): &(_, Vec<_>)| !own.is_empty())
            .collect();
        FitSearch::new(&given, &self.unknowns, options)
    }

    /// What the model computes in a trial with some values of the parameters, in SI units
    /// and in the order of the question. Parameters without one stay as the model has them.
    /// What is not random or fails the check is known only in the [answer](Self::found).
    ///
    /// # Errors
    ///
    /// Fails if the run fails.
    ///
    /// # Panics
    ///
    /// Panics if there is no trial with this position.
    pub fn compute(&self, trial: usize, values: &[f64]) -> Outcome<Vec<FittedSeries>> {
        let names = self.unknowns.iter().map(|own| &*own.name);
        compute(&self.trials[trial], names.zip(values.iter().copied()))
    }

    /// The answer that belongs to what a [search](Self::search) for this question has
    /// found. `confidence` is that of its options.
    #[must_use]
    pub fn found(&self, fit: Fit, confidence: f64) -> FoundFit {
        // The position in the question of each trial and measurement of the fit.
        let places = self.trials.iter().enumerate().map(|(k, trial)| {
            (k, trial.measurements().map(|(series, _)| series).collect::<Vec<_>>())
        });
        let places: Vec<_> = places.filter(|(_, own)| !own.is_empty()).collect();
        let mut notes = self.notes.clone();
        let code = |own: &Diagnostic| own.code.as_deref() == Some("not-random");
        // These name trials by a position that is not that of the question.
        notes.extend(fit.warnings.iter().filter(|own| !code(own)).cloned());
        let values: Vec<f64> = fit.parameters.iter().map(|own| own.value).collect();
        let mut trials: Vec<Vec<FittedSeries>> = Vec::new();
        for (k, trial) in self.trials.iter().enumerate() {
            let mut own = match self.compute(k, &values) {
                Ok(own) => own,
                Err(error) => {
                    let text = format!(
                        "with these parameters, the run of `{}` fails: {}",
                        trial.name,
                        error.message()
                    );
                    notes.push(Diagnostic::warning("check-failed", text));
                    Vec::new()
                }
            };
            for pattern in &fit.patterns {
                let (place, series) = &places[pattern.trial];
                if *place == k
                    && let Some(own) = own.get_mut(series[pattern.measurement])
                {
                    own.pattern = Some(pattern.clone());
                }
            }
            trials.push(own);
        }
        let errors = self.fitted_errors(&trials);
        for (trial, found) in self.trials.iter().zip(&mut trials) {
            for (own, series) in found.iter_mut().zip(&trial.series) {
                let fitted = errors.get(series.variable.as_str()).copied();
                own.fails_check = match (own.checked, fitted) {
                    (Some(checked), Some(fitted)) => {
                        let small = 100.0 * trial.run.options().rtol * series.size();
                        checked.mean > small && is_much_larger(checked, fitted, self.unknowns.len())
                    }
                    _ => false,
                };
                notes.extend(self.remarks(trial, series, own, fitted));
            }
        }
        FoundFit { fit, confidence, trials, notes }
    }

    /// The error of each variable in all that the fit has seen.
    fn fitted_errors(&self, found: &[Vec<FittedSeries>]) -> BTreeMap<&str, FitError> {
        let mut all: BTreeMap<&str, FitError> = BTreeMap::new();
        for (trial, found) in self.trials.iter().zip(found) {
            for (series, own) in trial.series.iter().zip(found) {
                let Some(own) = own.fitted else { continue };
                let sum = all.entry(&series.variable).or_insert(FitError {
                    count: 0,
                    mean: 0.0,
                    largest: 0.0,
                });
                *sum = sum.with(own);
            }
        }
        all
    }

    /// What to know about a variable.
    fn remarks(
        &self,
        trial: &FitTrial,
        series: &FitSeries,
        own: &FittedSeries,
        fitted: Option<FitError>,
    ) -> Vec<Diagnostic> {
        let place = match self.trials.as_slice() {
            [_] => String::new(),
            _ => format!(" in `{}`", trial.name),
        };
        let name = &series.variable;
        let mut notes = Vec::new();
        if own.pattern.is_some() {
            let text = format!("what is left of `{name}`{place} is not random");
            notes.push(Diagnostic::warning("not-random", text).help(
                "the model does not follow the measurement, or its errors depend on each other; \
                 the intervals are too narrow",
            ));
        }
        if let (Some(checked), true) = (own.checked, own.fails_check) {
            let shown = |own: f64| answer::difference(own, &series.scale);
            let fitted = fitted.map_or(String::new(), |own| {
                format!(", much larger than that of {} in the fitted data", shown(own.mean))
            });
            let error = shown(checked.mean);
            let of = place.replacen(" in ", " of ", 1);
            let text = format!("the error of `{name}` in the check data{of} is {error}{fitted}");
            notes.push(Diagnostic::warning("check-failed", text).help(
                "the parameters or the model do not hold there; look at the curves before you \
                 use them",
            ));
        }
        notes
    }
}

/// Runs a trial with some values of parameters in SI units.
fn compute<'n>(
    trial: &FitTrial,
    values: impl Iterator<Item = (&'n str, f64)>,
) -> Result<Vec<FittedSeries>, Error> {
    let mut run = trial.run.duplicate()?;
    for (name, value) in values {
        run.set(name, value, None)?;
    }
    let stop = run.options().stop;
    let points = trial.series.iter().flat_map(|own| &own.points);
    let mut times: Vec<f64> = points.map(|own| own.time).filter(|time| *time <= stop).collect();
    times.sort_by(f64::total_cmp);
    times.dedup();
    let names: Vec<&str> = trial.series.iter().map(|own| own.variable.as_str()).collect();
    let values = run.sensitivities(&names, &[], &times)?.values;
    let series = trial.series.iter().enumerate().map(|(column, series)| {
        let value = |own: &FitPoint| {
            let row = times.binary_search_by(|time| time.total_cmp(&own.time)).ok()?;
            values.get(row, column)
        };
        let computed: Vec<Option<f64>> = series.points.iter().map(value).collect();
        let error = |wanted| {
            let all = series.points.iter().zip(&computed);
            let all = all.filter(|(own, _)| own.used == wanted);
            let all = all.filter_map(|(own, value)| Some((*value)? - own.measured));
            FitError::new(&all.collect::<Vec<_>>())
        };
        let (fitted, checked) = (error(PointUse::Fit), error(PointUse::Check));
        FittedSeries { computed, fitted, checked, fails_check: false, pattern: None }
    });
    Ok(series.collect())
}
