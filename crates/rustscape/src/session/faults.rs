//! Faults of models: which there are, when they began, and studies of many.

use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::{
    Channel, CompileOptions, CompiledModel, Error, Model, Options, Outcome, Project, Results,
    SampleOutcome, Simulation, SweepOptions, severity,
};
use crate::analysis::in_parallel;
use crate::language::model::ChosenFault;
use crate::results::ExportUnits;
use crate::solver::Progress as Ended;
use crate::{Diagnostic, FAULT_MODES, Origin};

/// A fault that a part of a model states.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fault {
    /// The name that chooses it, such as `drive.lamp.open`.
    pub name: String,
    /// What it is, in the words of the model file.
    pub description: String,
    /// Its own parameters: name, default as it is written, and description.
    pub parameters: Vec<(String, String, String)>,
    /// Whether it can grow slowly, with `growth`.
    pub grows: bool,
}

/// The begin or the end of a fault during a run.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FaultChange {
    /// The name of the fault.
    pub fault: String,
    /// The time in seconds.
    pub time: f64,
    /// Whether it began, or else ended.
    pub began: bool,
}

/// What a study of faults computes: a run without faults, and one for each case.
#[derive(Clone, Default)]
pub struct FaultStudy {
    /// The component, or none for the only one.
    pub component: Option<String>,
    /// Values of parameters, as for [`Project::model`].
    pub overrides: Vec<(String, String)>,
    /// Texts such as `lamp.open(from = 2 ms)`. Faults with ` + ` between them act
    /// together. Without cases, there is one for each fault that the parts of the
    /// model state.
    pub cases: Vec<String>,
    /// Variables whose value at the end is compared. `max(NAME)` and `min(NAME)`
    /// are the largest and the smallest value during the run. Without outputs,
    /// these are the declared outputs of the component.
    pub outputs: Vec<String>,
    /// How each model is compiled.
    pub compile: CompileOptions,
    /// How each model runs. What it records and how often matters only with
    /// [`keep`](SweepOptions::keep); the extremes are then those of the recorded
    /// points.
    pub run: Options,
    /// Threads, progress, and whether to keep all results.
    pub sweep: SweepOptions,
}

/// One run of a study of faults.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FaultCase {
    /// The faults as they were given; empty for the run without faults.
    pub faults: String,
    /// When faults began and ended, also if the run failed later.
    pub changes: Vec<FaultChange>,
    /// The outputs in SI units, or why there are none.
    pub outcome: SampleOutcome<Vec<f64>>,
    /// The recorded results, if they were to be kept.
    pub results: Option<Results>,
}

/// What a study of faults found. The first case is the model without faults, the
/// others are in the order of the study.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct FaultTable {
    /// The outputs with their units.
    pub outputs: Vec<Channel>,
    /// All runs.
    pub cases: Vec<FaultCase>,
}

/// The text of a name without spaces.
fn canonical(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace()).collect()
}

/// What an error says about a fault before the run begins.
pub(super) const CHOSEN: &str = "this fault is chosen";

/// Notes in an error what is known about the chosen faults.
pub(super) fn blame(
    mut error: Vec<Diagnostic>,
    faults: impl Iterator<Item = (String, String)>,
) -> Vec<Diagnostic> {
    let main = error.iter_mut().find(|message| message.severity == crate::Severity::Error);
    if let Some(main) = main {
        for (name, state) in faults {
            let place =
                Origin::Source { file: format!("fault `{name}`").into(), line: 1, column: 1 };
            main.labels.push((place, state));
        }
    }
    error
}

impl Model {
    /// The faults that the parts of this model state, whether or not they are
    /// chosen, in the order of the parts.
    ///
    /// Wires and nodes need no statement: `open(coil.p)` and `touch(a.p, b.n)`
    /// are faults of every model.
    #[must_use]
    pub fn stated_faults(&self) -> Vec<Fault> {
        let parts = self.equations().faults.iter();
        let faults = parts.flat_map(|part| part.faults.iter().map(move |own| (&part.path, own)));
        faults
            .map(|(path, own)| Fault {
                name: if path.is_empty() {
                    own.name.clone()
                } else {
                    format!("{path}.{}", own.name)
                },
                description: own.description.clone(),
                parameters: own
                    .parameters
                    .iter()
                    .map(|p| (p.name.clone(), p.default.clone(), p.description.clone()))
                    .collect(),
                grows: own.grows,
            })
            .collect()
    }

    /// The faults that were chosen for this model.
    #[must_use]
    pub fn chosen_faults(&self) -> &[ChosenFault] {
        self.source().faults()
    }
}

impl CompiledModel {
    /// The faults that were chosen for this model.
    #[must_use]
    pub fn chosen_faults(&self) -> &[ChosenFault] {
        self.source().faults()
    }
}

impl Simulation {
    /// Begins a fault that was chosen with `from = call`, from the present time
    /// on.
    ///
    /// # Errors
    ///
    /// Fails if the fault was not chosen for the model, or begins by itself.
    pub fn start_fault(&mut self, name: &str) -> Outcome<()> {
        self.call_fault(name, 1.0)
    }

    /// Ends a fault that [`start_fault`](Self::start_fault) began.
    ///
    /// # Errors
    ///
    /// Fails like `start_fault`.
    pub fn end_fault(&mut self, name: &str) -> Outcome<()> {
        self.call_fault(name, 0.0)
    }

    fn call_fault(&mut self, name: &str, value: f64) -> Outcome<()> {
        let name = canonical(name);
        let chosen = self.model().chosen_faults();
        let Some(fault) = chosen.iter().find(|own| own.name == name) else {
            let text = format!("the fault `{name}` was not chosen for this model");
            let names: Vec<String> = chosen.iter().map(|own| format!("`{}`", own.name)).collect();
            let help = if names.is_empty() {
                format!("choose `{name}(from = call)` before compiling")
            } else {
                format!("those chosen are {}", names.join(", "))
            };
            return Err(Diagnostic::error("unknown-fault", text).help(help).into());
        };
        let Some(call) = fault.call.clone() else {
            let text = format!("the fault `{name}` waits for no call");
            return Err(Diagnostic::error("invalid-request", text)
                .help(format!("choose it as `{name}(from = call)` before compiling"))
                .into());
        };
        self.set(&call, value, None)
    }

    /// When the chosen faults began and ended so far, in the order of time.
    /// Charts find these moments to within 1e-10 s.
    #[must_use]
    pub fn fault_changes(&self) -> Vec<FaultChange> {
        let chosen = self.model().chosen_faults();
        if chosen.is_empty() {
            return Vec::new();
        }
        let is_active = |mode: Option<&str>| mode == Some(FAULT_MODES[1]);
        let changes = self.results.mode_changes().into_iter();
        let own = changes.filter(|change| chosen.iter().any(|fault| fault.name == change.chart));
        own.filter_map(|change| {
            let (before, began) = (is_active(change.from.as_deref()), is_active(Some(&change.to)));
            let (fault, time) = (change.chart, change.time);
            (before != began).then_some(FaultChange { fault, time, began })
        })
        .collect()
    }

    /// The chosen faults with what is known about each at the last good step.
    pub(super) fn state_of_faults(&self) -> Vec<(String, String)> {
        let changes = self.fault_changes();
        let state = |name: &str| match changes.iter().rfind(|change| change.fault == name) {
            Some(last) if last.began => {
                format!("this fault is active since {} s", short(last.time))
            }
            Some(last) => format!("this fault ended at {} s", short(last.time)),
            None if self.is_started() => {
                format!("this fault had not begun at the last good step, {} s", short(self.time()))
            }
            None => CHOSEN.to_owned(),
        };
        let chosen = self.model().chosen_faults().iter();
        chosen.map(|own| (own.name.clone(), state(&own.name))).collect()
    }
}

/// What is compared of a run.
#[derive(Debug, Clone)]
enum Watched {
    End(String),
    Largest(String),
    Smallest(String),
}

impl Watched {
    fn new(text: &str, model: &CompiledModel) -> Self {
        let text = text.trim();
        if model.unit(text).is_none()
            && let Some((word, name)) = text.strip_suffix(')').and_then(|own| own.split_once('('))
        {
            let name = name.trim().to_owned();
            match word.trim() {
                "max" => return Self::Largest(name),
                "min" => return Self::Smallest(name),
                _ => {}
            }
        }
        Self::End(text.to_owned())
    }

    fn name(&self) -> &str {
        let (Self::End(name) | Self::Largest(name) | Self::Smallest(name)) = self;
        name
    }

    fn channel(&self, model: &CompiledModel) -> Outcome<Channel> {
        let channel = Channel::new(self.name(), &model.known_unit(self.name())?);
        let name = match self {
            Self::End(name) => name.clone(),
            Self::Largest(name) => format!("max({name})"),
            Self::Smallest(name) => format!("min({name})"),
        };
        Ok(Channel { name, ..channel })
    }

    fn value(&self, run: &Simulation) -> Outcome<f64> {
        let best = |start: f64, choose: fn(f64, f64) -> f64| -> Outcome<f64> {
            let values = run.results().values(self.name(), None)?;
            Ok(values.into_iter().fold(start, choose))
        };
        match self {
            Self::End(name) => run.value(name, None),
            Self::Largest(_) => best(f64::NEG_INFINITY, f64::max),
            Self::Smallest(_) => best(f64::INFINITY, f64::min),
        }
    }
}

impl Project {
    /// Builds a component like [`model`](Self::model), with faults.
    ///
    /// Each text chooses one, such as `lamp.drift(factor = 3, from = 2 ms)`,
    /// `open(coil.p)`, or `touch(a.p, b.n, from = call)`, or several with ` + `
    /// between them. The results have a mode chart with the name of each. See
    /// `docs/faults.md`.
    ///
    /// ```
    /// # use rustscape::session::{CompileOptions, Options, Project};
    /// let text = "
    /// component tank
    ///   parameters
    ///     area = {2, 'm^2'};
    ///     pump = {0.1, 'm^3/s'}; % What flows in
    ///   end
    ///   variables
    ///     level = {value = {0, 'm'}, priority = priority.high};
    ///   end
    ///   equations
    ///     area*der(level) == pump;
    ///   end
    ///   faults
    ///     fault worn % The pump gets weaker
    ///       parameters
    ///         rest = 0.5; % What is left of the flow
    ///       end
    ///       changes
    ///         pump = pump*(1 - (1 - rest)*severity);
    ///       end
    ///     end
    ///   end
    /// end";
    /// let project = Project::from_text("tank.scape", text);
    /// let model = project.model_with_faults(None, &[], &["worn(rest = 0.2, from = 10 s)"])?;
    /// let mut run = model.compile(&CompileOptions::default())?.simulate(&Options::until(20.0))?;
    /// run.run()?;
    /// assert!((run.value("level", None)? - (0.5 + 0.1)).abs() < 1e-6);
    /// assert!((run.fault_changes()[0].time - 10.0).abs() < 1e-9);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails like [`model`](Self::model), if a fault does not exist or does not
    /// fit, and for programs in Verilog, which state none.
    pub fn model_with_faults(
        &self,
        component: Option<&str>,
        overrides: &[(&str, &str)],
        faults: &[&str],
    ) -> Outcome<Model> {
        self.build(component, overrides, faults)
    }

    /// Runs a model without faults and with each of several cases of faults, on
    /// all processors, and compares outputs.
    ///
    /// The result is the same for any number of threads. A case that cannot be
    /// computed is in the table with its reason, and the others go on.
    ///
    /// # Errors
    ///
    /// Fails if the study has a mistake: the model cannot be built, a fault or an
    /// output does not exist, or a fault waits for a call, since nobody calls it.
    pub fn fault_study(&self, study: &FaultStudy) -> Outcome<FaultTable> {
        self.fault_study_with(study, |_| Ok(()))
    }

    /// Like [`fault_study`](Self::fault_study), but prepares each simulation
    /// first, for example with functions for its inputs.
    ///
    /// # Errors
    ///
    /// Fails like `fault_study`.
    pub fn fault_study_with(
        &self,
        study: &FaultStudy,
        prepare: impl Fn(&mut Simulation) -> Outcome<()> + Sync,
    ) -> Outcome<FaultTable> {
        let overrides: Vec<(&str, &str)> =
            study.overrides.iter().map(|(name, value)| (&**name, &**value)).collect();
        let component = study.component.as_deref();
        let healthy = self.model(component, &overrides)?;
        let compiled = healthy.compile(&study.compile)?;
        let mut outputs = study.outputs.clone();
        if outputs.is_empty() {
            outputs = healthy.outputs();
        }
        if outputs.is_empty() {
            let text = "the study has no outputs to compare";
            let help = "name variables, such as `lamp.i` or `max(lamp.i)`";
            return Err(Diagnostic::error("invalid-request", text).help(help).into());
        }
        let watched: Vec<Watched> =
            outputs.iter().map(|text| Watched::new(text, &compiled)).collect();
        let channels =
            watched.iter().map(|own| own.channel(&compiled)).collect::<Outcome<Vec<_>>>()?;
        let mut cases = vec![String::new()];
        cases.extend(study.cases.iter().map(|text| text.trim().to_owned()));
        if study.cases.is_empty() {
            cases.extend(healthy.stated_faults().into_iter().map(|own| own.name));
        }
        if let Some(position) = cases.iter().skip(1).position(String::is_empty) {
            let text = format!("case {} of the study names no fault", position + 1);
            let help = "the run without faults is always a part of the study";
            return Err(Diagnostic::error("invalid-fault", text).help(help).into());
        }
        let options = options(study, &watched);
        let study = Prepared { study, watched, options, prepare };
        // After the first case with a mistake, no others are begun. Those before
        // it have been, so the first of all is found with any number of threads.
        let wrong = AtomicUsize::new(usize::MAX);
        let mut found =
            in_parallel(cases.len(), &study.study.sweep.for_analysis(), |index, thread| {
                if wrong.load(Ordering::SeqCst) < index {
                    return None;
                }
                let faults = &cases[index];
                let model = if index == 0 {
                    Ok(healthy.clone())
                } else {
                    self.model_for_study(component, &overrides, faults)
                };
                let case = model.map(|model| study.case(&model, faults, thread));
                if case.is_err() {
                    wrong.fetch_min(index, Ordering::SeqCst);
                }
                Some((index, case))
            });
        found.sort_by_key(|(index, _)| *index);
        let cases = found.into_iter().map(|(_, case)| case).collect::<Outcome<Vec<_>>>()?;
        Ok(FaultTable { outputs: channels, cases })
    }

    fn model_for_study(
        &self,
        component: Option<&str>,
        overrides: &[(&str, &str)],
        faults: &str,
    ) -> Outcome<Model> {
        let model = self.model_with_faults(component, overrides, &[faults])?;
        if let Some(waiting) = model.chosen_faults().iter().find(|own| own.call.is_some()) {
            let text =
                format!("the fault `{}` waits for a call, but a study makes none", waiting.name);
            let help = "let it begin at a time or with a condition";
            return Err(Diagnostic::error("invalid-fault", text).help(help).into());
        }
        Ok(model)
    }
}

/// How the runs of a study go.
fn options(study: &FaultStudy, watched: &[Watched]) -> Options {
    let mut options = study.run.clone();
    let extremes = watched.iter().filter(|own| !matches!(own, Watched::End(_)));
    if study.sweep.keep {
        // An extreme is found among what is recorded.
        if !options.record.is_empty() {
            options.record.extend(extremes.map(|own| own.name().to_owned()));
        }
        return options;
    }
    options.record.clone_from(&vec!["**".to_owned()]);
    options.without.clear();
    let only_end = extremes.count() == 0;
    // Only the end matters, or else every step. The begin of faults is noted in
    // any case.
    options.interval = Some(options.stop).filter(|stop| only_end && *stop > 0.0);
    options.events = false;
    options
}

struct Prepared<'s, P> {
    study: &'s FaultStudy,
    watched: Vec<Watched>,
    options: Options,
    prepare: P,
}

impl<P: Fn(&mut Simulation) -> Outcome<()>> Prepared<'_, P> {
    fn case(&self, model: &Model, faults: &str, thread: usize) -> FaultCase {
        let mut case = FaultCase {
            faults: faults.to_owned(),
            changes: Vec::new(),
            outcome: SampleOutcome::Cancelled,
            results: None,
        };
        if self.study.sweep.stop.is_stopped() {
            return case;
        }
        let run = std::panic::AssertUnwindSafe(|| self.run(model, thread, &mut case));
        let result = std::panic::catch_unwind(run).unwrap_or_else(|_| {
            Err(Diagnostic::error("host-function-failed", "a function of the program panicked")
                .into())
        });
        if !self.study.sweep.stop.is_stopped() {
            case.outcome = match result {
                Ok(outputs) => SampleOutcome::Done(outputs),
                Err(error) => SampleOutcome::Failed(error),
            };
        }
        case
    }

    fn run(&self, model: &Model, thread: usize, case: &mut FaultCase) -> Outcome<Vec<f64>> {
        let mut run = model.compile(&self.study.compile)?.simulate(&self.options)?;
        (self.prepare)(&mut run)?;
        let ended = self.study.sweep.stop.during(thread, run.canceller(), || run.run());
        case.changes = run.fault_changes();
        if self.study.sweep.keep {
            case.results = Some(run.results());
        }
        if ended? == Ended::Cancelled {
            // The study knows that it was stopped.
            return Ok(Vec::new());
        }
        self.watched.iter().map(|own| own.value(&run)).collect()
    }
}

impl FaultCase {
    /// When a fault first began, in seconds.
    #[must_use]
    pub fn began(&self) -> Option<f64> {
        self.changes.iter().find(|change| change.began).map(|change| change.time)
    }

    /// When the last fault ended, if none was active at the end.
    #[must_use]
    pub fn ended(&self) -> Option<f64> {
        let mut active: Vec<&str> = Vec::new();
        for change in &self.changes {
            if change.began {
                active.push(&change.fault);
            } else {
                active.retain(|own| *own != change.fault);
            }
        }
        self.changes.last().filter(|_| active.is_empty()).map(|change| change.time)
    }

    /// `done`, `failed` or `cancelled`.
    #[must_use]
    pub fn status(&self) -> &'static str {
        match &self.outcome {
            SampleOutcome::Done(_) => "done",
            SampleOutcome::Failed(_) => "failed",
            SampleOutcome::Cancelled => "cancelled",
        }
    }

    /// The outputs in SI units, if the run came to its end.
    #[must_use]
    pub fn values(&self) -> Option<&[f64]> {
        match &self.outcome {
            SampleOutcome::Done(values) => Some(values),
            _ => None,
        }
    }

    /// Why there are no values.
    #[must_use]
    pub fn error(&self) -> Option<&Error> {
        match &self.outcome {
            SampleOutcome::Failed(error) => Some(error),
            _ => None,
        }
    }
}

/// A field of a table, in quotes if necessary.
fn quote(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// A number with as many digits as a person needs.
fn short(value: f64) -> String {
    if value == 0.0 || (1e-3..1e6).contains(&value.abs()) {
        let digits = if value == 0.0 { 0 } else { 5 - magnitude(value) };
        let text = format!("{value:.*}", usize::try_from(digits.max(0)).unwrap_or(0));
        if text.contains('.') {
            return text.trim_end_matches('0').trim_end_matches('.').to_owned();
        }
        text
    } else {
        let text = format!("{value:.5e}");
        match text.split_once('e') {
            Some((digits, power)) if digits.contains('.') => {
                let digits = digits.trim_end_matches('0').trim_end_matches('.');
                format!("{digits}e{power}")
            }
            _ => text,
        }
    }
}

#[allow(clippy::cast_possible_truncation)] // The argument is between 1e-3 and 1e6.
fn magnitude(value: f64) -> i32 {
    value.abs().log10().floor() as i32
}

impl FaultTable {
    fn unit(&self, output: usize, units: ExportUnits) -> &str {
        let own = &self.outputs[output];
        if units == ExportUnits::Si { &own.si_unit } else { &own.unit }
    }

    /// The outputs of a case in the wanted units.
    fn converted(&self, case: &FaultCase, units: ExportUnits) -> Option<Vec<f64>> {
        let values = case.values()?.iter().zip(&self.outputs).enumerate();
        let convert = |(position, (value, own)): (usize, (&f64, &Channel))| {
            let unit = super::quantity::parse(&own.unit).ok()?;
            let wanted = self.unit(position, units);
            super::quantity::from_si(&own.name, &unit, *value, Some(wanted)).ok()
        };
        if units == ExportUnits::Si {
            return Some(case.values()?.to_vec());
        }
        values.map(convert).collect()
    }

    /// The table as comma-separated values: a line for each case with the
    /// faults, when the first began and the last ended in seconds, how the run
    /// went, the outputs, and why there are none. Numbers have as many digits as
    /// are needed to read back the same value.
    #[must_use]
    pub fn to_csv(&self, units: ExportUnits) -> String {
        let mut text = "fault,began [s],ended [s],status".to_owned();
        for (position, own) in self.outputs.iter().enumerate() {
            let title = format!("{} [{}]", own.name, self.unit(position, units));
            let _ = write!(text, ",{}", quote(&title));
        }
        text += ",reason\n";
        let number = |value: Option<f64>| value.map_or_else(String::new, |own| format!("{own:?}"));
        for case in &self.cases {
            let _ = write!(
                text,
                "{},{},{},{}",
                quote(&case.faults),
                number(case.began()),
                number(case.ended()),
                case.status()
            );
            match self.converted(case, units) {
                Some(values) => values.iter().for_each(|value| {
                    let _ = write!(text, ",{value:?}");
                }),
                None => text.extend(self.outputs.iter().map(|_| ',')),
            }
            let reason = case.error().map_or_else(String::new, |error| quote(&reason(error)));
            let _ = writeln!(text, ",{reason}");
        }
        text
    }

    /// The table in JSON: `outputs` with names and units, and `cases` with all
    /// begins and ends of faults, the values in the order of the outputs, and
    /// errors. Numbers that JSON cannot write are `null`.
    #[must_use]
    pub fn to_json(&self, units: ExportUnits) -> String {
        let outputs: Vec<_> = (0..self.outputs.len())
            .map(|k| serde_json::json!({"name": self.outputs[k].name, "unit": self.unit(k, units)}))
            .collect();
        let case = |case: &FaultCase| {
            let changes: Vec<_> = case
                .changes
                .iter()
                .map(|own| {
                    serde_json::json!({
                        "fault": own.fault,
                        "time": own.time,
                        "change": if own.began { "began" } else { "ended" },
                    })
                })
                .collect();
            let messages = |error: &Error| {
                let all = error.messages().iter();
                let all = all.map(|own| {
                    serde_json::json!({
                        "severity": severity(own), "code": own.code, "text": own.to_string(),
                    })
                });
                all.collect::<Vec<_>>()
            };
            serde_json::json!({
                "fault": case.faults,
                "status": case.status(),
                "changes": changes,
                "values": self.converted(case, units),
                "errors": case.error().map(messages),
            })
        };
        let cases: Vec<_> = self.cases.iter().map(case).collect();
        let all = serde_json::json!({"outputs": outputs, "cases": cases});
        serde_json::to_string_pretty(&all).unwrap_or_default() + "\n"
    }

    /// The table for people, with rounded numbers in declared or SI units and a
    /// line for each reason below it.
    #[must_use]
    pub fn to_text(&self, units: ExportUnits) -> String {
        let mut rows = vec![vec!["fault".to_owned(), "began".to_owned(), "ended".to_owned()]];
        for (position, own) in self.outputs.iter().enumerate() {
            rows[0].push(format!("{} [{}]", own.name, self.unit(position, units)));
        }
        let time = |time: Option<f64>| time.map_or_else(|| "-".into(), |t| short(t) + " s");
        for case in &self.cases {
            let name = if case.faults.is_empty() { "(none)" } else { &case.faults };
            let mut row = vec![name.to_owned(), time(case.began()), time(case.ended())];
            match self.converted(case, units) {
                Some(values) => row.extend(values.into_iter().map(short)),
                None => row.extend(self.outputs.iter().map(|_| case.status().to_owned())),
            }
            rows.push(row);
        }
        let width = |column: usize| {
            rows.iter().map(|row| row[column].chars().count()).max().unwrap_or_default()
        };
        let widths: Vec<usize> = (0..rows[0].len()).map(width).collect();
        let mut text = String::new();
        for row in &rows {
            let mut line = format!("{:<1$}", row[0], widths[0]);
            for (field, width) in row.iter().zip(&widths).skip(1) {
                let _ = write!(line, "  {field:>width$}");
            }
            text += line.trim_end();
            text += "\n";
        }
        for case in &self.cases {
            if let Some(error) = case.error() {
                let _ = write!(text, "\n{} failed: {}\n", case.faults_or_none(), reason(error));
            }
        }
        text
    }
}

impl FaultCase {
    fn faults_or_none(&self) -> &str {
        if self.faults.is_empty() { "(none)" } else { &self.faults }
    }
}

/// The first error in one line, with the time that the run had reached.
fn reason(error: &Error) -> String {
    let text = error.message().split_whitespace().collect::<Vec<_>>().join(" ");
    match error.time() {
        Some(time) => format!("[{}] at {time:?} s: {text}", error.code()),
        None => format!("[{}] {text}", error.code()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_for_people_are_short() {
        let cases = [
            (0.0, "0"),
            (1.0, "1"),
            (-2.5, "-2.5"),
            (0.001, "0.001"),
            (123_456.7, "123457"),
            (12.345_678, "12.3457"),
            (1e6, "1e6"),
            (1.23e-9, "1.23e-9"),
            (f64::NAN, "NaN"),
            (f64::INFINITY, "inf"),
            (999_999.99, "1000000"),
        ];
        for (value, text) in cases {
            assert_eq!(short(value), text);
        }
    }

    #[test]
    fn a_name_can_have_spaces() {
        assert_eq!(canonical("touch(a.p, b.n)"), "touch(a.p,b.n)");
    }
}
