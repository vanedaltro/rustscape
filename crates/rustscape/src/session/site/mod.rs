//! The energy that a device takes from the waves at a site in a year.

mod answer;
mod search;
mod sum;
mod table;

use std::collections::BTreeSet;

use super::{
    CompileOptions, CompiledModel, Model, Options, Outcome, Project, Simulation, SweepOptions,
};
use crate::Diagnostic;
use crate::analysis::{Experiment, Measure, in_parallel, measure};
use crate::waves::{Coefficients, Sea, SeaOptions, Spectrum};

pub use search::{SiteBest, SiteSearch};
pub use sum::{MeanPower, YearEnergy};

/// The hours of a year, and of one with a day more.
const YEAR: [f64; 2] = [8760.0, 8784.0];

/// One state of the sea at a site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeaState {
    /// The significant height in metres, or from trough to crest for regular waves.
    pub height: f64,
    /// The period of the peak in seconds, or that of regular waves.
    pub period: f64,
    /// Where the waves go in radians, from `x` towards `y`, if the table says it.
    pub direction: Option<f64>,
    /// How many hours of a year the sea is like this.
    pub hours: f64,
    /// The line of the table.
    pub line: Option<usize>,
}

/// The shape of the seas of a site.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum SeaShape {
    /// One wave.
    Regular,
    /// Many waves with the spectrum JONSWAP and this sharpness; 1 is that of Pierson and
    /// Moskowitz.
    Irregular(f64),
}

/// The coefficients from which the forces on a part of the model come.
#[derive(Debug, Clone)]
pub struct SiteForces {
    /// The name of the part, such as `float`, or none for the model itself.
    pub part: String,
    /// The coefficients.
    pub coefficients: Coefficients,
    /// The numbers of its bodies there, in the order of the part.
    pub bodies: Vec<usize>,
}

/// A question about the energy of a year.
///
/// The model has a sea whose waves are parameters: the parts of the package `marine`
/// have them, and those that `rustscape waves write` makes. Each state of the site
/// takes their place.
#[derive(Clone)]
pub struct SiteStudy {
    /// The component, or none for the only one.
    pub component: Option<String>,
    /// Values of other parameters, as for [`Project::model`].
    pub overrides: Vec<(String, String)>,
    /// How each model is compiled.
    pub compile: CompileOptions,
    /// How each model runs. How long follows from the fields below.
    pub run: Options,
    /// The states.
    pub states: Vec<SeaState>,
    /// The shape of all seas.
    pub shape: SeaShape,
    /// How many waves an irregular sea has.
    pub waves: usize,
    /// How many irregular seas there are for each state.
    pub seeds: usize,
    /// The seed of the first sea. Each further one, also of other states, has the next.
    pub seed: u64,
    /// How long the waves take to grow in seconds, or none for five of the longest periods.
    pub soft_start: Option<f64>,
    /// What is left out at the start of each run in seconds, or none for twice the time in
    /// which the waves grow, or ten of the longest periods if that is longer.
    pub skip: Option<f64>,
    /// Over how many seconds the mean is taken, or none for a hundred of the longest
    /// periods. In regular waves, it is the next even number of periods, and none stands
    /// for ten of the longest periods.
    pub length: Option<f64>,
    /// Coefficients for parts whose forces are parameters too.
    pub forces: Vec<SiteForces>,
    /// The variable with the power that the body gives to the take-off, above zero if it
    /// does. Without a name it is the only one that is called `absorbed`.
    pub absorbed: Option<String>,
    /// The variable with the power that is delivered, such as electrical power. Without
    /// a name it is the only one that is called `delivered`.
    pub delivered: Option<String>,
    /// How many runs at the same time, and who can stop them. `keep` has no meaning here.
    pub sweep: SweepOptions,
}

impl Default for SiteStudy {
    fn default() -> Self {
        Self {
            component: None,
            overrides: Vec::new(),
            compile: CompileOptions::default(),
            run: Options::default(),
            states: Vec::new(),
            shape: SeaShape::Irregular(3.3),
            waves: 200,
            seeds: 5,
            seed: 1,
            soft_start: None,
            skip: None,
            length: None,
            forces: Vec::new(),
            absorbed: None,
            delivered: None,
            sweep: SweepOptions::default(),
        }
    }
}

/// What was found for one state.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct StateYield {
    /// The state.
    pub state: SeaState,
    /// The seeds of its seas; empty for regular waves, and if nothing was computed.
    pub seeds: Vec<u64>,
    /// Over how many seconds of each run the mean was taken.
    pub averaged: f64,
    /// The mean power absorbed, if it was asked for and all runs succeeded.
    pub absorbed: Option<MeanPower>,
    /// The mean power delivered, likewise.
    pub delivered: Option<MeanPower>,
    /// Why it failed: the state then counts nowhere. Empty if all is well.
    pub errors: Vec<Diagnostic>,
    /// What to know about its runs.
    pub warnings: Vec<Diagnostic>,
}

impl StateYield {
    /// Whether it was computed. A state without hours is not.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.absorbed.is_some() || self.delivered.is_some()
    }
}

/// The energy of a year at a site.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SiteYield {
    /// All states in the order of the question.
    pub states: Vec<StateYield>,
    /// The variable with the power absorbed.
    pub absorbed: Option<String>,
    /// The variable with the power delivered.
    pub delivered: Option<String>,
    /// How long the waves grew in seconds.
    pub soft_start: f64,
    /// What was left out at the start of each run in seconds.
    pub skipped: f64,
    /// What to know about the answer.
    pub notes: Vec<Diagnostic>,
}

impl SiteYield {
    /// The energy absorbed in a year, without the states that failed. None if nothing is
    /// known, which is not the same as no energy.
    #[must_use]
    pub fn absorbed(&self) -> Option<YearEnergy> {
        self.sum(|own| own.absorbed)
    }

    /// The energy delivered in a year, likewise.
    #[must_use]
    pub fn delivered(&self) -> Option<YearEnergy> {
        self.sum(|own| own.delivered)
    }

    fn sum(&self, pick: fn(&StateYield) -> Option<MeanPower>) -> Option<YearEnergy> {
        let known = self.states.iter().filter_map(|own| Some((own.state.hours, pick(own)?)));
        (known.clone().count() > 0).then(|| YearEnergy::of(known))
    }

    /// The states that failed.
    pub fn failed(&self) -> impl Iterator<Item = (usize, &StateYield)> {
        self.states.iter().enumerate().filter(|(_, own)| !own.errors.is_empty())
    }

    /// The hours of all states.
    #[must_use]
    pub fn hours(&self) -> f64 {
        self.states.iter().map(|own| own.state.hours).sum()
    }
}

fn unusable(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("invalid-site", text)
}

/// A run for one sea of a state.
struct Job {
    state: usize,
    seed: Option<u64>,
    /// When it ends in seconds.
    stop: f64,
    /// The sea as values of parameters, or why there is none.
    sea: Result<Vec<(String, String)>, Diagnostic>,
    warnings: Vec<Diagnostic>,
}

/// A study whose model is known.
struct Plan<'a> {
    project: &'a Project,
    study: &'a SiteStudy,
    model: Model,
    compiled: CompiledModel,
    absorbed: Option<String>,
    delivered: Option<String>,
    soft_start: f64,
    skip: f64,
    jobs: Vec<Job>,
    /// What to know about the model.
    notes: Vec<Diagnostic>,
}

/// The parts of a model that have waves as parameters, by what stands before the names.
fn seas(names: &BTreeSet<String>) -> Vec<String> {
    let all = names.iter().filter_map(|own| own.strip_suffix("frequencies"));
    let all = all.filter(|own| own.is_empty() || own.ends_with('.'));
    let has = |part: &str, name: &str| names.contains(&format!("{part}{name}"));
    all.filter(|own| has(own, "heights") && has(own, "phases")).map(ToOwned::to_owned).collect()
}

fn as_float(count: usize) -> f64 {
    u32::try_from(count).map_or(f64::INFINITY, f64::from)
}

/// The variable for a power.
fn power(compiled: &CompiledModel, given: Option<&str>, usual: &str) -> Outcome<Option<String>> {
    let all = compiled.variables();
    let is_power = |unit: &str| {
        let watt = super::quantity::parse("W");
        let own = super::quantity::parse(unit);
        matches!((watt, own), (Ok(watt), Ok(own)) if own.is_commensurate(&watt))
    };
    if let Some(name) = given {
        let Some(own) = all.iter().find(|own| own.name == name) else {
            let powers = all.iter().filter(|own| is_power(&own.unit)).take(12);
            let powers: Vec<String> = powers.map(|own| format!("`{}`", own.name)).collect();
            let error = Diagnostic::error("unknown-name", format!("there is no variable `{name}`"));
            let help = format!("variables with a power: {}", powers.join(", "));
            return Err(if powers.is_empty() { error } else { error.help(help) }.into());
        };
        if !is_power(&own.unit) {
            let text = format!("`{name}` is in `{}` and is no power", own.unit);
            return Err(Diagnostic::error("unit-mismatch", text).into());
        }
        return Ok(Some(name.to_owned()));
    }
    let fits = |name: &str| name == usual || name.ends_with(&format!(".{usual}"));
    let found: Vec<&str> = all
        .iter()
        .filter(|own| is_power(&own.unit) && fits(&own.name))
        .map(|own| own.name.as_str())
        .collect();
    // A part says what those inside it do, so the outermost one is meant.
    let holds = |own: &str| {
        let part = &own[..own.len() - usual.len()];
        found.iter().all(|other| other.starts_with(part))
    };
    match found.iter().find(|own| holds(own)) {
        Some(one) => Ok(Some((*one).to_owned())),
        None if found.is_empty() => Ok(None),
        None => {
            let text = format!("several variables are called `{usual}`: `{}`", found.join("`, `"));
            Err(unusable(text).help("choose one of them, or a variable with their sum").into())
        }
    }
}

impl<'a> Plan<'a> {
    fn new(project: &'a Project, study: &'a SiteStudy) -> Outcome<Self> {
        if study.states.is_empty() {
            return Err(unusable("a site needs at least one state of its sea").into());
        }
        let irregular = matches!(study.shape, SeaShape::Irregular(_));
        if irregular && !(1..=1000).contains(&study.seeds) {
            return Err(unusable("there must be between 1 and 1000 seas for each state").into());
        }
        let longest = study.states.iter().filter(|own| own.hours > 0.0);
        let longest = longest.map(|own| own.period).fold(0.0, f64::max);
        let soft_start = study.soft_start.unwrap_or(5.0 * longest);
        let skip = study.skip.unwrap_or((2.0 * soft_start).max(10.0 * longest));
        let length = study.length.unwrap_or(if irregular { 100.0 } else { 10.0 } * longest);
        let good = |own: f64| own >= 0.0 && own.is_finite();
        if !(good(soft_start) && good(skip) && good(length) && (length > 0.0 || longest <= 0.0)) {
            return Err(unusable("the times of a site must be numbers and not below zero").into());
        }
        if skip < soft_start {
            let text = format!(
                "the mean begins after {skip} s, while the waves still grow until {soft_start} s"
            );
            return Err(unusable(text).help("leave out at least the soft start").into());
        }
        let given: Vec<(&str, &str)> =
            study.overrides.iter().map(|(name, value)| (&**name, &**value)).collect();
        let model = project.model(study.component.as_deref(), &given)?;
        let compiled = model.compile(&study.compile)?;
        let absorbed = power(&compiled, study.absorbed.as_deref(), "absorbed")?;
        let delivered = power(&compiled, study.delivered.as_deref(), "delivered")?;
        if absorbed.is_none() && delivered.is_none() {
            let text = format!("`{}` has no power called `absorbed` or `delivered`", model.name());
            let help = "name the variable with the power of the take-off";
            return Err(unusable(text).help(help).into());
        }
        let mut own = Self {
            project,
            study,
            model,
            compiled,
            absorbed,
            delivered,
            soft_start,
            skip,
            jobs: Vec::new(),
            notes: Vec::new(),
        };
        own.jobs = own.plan(length)?;
        Ok(own)
    }

    /// The runs for all states with hours.
    fn plan(&mut self, length: f64) -> Outcome<Vec<Job>> {
        let study = self.study;
        // Lists have a name for each element.
        let whole = |own: &str| match own.rfind('(') {
            Some(place) if own.ends_with(')') => own[..place].to_owned(),
            _ => own.to_owned(),
        };
        let names: BTreeSet<String> =
            self.model.parameters().iter().map(|own| whole(&own.name)).collect();
        let (parts, fixed): (Vec<String>, Vec<String>) =
            seas(&names).into_iter().partition(|part| self.is_open(part));
        for part in fixed.iter().filter(|own| !own.is_empty() && !parts.is_empty()) {
            let text = format!(
                "the waves in `{}` cannot be set from outside and stay as they are",
                part.trim_end_matches('.')
            );
            self.notes.push(Diagnostic::warning("invalid-site", text));
        }
        if parts.is_empty() {
            let text = format!("`{}` has no waves that a sea could replace", self.model.name());
            let help = "a part needs the parameters `frequencies`, `heights` and `phases`, as those \
                        of `marine` and of `rustscape waves write --sea` have them, and must let \
                        others set them";
            return Err(unusable(text).help(help).into());
        }
        for own in &study.forces {
            if !parts.iter().any(|part| part.trim_end_matches('.') == own.part) {
                let known: Vec<&str> = parts.iter().map(|own| own.trim_end_matches('.')).collect();
                let text = format!("there are no waves in `{}`", own.part);
                let help = format!("there are some in `{}`", known.join("`, `"));
                return Err(unusable(text).help(help).into());
            }
        }
        for (name, _) in &study.overrides {
            let ends = ["frequencies", "heights", "phases", "soft_start"];
            if parts.iter().any(|part| ends.iter().any(|end| *name == format!("{part}{end}"))) {
                let text = format!("`{name}` belongs to the sea, which comes from the table");
                return Err(unusable(text).into());
            }
        }
        let mut jobs = Vec::new();
        for (state, own) in study.states.iter().enumerate() {
            let seeds = match study.shape {
                SeaShape::Regular => vec![None],
                SeaShape::Irregular(_) => (0..study.seeds)
                    .map(|k| Some(study.seed.wrapping_add((state * study.seeds + k) as u64)))
                    .collect(),
            };
            if own.hours <= 0.0 {
                continue;
            }
            let length = match study.shape {
                // An even number of periods, so that both halves have whole ones.
                SeaShape::Regular => 2.0 * (0.5 * length / own.period).ceil().max(1.0) * own.period,
                SeaShape::Irregular(_) => length,
            };
            for seed in seeds {
                let stop = self.skip + length;
                let mut warnings = Vec::new();
                let sea = self.sea(own, seed, &names, &parts, (stop, &mut warnings));
                jobs.push(Job { state, seed, stop, sea, warnings });
            }
        }
        Ok(jobs)
    }

    /// Whether the waves of a part can be set, and are not made or hidden by the model.
    fn is_open(&self, part: &str) -> bool {
        let name = format!("{part}frequencies");
        let given = self.study.overrides.iter().map(|(name, value)| (&**name, &**value));
        let given: Vec<(&str, &str)> = given.chain([(&*name, "{1, 'rad/s'}")]).collect();
        // It may have another size, which is another error.
        let tried = self.project.model(self.study.component.as_deref(), &given);
        tried.is_ok() || tried.is_err_and(|error| error.code() != "access")
    }

    /// The values of parameters that make the sea of a state.
    fn sea(
        &self,
        state: &SeaState,
        seed: Option<u64>,
        names: &BTreeSet<String>,
        parts: &[String],
        (stop, warnings): (f64, &mut Vec<Diagnostic>),
    ) -> Result<Vec<(String, String)>, Diagnostic> {
        let study = self.study;
        let mut options = SeaOptions::default();
        // Every part gets the same waves, so all coefficients must have them.
        for own in &study.forces {
            let known = SeaOptions::of(&own.coefficients);
            options.lowest = options.lowest.max(known.lowest);
            options.highest = match (options.highest, known.highest) {
                (Some(a), Some(b)) => Some(f64::min(a, b)),
                (a, b) => a.or(b),
            };
            (options.depth, options.gravity) = (known.depth, known.gravity);
        }
        options.waves = study.waves;
        options.seed = seed.unwrap_or(options.seed);
        options.direction = state.direction.unwrap_or(0.0);
        options.soft_start = self.soft_start;
        let sea = match study.shape {
            // A sea without height has no spectrum.
            SeaShape::Irregular(sharpness) if state.height > 0.0 => {
                let spectrum = Spectrum::jonswap(state.height, state.period, sharpness)?;
                Sea::irregular(&spectrum, &options)?
            }
            _ => Sea::regular(state.height, state.period, &options)?,
        };
        if sea.left_out > 0.005 {
            let part = 100.0 * sea.left_out;
            let text = format!(
                "{part:.1} % of the energy of the sea is outside the frequencies of the \
                 coefficients and was left out"
            );
            warnings.push(Diagnostic::warning("invalid-site", text));
        }
        if sea.waves.len() > 1
            && let Some(back) = sea.returns(stop).filter(|own| own.likeness > 0.5)
        {
            let text = format!(
                "after {:.0} s the sea is much like at the start, so a longer run says little \
                 more; use more waves",
                back.after
            );
            warnings.push(Diagnostic::warning("invalid-site", text));
        }
        let mut found = Vec::new();
        for part in parts {
            let has = |name: &str| names.contains(&format!("{part}{name}"));
            let own = study.forces.iter().find(|own| own.part == part.trim_end_matches('.'));
            let pushed = own.map(|own| (&own.coefficients, &own.bodies[..]));
            let settings = sea.settings(has, pushed)?;
            found
                .extend(settings.into_iter().map(|(name, value)| (format!("{part}{name}"), value)));
        }
        Ok(found)
    }

    /// The experiment of a run, with further values of parameters.
    fn experiment(&self, job: &Job, more: &[(String, String)]) -> Outcome<Experiment> {
        let sea = job.sea.as_ref().map_err(Clone::clone)?;
        let is_new = |name: &str| more.iter().all(|(other, _)| other != name);
        let own = self.study.overrides.iter().filter(|(name, _)| is_new(name));
        let given: Vec<(&str, &str)> =
            own.chain(more).chain(sea).map(|(name, value)| (&**name, &**value)).collect();
        let model = self.project.model(self.study.component.as_deref(), &given)?;
        let compiled = model.compile(&self.study.compile)?;
        let simulation: Simulation = compiled.simulate(&self.options(job))?;
        simulation.experiment().map_err(|errors| compiled.source().explain(errors))
    }

    /// How a run is computed.
    fn options(&self, job: &Job) -> Options {
        Options { stop: job.stop, ..self.study.run.clone() }
    }

    /// Computes one run: the means of both powers over all of the time and over its
    /// second half.
    fn compute(&self, job: &Job, more: &[(String, String)]) -> Outcome<Run> {
        let experiment = self.experiment(job, more)?;
        let middle = f64::midpoint(self.skip, job.stop);
        let names: Vec<&String> = self.absorbed.iter().chain(&self.delivered).collect();
        let measures: Vec<Measure> = names
            .iter()
            .flat_map(|name| [self.skip, middle].map(|from| Measure::mean_from(name, from)))
            .collect();
        let explain = |errors| self.compiled.source().explain(errors);
        let found = measure(&experiment, &measures, &[]).map_err(explain)?;
        let mut values = found.readings.iter().map(|own| own.value.unwrap_or(f64::NAN));
        let mut next = || Some([values.next()?, values.next()?]);
        let absorbed = self.absorbed.as_ref().and_then(|_| next());
        let delivered = self.delivered.as_ref().and_then(|_| next());
        if [absorbed, delivered].iter().flatten().flatten().any(|own| !own.is_finite()) {
            return Err(unusable("the run ended before the mean could be taken").into());
        }
        Ok(Run { absorbed, delivered, warnings: found.warnings })
    }

    /// Computes all states with further values of parameters.
    fn run(&self, more: &[(String, String)]) -> Outcome<SiteYield> {
        let sweep = &self.study.sweep.for_analysis();
        let mut runs = in_parallel(self.jobs.len(), sweep, |index, _| {
            (!sweep.stop.is_stopped()).then(|| (index, self.compute(&self.jobs[index], more)))
        });
        if sweep.stop.is_stopped() || runs.len() < self.jobs.len() {
            return Err(unusable("the runs for the site were stopped").into());
        }
        runs.sort_by_key(|(index, _)| *index);
        let mut runs = runs.into_iter().map(|(_, own)| own);
        let mut states = Vec::new();
        for (k, state) in self.study.states.iter().enumerate() {
            let jobs: Vec<&Job> = self.jobs.iter().filter(|own| own.state == k).collect();
            let runs: Vec<Outcome<Run>> = runs.by_ref().take(jobs.len()).collect();
            states.push(self.state(*state, &jobs, runs));
        }
        let mut found = SiteYield {
            states,
            absorbed: self.absorbed.clone(),
            delivered: self.delivered.clone(),
            soft_start: self.soft_start,
            skipped: self.skip,
            notes: Vec::new(),
        };
        found.notes = self.notes(&found);
        Ok(found)
    }

    fn state(&self, state: SeaState, jobs: &[&Job], runs: Vec<Outcome<Run>>) -> StateYield {
        let mut own = StateYield {
            state,
            seeds: jobs.iter().filter_map(|own| own.seed).collect(),
            averaged: jobs.first().map_or(0.0, |own| own.stop - self.skip),
            absorbed: None,
            delivered: None,
            errors: Vec::new(),
            warnings: Vec::new(),
        };
        let mut warn = |all: &[Diagnostic]| {
            for one in all {
                // Runs of one state say the same with other numbers.
                let is_new = |known: &Diagnostic| {
                    known.code != one.code || one.code.is_none() && known.message != one.message
                };
                if own.warnings.iter().all(is_new) {
                    own.warnings.push(one.clone());
                }
            }
        };
        for own in jobs {
            warn(&own.warnings);
        }
        let mut good = Vec::new();
        for (job, run) in jobs.iter().zip(runs) {
            match run {
                Ok(run) => {
                    warn(&run.warnings);
                    good.push(run);
                }
                Err(error) if own.errors.is_empty() => {
                    own.errors = error.messages().to_vec();
                    if let (Some(seed), Some(first)) = (job.seed, own.errors.first_mut()) {
                        first.message = format!("with the seed {seed}: {}", first.message);
                    }
                }
                Err(_) => {}
            }
        }
        if own.errors.is_empty() && !good.is_empty() {
            let mean = |pick: fn(&Run) -> Option<[f64; 2]>| {
                let all: Option<Vec<[f64; 2]>> = good.iter().map(pick).collect();
                all.map(|own| MeanPower::of(&own))
            };
            own.absorbed = mean(|own| own.absorbed);
            own.delivered = mean(|own| own.delivered);
        }
        own
    }

    /// What to know about the whole answer.
    fn notes(&self, found: &SiteYield) -> Vec<Diagnostic> {
        let mut notes = self.notes.clone();
        let mut warn = |text: String| notes.push(Diagnostic::warning("site-hours", text));
        let hours = found.hours();
        if !(YEAR[0] - 0.5..=YEAR[1] + 0.5).contains(&hours) {
            let what = if hours < YEAR[0] {
                format!("the energy is that of these hours; {:.1} h are missing", YEAR[0] - hours)
            } else {
                "that is more than a year has".to_owned()
            };
            warn(format!("the hours of all states are {hours:.1} h and not 8760 h: {what}"));
        }
        let failed: Vec<String> = found.failed().map(|(k, _)| (k + 1).to_string()).collect();
        if !failed.is_empty() {
            let lost: f64 = found.failed().map(|(_, own)| own.state.hours).sum();
            warn(format!(
                "the energy of the year lacks {lost:.1} h, because these states failed: {}",
                failed.join(", ")
            ));
        }
        let mut note = |text: String| notes.push(Diagnostic::note("site-mean", text));
        match self.study.shape {
            SeaShape::Regular => {
                let moving: Vec<String> = found
                    .states
                    .iter()
                    .enumerate()
                    .filter(|(_, own)| {
                        [own.absorbed, own.delivered].iter().flatten().any(MeanPower::is_moving)
                    })
                    .map(|(k, _)| (k + 1).to_string())
                    .collect();
                if !moving.is_empty() {
                    note(format!(
                        "the power still changes by more than 1 % between both halves of the mean \
                         in these states: {}; leave out more, or take longer means",
                        moving.join(", ")
                    ));
                }
            }
            SeaShape::Irregular(_) if self.study.seeds < 2 => {
                note(
                    "each state has one sea only, so nothing is known about how much its mean \
                     depends on the phases; use several seeds"
                        .to_owned(),
                );
            }
            SeaShape::Irregular(_) => {}
        }
        notes
    }
}

/// The means of one run, over all of the time and over its second half.
struct Run {
    absorbed: Option<[f64; 2]>,
    delivered: Option<[f64; 2]>,
    warnings: Vec<Diagnostic>,
}

impl Project {
    /// Computes the mean power of a device in each state of the sea at a site, and the
    /// energy of a year.
    ///
    /// Runs of different states are independent and go in parallel; their number at the
    /// same time does not change the answer. A state that fails is named in the answer
    /// with the reason, and counts nowhere.
    ///
    /// ```
    /// use rustscape::session::{Project, SeaShape, SeaState, SiteStudy};
    ///
    /// // A body on a spring with a damper, which waves push with 50 kN for each metre.
    /// let text = "
    /// component buoy
    ///   parameters
    ///     frequencies = {1, 'rad/s'};
    ///     heights = {0, 'm'};
    ///     phases = {0, 'rad'};
    ///     soft_start = {1, 's'};
    ///   end
    ///   variables
    ///     z = {value = {0, 'm'}, priority = priority.high};
    ///     v = {value = {0, 'm/s'}, priority = priority.high};
    ///     absorbed = {0, 'W'};
    ///   end
    ///   equations
    ///     let
    ///       grown = if time < soft_start, time/soft_start else 1 end;
    ///     in
    ///       der(z) == v;
    ///       {1e4, 'kg'}*der(v) == {5e4, 'N/m'}*heights*grown*cos(frequencies*time + phases) ...
    ///         - {4e4, 'N/m'}*z - {1e4, 'N*s/m'}*v;
    ///     end
    ///     absorbed == {1e4, 'N*s/m'}*v^2;
    ///   end
    /// end";
    /// let state = |height, period, hours| {
    ///     SeaState { height, period, direction: None, hours, line: None }
    /// };
    /// let study = SiteStudy {
    ///     states: vec![state(1.0, 6.0, 5000.0), state(2.0, 9.0, 3760.0)],
    ///     shape: SeaShape::Regular,
    ///     ..SiteStudy::default()
    /// };
    /// let found = Project::from_text("buoy.scape", text).site_yield(&study)?;
    ///
    /// // The energy is the sum of the mean power times the hours.
    /// let power = |k: usize| found.states[k].absorbed.unwrap().mean;
    /// let sum = 5000.0 * power(0) + 3760.0 * power(1);
    /// assert!((found.absorbed().unwrap().watt_hours / sum - 1.0).abs() < 1e-12);
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be built, has no waves that can be replaced or no power, or
    /// if the question makes no sense. A state that fails is no error.
    pub fn site_yield(&self, study: &SiteStudy) -> Outcome<SiteYield> {
        Plan::new(self, study)?.run(&[])
    }
}
