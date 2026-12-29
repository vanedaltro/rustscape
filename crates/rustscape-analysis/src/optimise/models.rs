//! Designs as runs of models.

use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, MutexGuard, PoisonError};

use rustscape_compile::CompiledModel;
use rustscape_ir::{BinaryOp, Diagnostic, Number as _, UnaryOp};
use rustscape_solve::{Simulator, is_interrupted, poll};

use super::answer::{FailedDesign, MOST_FAILURES};
use super::descent::{Point, Row, Task, Trial};
use super::problem::{
    DesignCase, DesignProblem, DesignValues, Goal, Limit, OptimiseOptions, Over, SearchProgress,
};
use super::search::{Axis, Bench, Score};
use super::steps::{Memory, Turn};
use crate::experiment::check_name;
use crate::measure::{Found, Measure, MeasureKind, Meter, Reading, advance, measure_near};
use crate::sensitivity::{current, input_channel};
use crate::sweep::{Stop, SweepOptions, in_parallel};
use crate::{Experiment, Outcome, error};

/// Supplies the runs of a search. An [`Experiment`] is one for models that need
/// not be built again; others build a model for each choice of some parameters, or
/// have functions that look at a finished run.
pub trait Workshop: Sync {
    /// The positions of parameters in the question whose values are part of the
    /// model. They must not have a range.
    fn built(&self) -> &[usize] {
        &[]
    }

    /// The SI unit of a parameter that the experiment does not know because it is
    /// part of the model.
    fn unit(&self, _name: &str) -> Option<String> {
        None
    }

    /// The experiment for a choice of these parameters. `choice` has the number of
    /// the value of each, counted from zero.
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be built.
    fn experiment(&self, choice: &[usize]) -> Outcome<Experiment>;

    /// The experiment for a choice in one case, which can have a model and a length
    /// of its own. `case` is its position in the question.
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be built.
    #[cfg(feature = "site")]
    fn experiment_in(&self, choice: &[usize], _case: usize) -> Outcome<Experiment> {
        self.experiment(choice)
    }

    /// How much a case counts in a goal [on average](Over::Mean), such as the hours of
    /// a year in which it occurs. All weights are above zero.
    #[cfg(feature = "site")]
    fn weight(&self, _case: usize) -> f64 {
        1.0
    }

    /// How many cases of one design are computed at the same time.
    #[cfg(feature = "site")]
    fn cases_at_once(&self) -> usize {
        1
    }

    /// Does a run that has not started to its end, and shows it to `look` then.
    /// Returns what each of the named functions makes of it.
    ///
    /// # Errors
    ///
    /// Fails if the run or a function fails.
    fn drive(
        &self,
        experiment: &Experiment,
        _choice: &[usize],
        mut run: Simulator,
        functions: &[&str],
        look: &mut dyn FnMut(&Simulator) -> Outcome<()>,
    ) -> Outcome<Vec<f64>> {
        if let Some(name) = functions.first() {
            return Err(vec![error(format!("there is no function `{name}`"))]);
        }
        run.start(&experiment.start)?;
        advance(&mut run, experiment.stop)?;
        look(&run)?;
        Ok(Vec::new())
    }
}

impl Workshop for Experiment {
    fn experiment(&self, _: &[usize]) -> Outcome<Experiment> {
        Ok(self.clone())
    }
}

/// How places become values.
#[derive(Debug, Clone, PartialEq)]
enum Map {
    /// Equal steps are equal differences.
    Even(f64, f64),
    /// Equal steps are equal factors.
    Factors(f64, f64),
    /// The values themselves.
    Values(Vec<f64>),
    /// The first of whole numbers.
    Whole(i64),
    /// The numbers of parts.
    Parts,
}

/// From this ratio of the ends of a range on, equal steps are equal factors.
const WIDE: f64 = 100.0;

/// The most values of one parameter that is no range.
const MOST_VALUES: i64 = 1 << 31;

fn between(place: f64, lower: f64, upper: f64) -> f64 {
    if place >= 1.0 { upper } else { (lower + place * (upper - lower)).clamp(lower, upper) }
}

impl Map {
    fn value(&self, place: f64) -> f64 {
        match self {
            Self::Even(lower, upper) => between(place, *lower, *upper),
            Self::Factors(lower, _) if place <= 0.0 => *lower,
            Self::Factors(_, upper) if place >= 1.0 => *upper,
            Self::Factors(lower, upper) => {
                (lower * (upper / lower).binary(BinaryOp::Power, place)).clamp(*lower, *upper)
            }
            Self::Values(list) => list.get(number(place)).copied().unwrap_or(f64::NAN),
            Self::Whole(first) => as_real(*first) + place,
            Self::Parts => place,
        }
    }

    /// How much the value changes with the place.
    fn slope(&self, place: f64) -> f64 {
        match self {
            Self::Even(lower, upper) => upper - lower,
            Self::Factors(lower, upper) => self.value(place) * (upper / lower).unary(UnaryOp::Ln),
            _ => 0.0,
        }
    }

    /// The closest place to a value.
    fn place(&self, value: f64, axis: Axis) -> f64 {
        let highest = match axis {
            Axis::Range => 1.0,
            Axis::Steps(count) | Axis::Kinds(count) => super::population::as_float(count - 1),
        };
        let place = match self {
            Self::Even(lower, upper) => (value - lower) / (upper - lower),
            Self::Factors(lower, upper) => {
                let part = value.clamp(*lower, *upper) / lower;
                part.unary(UnaryOp::Ln) / (upper / lower).unary(UnaryOp::Ln)
            }
            Self::Values(list) => {
                let far = |k: usize| (list[k] - value).abs();
                let best = (0..list.len()).fold(0, |a, b| if far(b) < far(a) { b } else { a });
                super::population::as_float(best)
            }
            Self::Whole(first) => (value - as_real(*first)).round(),
            Self::Parts => value.round(),
        };
        if place.is_nan() { 0.0 } else { place.clamp(0.0, highest) }
    }
}

/// The number that a place without a range stands for.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // It is a small whole number.
pub(super) fn number(place: f64) -> usize {
    place as usize
}

#[allow(clippy::cast_precision_loss)] // Whole numbers of a design are checked to be exact.
fn as_real(value: i64) -> f64 {
    value as f64
}

/// What a limit of the task stands for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Bound {
    /// The position of the limit in the question, or `None` for a time that must
    /// come at all because it is a goal.
    pub limit: Option<usize>,
    pub case: usize,
    pub upper: bool,
    /// What the measure is compared with.
    pub value: f64,
    /// What differences are divided by.
    pub size: f64,
}

/// What happened during the search.
#[derive(Default)]
struct Log {
    progress: SearchProgress,
    /// The best design so far with its place.
    best: Option<(Score, Vec<f64>)>,
    /// The first failures in the order of designs and cases, whichever thread was
    /// first.
    failures: BTreeMap<(Vec<u64>, usize), FailedDesign>,
}

/// The values of a design in an ordinary run for each case.
#[derive(Debug, Clone)]
pub(super) struct Shown {
    /// For each case, what was measured.
    pub readings: Vec<Vec<Reading>>,
    pub point: Point,
}

/// A question about a design with everything that computes it.
pub(super) struct Models<'a> {
    workshop: &'a dyn Workshop,
    pub problem: &'a DesignProblem,
    options: &'a OptimiseOptions,
    maps: Vec<Map>,
    pub axes: Vec<Axis>,
    /// The parameters with a range.
    ranged: Vec<&'a str>,
    /// What each run is measured for: first what can be seen in the run, and then
    /// functions of the program.
    measures: Vec<Measure>,
    functions: Vec<&'a str>,
    pub cases: Vec<DesignCase>,
    pub bounds: Vec<Bound>,
    /// The first goal and all limits.
    pub task: Task,
    /// The design that the model has.
    pub seed: Vec<f64>,
    pub pattern: Experiment,
    log: Mutex<Log>,
    /// The designs of earlier steps.
    memory: Option<&'a Memory>,
}

/// The settings for runs with slopes are more precise by this factor, so that the
/// errors of steps do not mislead the search.
pub(super) const PRECISION: f64 = 1e-2;

/// How far a measure may be beyond a limit, as a part of its value.
const TOLERANCE: f64 = 1e-5;

/// Why a run gave nothing.
enum Lost {
    Stopped,
    /// In which case, and why.
    Failed(usize, Vec<Diagnostic>),
}

/// The typical size of a measure whose limit is zero.
fn nominal(model: &CompiledModel, measure: &Measure, stop: f64) -> f64 {
    let mut symbols = (0..model.symbol_count()).map(|k| model.symbol_at(k));
    let symbol = symbols.find(|symbol| model.name(*symbol) == measure.variable);
    let size = symbol.map_or(1.0, |symbol| model.scaling(symbol).0);
    match measure.kind {
        MeasureKind::Integral if stop > 0.0 => size * stop,
        MeasureKind::Reaches { .. } if stop > 0.0 => stop,
        MeasureKind::Function | MeasureKind::Reaches { .. } => 1.0,
        _ => size,
    }
}

impl Limit {
    /// What makes no sense about the limit whatever the model is, such as a range
    /// that ends before it begins.
    #[must_use]
    pub fn mistakes(&self) -> Vec<Diagnostic> {
        let mut errors = Vec::new();
        let given = [self.lower, self.upper];
        let finite = given.iter().flatten().all(|value| value.is_finite());
        let ordered = self.lower.zip(self.upper).is_none_or(|(lower, upper)| lower <= upper);
        if given == [None, None] || !finite || !ordered {
            errors.push(error(format!("the limit for {} makes no sense", self.measure)));
        }
        if self.tolerance.is_some_and(|own| !(own >= 0.0 && own.is_finite())) {
            errors.push(error(format!("the tolerance for {} makes no sense", self.measure)));
        }
        errors
    }

    /// Whether a run keeps the limit, with the same tolerance as in a search.
    /// `value` is what was measured in SI units, or `None` for a time that never
    /// came, and `stop` the length of the run.
    #[must_use]
    pub fn is_kept(&self, model: &CompiledModel, value: Option<f64>, stop: f64) -> bool {
        let Some(value) = value else { return self.upper.is_none() };
        let most = [self.lower, self.upper].into_iter().flatten().map(f64::abs);
        let most = most.fold(0.0, f64::max);
        let within = |bound: f64| {
            let size = if bound == 0.0 { most } else { bound.abs() };
            let size = if size > 0.0 { size } else { nominal(model, &self.measure, stop) };
            self.tolerance.unwrap_or(TOLERANCE * size)
        };
        self.lower.is_none_or(|lower| value >= lower - within(lower))
            && self.upper.is_none_or(|upper| value <= upper + within(upper))
    }
}

impl<'a> Models<'a> {
    /// The SI unit of a parameter or input, or nothing if it is not known.
    pub fn unit(&self, name: &str) -> String {
        let model = &self.pattern.model;
        if check_name(model, name).is_ok() {
            return input_channel(model, name).unit.to_string();
        }
        self.workshop.unit(name).unwrap_or_default()
    }

    pub fn new(
        workshop: &'a dyn Workshop,
        problem: &'a DesignProblem,
        options: &'a OptimiseOptions,
    ) -> Outcome<Self> {
        let mut errors = Vec::new();
        let (mut maps, mut axes) = (Vec::new(), Vec::new());
        for own in &problem.parameters {
            match chart(&own.name, &own.values) {
                Ok((map, choice)) => {
                    maps.push(map);
                    axes.push(choice);
                }
                Err(message) => errors.push(message),
            }
        }
        check_shape(problem, options, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let built = workshop.built();
        let pattern = first_that_works(workshop, &axes)?;
        pattern.check_stop()?;
        let mut cases = problem.cases.clone();
        if cases.is_empty() {
            cases.push(DesignCase::default());
        }
        check_names(problem, &pattern, built, &mut errors);
        if !errors.is_empty() {
            return Err(errors);
        }
        let run = pattern.simulator()?;
        let place = |(own, (map, axis)): (&super::problem::DesignParameter, (&Map, &Axis))| {
            let now = if *map == Map::Parts { 0.0 } else { current(&run, &own.name) };
            map.place(own.guess.unwrap_or(now), *axis)
        };
        let seed = problem.parameters.iter().zip(maps.iter().zip(&axes)).map(place).collect();
        let mut measures: Vec<Measure> = Vec::new();
        let wanted = problem.goals.iter().map(|own| &own.measure);
        let wanted: Vec<&Measure> =
            wanted.chain(problem.limits.iter().map(|own| &own.measure)).collect();
        let is_function = |own: &Measure| own.kind == MeasureKind::Function;
        for kind in [false, true] {
            for own in wanted.iter().filter(|own| is_function(own) == kind) {
                if !measures.contains(own) {
                    measures.push((*own).clone());
                }
            }
        }
        let mut functions: Vec<&str> = Vec::new();
        for own in wanted.iter().filter(|own| is_function(own)) {
            if !functions.contains(&own.variable.as_str()) {
                functions.push(&own.variable);
            }
        }
        let ranged = problem.parameters.iter().zip(&axes);
        let ranged = ranged.filter(|(_, axis)| **axis == Axis::Range);
        let mut models = Self {
            workshop,
            problem,
            options,
            maps,
            ranged: ranged.map(|(own, _)| own.name.as_str()).collect(),
            axes,
            measures,
            functions,
            cases,
            bounds: Vec::new(),
            task: Task { goals: Vec::new(), limits: Vec::new(), tolerances: Vec::new() },
            seed,
            pattern,
            log: Mutex::default(),
            memory: None,
        };
        models.set_limits();
        models.task.goals = models.goal_rows(0).into_iter().map(|(_, row)| row).collect();
        Ok(models)
    }

    /// Takes known designs from there, and pauses when it says so.
    pub fn remembering(self, memory: &'a Memory) -> Self {
        Self { memory: Some(memory), ..self }
    }

    /// Whether everything has derivatives.
    pub fn is_smooth(&self) -> bool {
        self.functions.is_empty() && !self.ranged.is_empty()
    }

    /// The position of a measure among the numbers of a point.
    fn position(&self, case: usize, measure: &Measure) -> usize {
        let own = self.measures.iter().position(|own| own == measure);
        case * self.measures.len() + own.unwrap_or(0)
    }

    pub fn reading(&self, shown: &Shown, case: usize, measure: &Measure) -> Reading {
        shown.readings[case][self.position(0, measure)]
    }

    /// The numbers of which the largest is a goal that should be small, with their
    /// cases.
    pub fn goal_rows(&self, goal: usize) -> Vec<(Option<usize>, Row)> {
        let Goal { measure, large, over } = &self.problem.goals[goal];
        let sign = if *large { -1.0 } else { 1.0 };
        let term = |case: usize, factor: f64| (self.position(case, measure), sign * factor);
        let all = 0..self.cases.len();
        let single =
            |case: usize| (Some(case), Row { terms: vec![term(case, 1.0)], constant: 0.0 });
        match over {
            Over::Worst => all.map(single).collect(),
            Over::Case(name) => all.filter(|k| self.cases[*k].name == *name).map(single).collect(),
            Over::Mean => {
                #[cfg(feature = "site")]
                let whole: f64 = all.clone().map(|case| self.workshop.weight(case)).sum();
                #[cfg(feature = "site")]
                let part = |case: usize| self.workshop.weight(case) / whole;
                #[cfg(not(feature = "site"))]
                let part = |_| super::population::as_float(self.cases.len()).recip();
                let terms = all.map(|case| term(case, part(case))).collect();
                vec![(None, Row { terms, constant: 0.0 })]
            }
        }
    }

    /// The number that a goal is equal to, and its case.
    pub fn deciding(&self, goal: usize, point: &Point) -> (Option<usize>, Row) {
        let mut rows = self.goal_rows(goal);
        let mut best = 0;
        for k in 1..rows.len() {
            if rows[k].1.value(point) > rows[best].1.value(point) {
                best = k;
            }
        }
        rows.swap_remove(best)
    }

    /// The case that a goal belongs to and its value, unless this is a time that
    /// never came.
    pub fn goal(&self, goal: usize, shown: &Shown) -> (Option<usize>, Option<f64>) {
        let own = &self.problem.goals[goal];
        let sign = if own.large { -1.0 } else { 1.0 };
        let (case, row) = self.deciding(goal, &shown.point);
        let is_known = |case: usize| self.reading(shown, case, &own.measure).value.is_some();
        let known = match case {
            Some(case) => is_known(case),
            None => (0..self.cases.len()).all(is_known),
        };
        (case, known.then(|| sign * row.value(&shown.point)))
    }

    fn set_limits(&mut self) {
        let stop = self.pattern.stop;
        let model = &self.pattern.model;
        let mut all: Vec<(Bound, Measure, f64)> = Vec::new();
        for (position, own) in self.problem.limits.iter().enumerate() {
            let usual = nominal(model, &own.measure, stop);
            let largest = [own.lower, own.upper].into_iter().flatten();
            let largest = largest.fold(0.0_f64, |most, value| most.max(value.abs()));
            let other = if largest > 0.0 { largest } else { usual };
            let timed = matches!(own.measure.kind, MeasureKind::Reaches { .. });
            for (case, given) in self.cases.iter().enumerate() {
                if own.case.as_ref().is_some_and(|name| *name != given.name) {
                    continue;
                }
                for (value, upper) in [(own.lower, false), (own.upper, true)] {
                    let Some(value) = value else { continue };
                    // A time that never comes is one after the end.
                    let late = timed && upper && value >= stop;
                    let value = if late { stop } else { value };
                    // Each value has its own size: 1 Pa of a range up to 1 MPa too.
                    let size = if value == 0.0 { other } else { value.abs() };
                    let tolerance = own.tolerance.map_or(TOLERANCE, |own| own / size);
                    let tolerance = if late { 0.0 } else { tolerance };
                    let bound = Bound { limit: Some(position), case, upper, value, size };
                    all.push((bound, own.measure.clone(), tolerance));
                }
            }
        }
        for own in &self.problem.goals {
            if !matches!(own.measure.kind, MeasureKind::Reaches { .. }) {
                continue;
            }
            for (case, given) in self.cases.iter().enumerate() {
                if matches!(&own.over, Over::Case(name) if *name != given.name) {
                    continue;
                }
                let size = if stop > 0.0 { stop } else { 1.0 };
                let bound = Bound { limit: None, case, upper: true, value: size, size };
                all.push((bound, own.measure.clone(), 0.0));
            }
        }
        for (bound, measure, tolerance) in all {
            let factor = if bound.upper { bound.size.recip() } else { -bound.size.recip() };
            let terms = vec![(self.position(bound.case, &measure), factor)];
            self.task.limits.push(Row { terms, constant: -factor * bound.value });
            self.task.tolerances.push(tolerance);
            self.bounds.push(bound);
        }
    }

    /// The parameters of a place in SI units, or the numbers of parts.
    pub fn values(&self, place: &[f64]) -> Vec<f64> {
        self.maps.iter().zip(place).map(|(map, place)| map.value(*place)).collect()
    }

    /// How much the values of the parameters with a range change with their places.
    pub fn scales(&self, place: &[f64]) -> Vec<f64> {
        let all = self.maps.iter().zip(place).zip(&self.axes);
        all.filter(|(_, axis)| **axis == Axis::Range).map(|((map, z), _)| map.slope(*z)).collect()
    }

    /// The runs of a design in one case, and the choice of its model.
    fn prepare(&self, place: &[f64], case: usize) -> Outcome<(Experiment, Vec<usize>)> {
        let built = self.workshop.built();
        let choice: Vec<usize> = built.iter().map(|k| number(place[*k])).collect();
        #[cfg(feature = "site")]
        let mut experiment = self.workshop.experiment_in(&choice, case)?;
        #[cfg(not(feature = "site"))]
        let mut experiment = self.workshop.experiment(&choice)?;
        for (k, own) in self.problem.parameters.iter().enumerate() {
            if built.contains(&k) {
                continue;
            }
            if let DesignValues::Parts(parts) = &own.values {
                experiment.values.extend(parts[number(place[k])].values.iter().cloned());
            } else {
                experiment.values.push((own.name.clone(), self.maps[k].value(place[k])));
            }
        }
        experiment.values.extend(self.cases[case].values.iter().cloned());
        Ok((experiment, choice))
    }

    /// Computes one case of a design.
    fn run_case(
        &self,
        place: &[f64],
        case: usize,
        slopes: bool,
        (stop, thread): (&Stop, usize),
    ) -> Result<Vec<Found>, Lost> {
        if stop.is_stopped() {
            return Err(Lost::Stopped);
        }
        let begin = |run: &Simulator| stop.enter(thread, run.canceller());
        let work = || -> Outcome<Vec<Found>> {
            let (experiment, choice) = self.prepare(place, case)?;
            if slopes {
                let precision = (PRECISION, 1.0);
                let list = &self.ranged;
                let found = measure_near(&experiment, &self.measures, list, precision, &begin)?;
                return Ok(found.0);
            }
            let mut run = experiment.simulator()?;
            begin(&run);
            let meter = Meter::attach(&mut run, &self.measures);
            let mut found = Vec::new();
            let mut look = |run: &Simulator| {
                found = meter.finish(run, experiment.stop, &[])?;
                Ok(())
            };
            let own = self.workshop.drive(&experiment, &choice, run, &self.functions, &mut look)?;
            for value in own {
                if !value.is_finite() {
                    return Err(vec![error("a function of the program gave no finite number")]);
                }
                let reading = Reading { value: Some(value), time: None };
                found.push(Found { reading, extended: value, slopes: Vec::new() });
            }
            if found.len() == self.measures.len() {
                return Ok(found);
            }
            Err(vec![error("a run was not measured to its end")])
        };
        let result = catch_unwind(AssertUnwindSafe(work));
        stop.leave(thread);
        // The run may have ended early.
        if stop.is_stopped() {
            return Err(Lost::Stopped);
        }
        match result {
            Ok(result) => result.map_err(|errors| Lost::Failed(case, errors)),
            Err(_) => Err(Lost::Failed(case, vec![error("a function of the program panicked")])),
        }
    }

    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn compute_cases(
        &self,
        place: &[f64],
        slopes: bool,
        own: (&Stop, usize),
    ) -> Result<Shown, Lost> {
        let Some(memory) = self.memory else { return self.compute_new(place, slopes, own) };
        match memory.turn(place, slopes, self.cases.len(), &self.options.stop) {
            Turn::Pause => Err(Lost::Stopped),
            Turn::Known(found) => match &*found {
                Ok(shown) => {
                    self.log().progress.runs += self.cases.len();
                    Ok(shown.clone())
                }
                Err((case, errors)) => {
                    self.log().progress.runs += case + 1;
                    self.note_failure(place, *case, errors);
                    Err(Lost::Failed(*case, errors.clone()))
                }
            },
            Turn::Compute => {
                let found = self.compute_new(place, slopes, own);
                let kept = match &found {
                    // A run that was interrupted says nothing about its design.
                    _ if is_interrupted() => None,
                    Ok(shown) => Some(Ok(shown.clone())),
                    Err(Lost::Failed(case, errors)) => Some(Err((*case, errors.clone()))),
                    Err(Lost::Stopped) => None,
                };
                memory.done(place, slopes, kept, &self.options.stop);
                found
            }
        }
    }

    fn compute_new(&self, place: &[f64], slopes: bool, own: (&Stop, usize)) -> Result<Shown, Lost> {
        let scales = self.scales(place);
        let mut point = Point { values: Vec::new(), slopes: Vec::new() };
        let mut readings = Vec::new();
        #[cfg(feature = "site")]
        let mut ready = self.cases_together(place, slopes, own).into_iter();
        for case in 0..self.cases.len() {
            #[cfg(feature = "site")]
            let result = ready.next().unwrap_or_else(|| self.run_case(place, case, slopes, own));
            #[cfg(not(feature = "site"))]
            let result = self.run_case(place, case, slopes, own);
            if !matches!(result, Err(Lost::Stopped)) {
                self.log().progress.runs += 1;
            }
            let found = result.inspect_err(|lost| {
                if let Lost::Failed(_, errors) = lost {
                    self.note_failure(place, case, errors);
                }
            })?;
            readings.push(found.iter().map(|own| own.reading).collect());
            for own in found {
                point.values.push(own.extended);
                let slopes = own.slopes.iter().zip(&scales);
                point.slopes.push(slopes.map(|(slope, scale)| slope * scale).collect());
            }
        }
        Ok(Shown { readings, point })
    }

    /// The results of all cases, or none if they are computed one after the other.
    #[cfg(feature = "site")]
    fn cases_together(
        &self,
        place: &[f64],
        slopes: bool,
        (stop, thread): (&Stop, usize),
    ) -> Vec<Result<Vec<Found>, Lost>> {
        let threads = self.workshop.cases_at_once();
        if threads < 2 || self.cases.len() < 2 {
            return Vec::new();
        }
        let sweep = SweepOptions { threads, stop: stop.clone(), progress: None };
        let mut found = in_parallel(self.cases.len(), &sweep, |case, inner| {
            // Numbers that no thread of the search has.
            let thread = (thread + 1) * crate::sweep::MOST_THREADS + inner;
            Some((case, self.run_case(place, case, slopes, (stop, thread))))
        });
        found.sort_by_key(|(case, _)| *case);
        found.into_iter().map(|(_, result)| result).collect()
    }

    fn note_failure(&self, place: &[f64], case: usize, errors: &[Diagnostic]) {
        let mut log = self.log();
        log.progress.failed += 1;
        let key = (place.iter().map(|value| value.to_bits()).collect(), case);
        let values = self.values(place);
        log.failures.insert(key, FailedDesign { values, case, errors: errors.to_vec() });
        if log.failures.len() > MOST_FAILURES {
            log.failures.pop_last();
        }
    }

    /// The values of designs in ordinary runs, or with slopes. A `stop` of the
    /// caller lets the answer be computed after the search was stopped.
    pub fn show(&self, places: &[Vec<f64>], slopes: bool, stop: &Stop) -> Vec<Option<Shown>> {
        let threads = self.options.threads;
        let sweep = SweepOptions { threads, stop: stop.clone(), progress: None };
        let mut found = in_parallel(places.len(), &sweep, |index, thread| {
            Some((index, self.compute_cases(&places[index], slopes, (stop, thread)).ok()))
        });
        found.sort_by_key(|(index, _)| *index);
        found.into_iter().map(|(_, shown)| shown).collect()
    }

    /// The place of the best design that the program was told of.
    pub fn best_so_far(&self) -> Option<Vec<f64>> {
        self.log().best.as_ref().map(|(_, place)| place.clone())
    }

    /// The numbers of all runs and of those that failed, with some failures.
    pub fn account(&self) -> (usize, usize, Vec<FailedDesign>) {
        let log = self.log();
        let failures = log.failures.values().cloned().collect();
        (log.progress.runs, log.progress.failed, failures)
    }

    /// Notes a design and tells the program about it.
    fn report(&self, place: &[f64], result: Option<&Shown>) {
        let mut log = self.log();
        if let Some(shown) = result {
            let (goal, violation) =
                (self.task.goal(&shown.point), self.task.violation(&shown.point));
            let score = Score { violation, goal };
            if log.best.as_ref().is_none_or(|(best, _)| score.is_better(best)) {
                log.best = Some((score, place.to_vec()));
                log.progress.goal = self.goal(0, shown).1;
                log.progress.kept = score.is_kept();
                log.progress.design = self.values(place);
            }
        }
        if let Some(memory) = self.memory {
            memory.report(&log.progress);
        }
        if let Some(progress) = &self.options.progress {
            // The lock stays, so that one thread at a time calls it.
            progress(&log.progress);
        }
    }
}

impl Bench for Models<'_> {
    fn compute(&self, place: &[f64], slopes: bool, thread: usize) -> Trial {
        match self.compute_cases(place, slopes, (&self.options.stop, thread)) {
            Ok(shown) => {
                self.report(place, Some(&shown));
                Trial::Done(shown.point)
            }
            Err(Lost::Stopped) => Trial::Stopped,
            Err(Lost::Failed(..)) => {
                self.report(place, None);
                Trial::Failed
            }
        }
    }
}

/// How many models are tried until one can be built.
const FIRST_MODELS: usize = 100;

/// An experiment for names and sizes, for which any choice will do.
fn first_that_works(workshop: &dyn Workshop, axes: &[Axis]) -> Outcome<Experiment> {
    let counts: Vec<usize> = workshop.built().iter().map(|k| axes[*k].count()).collect();
    let all = counts.iter().fold(1_usize, |all, count| all.saturating_mul(*count));
    let mut errors = Vec::new();
    for mut number in 0..all.min(FIRST_MODELS) {
        // The first parameter changes fastest, unlike in the search, so that all
        // of them have changed soon.
        let choice: Vec<usize> = counts
            .iter()
            .map(|count| {
                let own = number % count;
                number /= count;
                own
            })
            .collect();
        match workshop.experiment(&choice) {
            Ok(experiment) => return Ok(experiment),
            Err(own) if errors.is_empty() => errors = own,
            Err(_) => {}
        }
        poll(0.0)?;
    }
    Err(errors)
}

/// How the values of a parameter become places.
fn chart(name: &str, values: &DesignValues) -> Result<(Map, Axis), Diagnostic> {
    match values {
        DesignValues::Between(lower, upper) => {
            if !(lower.is_finite() && upper.is_finite() && lower < upper) {
                return Err(error(format!("`{name}` needs a lowest and a higher highest value")));
            }
            if !(upper - lower).is_finite() || (*lower > 0.0 && !(upper / lower).is_finite()) {
                return Err(error(format!("the range of `{name}` is too wide to compute with")));
            }
            let wide = *lower > 0.0 && upper / lower >= WIDE;
            let map = if wide { Map::Factors(*lower, *upper) } else { Map::Even(*lower, *upper) };
            Ok((map, Axis::Range))
        }
        DesignValues::Whole(lower, upper) => {
            let count = upper.checked_sub(*lower).filter(|count| (0..MOST_VALUES).contains(count));
            let exact = lower.unsigned_abs().max(upper.unsigned_abs()) < 1 << 53;
            match count.and_then(|count| usize::try_from(count).ok()).filter(|_| exact) {
                Some(count) => Ok((Map::Whole(*lower), Axis::Steps(count + 1))),
                None => {
                    Err(error(format!("`{name}` cannot be a whole number from {lower} to {upper}")))
                }
            }
        }
        DesignValues::List(list) => {
            if list.is_empty() || list.iter().any(|value| !value.is_finite()) {
                return Err(error(format!("`{name}` needs a list of finite values")));
            }
            // Sorted values are an order that the search can follow.
            let sorted = list.windows(2).all(|pair| pair[0] <= pair[1])
                || list.windows(2).all(|pair| pair[0] >= pair[1]);
            let axis = if sorted { Axis::Steps(list.len()) } else { Axis::Kinds(list.len()) };
            Ok((Map::Values(list.clone()), axis))
        }
        DesignValues::Parts(parts) => {
            if parts.is_empty() {
                return Err(error(format!("there are no parts for `{name}`")));
            }
            Ok((Map::Parts, Axis::Kinds(parts.len())))
        }
    }
}

/// Finds mistakes that need no model.
fn check_shape(problem: &DesignProblem, options: &OptimiseOptions, errors: &mut Vec<Diagnostic>) {
    if problem.parameters.is_empty() {
        errors.push(error("there is no parameter to choose"));
    }
    if !(1..=2).contains(&problem.goals.len()) {
        errors.push(error(format!("a search has one or two goals, not {}", problem.goals.len())));
    }
    for (k, own) in problem.cases.iter().enumerate() {
        if problem.cases[..k].iter().any(|other| other.name == own.name) {
            errors.push(error(format!("there are two cases with the name `{}`", own.name)));
        }
    }
    let named = problem.limits.iter().filter_map(|own| own.case.as_ref());
    let named = named.chain(problem.goals.iter().filter_map(|own| match &own.over {
        Over::Case(name) => Some(name),
        _ => None,
    }));
    for name in named {
        if problem.cases.iter().all(|own| own.name != *name) {
            errors.push(error(format!("there is no case `{name}`")));
        }
    }
    for own in &problem.limits {
        errors.extend(own.mistakes());
    }
    if options.starts == 0 || options.runs == 0 {
        errors.push(error("a search needs at least one start and one run"));
    }
    if !(options.tolerance > 0.0 && options.tolerance < 1.0) {
        errors.push(error("the tolerance must be between 0 and 1"));
    }
    if problem.goals.len() == 2 && options.points < 2 {
        errors.push(error("a curve of compromises has at least two designs"));
    }
}

/// Finds names that the model does not have.
fn check_names(
    problem: &DesignProblem,
    pattern: &Experiment,
    built: &[usize],
    errors: &mut Vec<Diagnostic>,
) {
    let model = &pattern.model;
    let mut chosen: Vec<&str> = Vec::new();
    for (k, own) in problem.parameters.iter().enumerate() {
        let names: Vec<&str> = match &own.values {
            DesignValues::Parts(parts) => {
                let values = parts.iter().flat_map(|part| &part.values);
                let settings = parts.iter().flat_map(|part| &part.settings).map(|(name, _)| name);
                let mut names: Vec<&str> =
                    values.map(|(name, _)| name).chain(settings).map(String::as_str).collect();
                names.sort_unstable();
                names.dedup();
                names
            }
            _ => vec![&own.name],
        };
        if !built.contains(&k) {
            errors.extend(names.iter().filter_map(|name| check_name(model, name).err()));
            if let DesignValues::Parts(parts) = &own.values
                && parts.iter().any(|part| !part.settings.is_empty())
            {
                let text = format!("the parts of `{}` have texts as values", own.name);
                errors.push(error(text).help("this needs a search that can build the model"));
            }
        } else if matches!(own.values, DesignValues::Between(..)) {
            errors.push(error(format!("`{}` has a range, so it must be adjustable", own.name)));
        }
        for name in names {
            if chosen.contains(&name) {
                errors.push(error(format!("`{name}` is chosen more than once")));
            }
            chosen.push(name);
        }
    }
    for (name, value) in problem.cases.iter().flat_map(|own| &own.values) {
        errors.extend(check_name(model, name).err());
        if chosen.contains(&name.as_str()) {
            errors.push(error(format!("`{name}` is chosen and also given by a case")));
        }
        if !value.is_finite() {
            errors.push(error(format!("`{name}` must be finite in every case")));
        }
    }
    let goals = problem.goals.iter().map(|own| &own.measure);
    for own in goals.chain(problem.limits.iter().map(|own| &own.measure)) {
        errors.extend(own.check(pattern).err());
    }
    for Limit { measure, lower, .. } in &problem.limits {
        if matches!(measure.kind, MeasureKind::Reaches { .. })
            && lower.is_some_and(|lower| lower > pattern.stop)
        {
            let text =
                format!("the runs end at {} s, before the limit for {measure}", pattern.stop);
            errors.push(error(text).help("let them end later"));
        }
    }
}
