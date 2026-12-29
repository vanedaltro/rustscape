//! Numbers that sum up a run, with their derivatives by parameters.
//!
//! A meter is shown every step before an event at its end changes anything. It
//! looks between the ends of the step with the formula of the solver, so what it
//! finds does not depend on what is recorded.
//!
//! The derivative of an extreme value is that of the variable at the moment of
//! the extreme: there, a small change of this moment does not matter. If the
//! moment is an event, where a variable has a kink or jumps, it does matter, and
//! the slopes of the values at the event are used, which follow its time.

use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;
use rustscape_solve::{Glance, Progress, Simulator};

use crate::experiment::check_name;
use crate::matrix::Matrix;
use crate::sensitivity::{
    current, from_pairs, output_channel, precise, remembers, shift, small_change,
};
use crate::{Experiment, Outcome, error};

/// How a variable meets a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Way {
    /// From below or from above.
    #[default]
    Either,
    /// From below.
    Rising,
    /// From above.
    Falling,
}

/// What is taken of a variable.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum MeasureKind {
    /// Its value at the end of the run.
    End,
    /// Its largest value at any time, also between the steps.
    Largest,
    /// Its smallest value at any time.
    Smallest,
    /// Its mean over the time of the run, which a model can end early.
    Mean,
    /// Its mean from a time on until the end of the run, which leaves out how a
    /// run begins.
    #[cfg(feature = "site")]
    MeanFrom {
        /// The time in seconds.
        from: f64,
    },
    /// Its integral over the time of the run.
    Integral,
    /// The time in seconds at which it first meets a value. A value that it has
    /// at the start counts only when it comes back.
    Reaches {
        /// The value in SI units.
        level: f64,
        /// From which side.
        way: Way,
    },
    /// What a function of the program makes of the finished run. The function has
    /// the name that stands in the place of the variable.
    Function,
}

/// A number that sums up a run.
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    /// The variable, an adjustable parameter, or the name of a function of the
    /// program.
    pub variable: String,
    /// What is taken of it.
    pub kind: MeasureKind,
}

impl Measure {
    fn new(variable: &str, kind: MeasureKind) -> Self {
        Self { variable: variable.to_owned(), kind }
    }

    /// The value of a variable at the end of the run.
    #[must_use]
    pub fn end(variable: &str) -> Self {
        Self::new(variable, MeasureKind::End)
    }

    /// The largest value of a variable at any time of the run.
    #[must_use]
    pub fn largest(variable: &str) -> Self {
        Self::new(variable, MeasureKind::Largest)
    }

    /// The smallest value of a variable at any time of the run.
    #[must_use]
    pub fn smallest(variable: &str) -> Self {
        Self::new(variable, MeasureKind::Smallest)
    }

    /// The mean of a variable over the time of the run.
    #[must_use]
    pub fn mean(variable: &str) -> Self {
        Self::new(variable, MeasureKind::Mean)
    }

    /// The mean of a variable from a time in seconds until the end of the run. A run
    /// that has ended before has none, which is an error.
    #[cfg(feature = "site")]
    #[must_use]
    pub fn mean_from(variable: &str, from: f64) -> Self {
        Self::new(variable, MeasureKind::MeanFrom { from })
    }

    /// The integral of a variable over the time of the run.
    #[must_use]
    pub fn integral(variable: &str) -> Self {
        Self::new(variable, MeasureKind::Integral)
    }

    /// The time at which a variable first meets a value in SI units.
    #[must_use]
    pub fn reaches(variable: &str, level: f64) -> Self {
        Self::new(variable, MeasureKind::Reaches { level, way: Way::Either })
    }

    /// Like [`reaches`](Self::reaches), but only from one side.
    #[must_use]
    pub fn reaches_from(variable: &str, level: f64, way: Way) -> Self {
        Self::new(variable, MeasureKind::Reaches { level, way })
    }

    /// What a function of the program makes of the finished run.
    #[must_use]
    pub fn function(name: &str) -> Self {
        Self::new(name, MeasureKind::Function)
    }

    pub(crate) fn check(&self, experiment: &Experiment) -> Result<(), Diagnostic> {
        if let MeasureKind::Reaches { level, .. } = self.kind
            && !level.is_finite()
        {
            return Err(error(format!("`{}` cannot reach {level}", self.variable)));
        }
        #[cfg(feature = "site")]
        if let MeasureKind::MeanFrom { from } = self.kind
            && !(from >= 0.0 && from < experiment.stop)
        {
            let text = format!("a run until {} s has no mean from {from} s on", experiment.stop);
            return Err(error(text));
        }
        if self.kind == MeasureKind::Function {
            return Ok(());
        }
        if is_constant(&experiment.model, &self.variable) {
            if matches!(self.kind, MeasureKind::Reaches { .. }) {
                let text = format!("the parameter `{}` does not change in a run", self.variable);
                return Err(error(text));
            }
            return Ok(());
        }
        output_channel(experiment, &self.variable).map(|_| ())
    }
}

/// Says in words what is measured.
impl fmt::Display for Measure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = &self.variable;
        match self.kind {
            MeasureKind::End => write!(f, "`{name}` at the end"),
            MeasureKind::Largest => write!(f, "the largest value of `{name}`"),
            MeasureKind::Smallest => write!(f, "the smallest value of `{name}`"),
            MeasureKind::Mean => write!(f, "the mean of `{name}`"),
            #[cfg(feature = "site")]
            MeasureKind::MeanFrom { from } => write!(f, "the mean of `{name}` from {from} s on"),
            MeasureKind::Integral => write!(f, "the integral of `{name}`"),
            MeasureKind::Reaches { level, way } => {
                let way = match way {
                    Way::Either => "",
                    Way::Rising => " from below",
                    Way::Falling => " from above",
                };
                write!(f, "the time at which `{name}` reaches {level}{way}")
            }
            MeasureKind::Function => write!(f, "the function `{name}`"),
        }
    }
}

/// What was measured in a run.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    /// The number in SI units, or `None` if a variable never met the value whose
    /// time was asked for.
    pub value: Option<f64>,
    /// The time in seconds to which it belongs, for an extreme or a time.
    pub time: Option<f64>,
}

/// Measures of one run with their derivatives.
#[derive(Debug, Clone, PartialEq)]
pub struct Measured {
    /// What was measured, in the order of the request.
    pub readings: Vec<Reading>,
    /// The derivative of each measure (row) by each parameter (column), in SI
    /// units. It is not a number for a time that never came.
    pub slopes: Matrix,
    /// What to know about the run and the derivatives.
    pub warnings: Vec<Diagnostic>,
}

/// Measures a run of an experiment to its end, and how the measures depend on
/// adjustable parameters and inputs.
///
/// The derivatives are integrated together with the model, or come from pairs of
/// runs under the conditions of [`sensitivities`](crate::sensitivities()).
///
/// # Errors
///
/// Fails if a name is unknown, a measure is a function of the program, or a run
/// fails.
pub fn measure(
    experiment: &Experiment,
    measures: &[Measure],
    parameters: &[&str],
) -> Outcome<Measured> {
    experiment.check_stop()?;
    let mut errors: Vec<Diagnostic> =
        parameters.iter().filter_map(|name| check_name(&experiment.model, name).err()).collect();
    errors.extend(measures.iter().filter_map(|own| own.check(experiment).err()));
    if measures.iter().any(|own| own.kind == MeasureKind::Function) {
        errors.push(error("a function of the program has no derivatives"));
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let (found, warnings) = measure_near(experiment, measures, parameters, (1.0, 1.0), &|_| {})?;
    let mut slopes = Matrix::zeros(measures.len(), parameters.len());
    for (row, own) in found.iter().enumerate() {
        for column in 0..parameters.len() {
            let known = own.reading.value.is_some();
            slopes[(row, column)] = if known { own.slopes[column] } else { f64::NAN };
        }
    }
    Ok(Measured { readings: found.iter().map(|own| own.reading).collect(), slopes, warnings })
}

/// A reading with its derivatives.
#[derive(Debug, Clone)]
pub(crate) struct Found {
    pub reading: Reading,
    /// The value, or for a time that never came a time after the end, which is
    /// the later the farther the variable stayed away. A search can follow it.
    pub extended: f64,
    /// The derivatives of `extended` by the parameters, if they were followed.
    pub slopes: Vec<f64>,
}

/// Runs an experiment to its end and measures it with derivatives. `precision`
/// has the factors for the tolerances of the run and of those in pairs. `begin` is
/// told of every run before it starts.
pub(crate) fn measure_near(
    experiment: &Experiment,
    measures: &[Measure],
    parameters: &[&str],
    (own, pairs): (f64, f64),
    begin: &dyn Fn(&Simulator),
) -> Outcome<(Vec<Found>, Vec<Diagnostic>)> {
    let until = Some(experiment.stop);
    let observe = |mut run: Simulator, followed: &[&str]| {
        begin(&run);
        let meter = Meter::attach(&mut run, measures);
        run.start(&experiment.start)?;
        advance(&mut run, experiment.stop)?;
        Ok((meter.finish(&run, experiment.stop, followed)?, run.warnings().to_vec()))
    };
    let precise_own = precise(experiment, own, until);
    if !remembers(experiment) {
        let mut run = precise_own.simulator()?;
        run.follow_sensitivities(parameters)?;
        return observe(run, parameters);
    }
    let (mut found, mut warnings) = observe(precise_own.simulator()?, &[])?;
    let pattern = precise(experiment, pairs * PAIRED, until);
    let moved = |name: &str, step: f64| -> Outcome<Vec<Found>> {
        let mut run = pattern.simulator()?;
        shift(&mut run, name, step).map_err(|error| vec![error])?;
        Ok(observe(run, &[])?.0)
    };
    let still = pattern.simulator()?;
    for name in parameters {
        let step = small_change(&still, name);
        // A value just beyond a limit can be impossible. One side is then enough.
        let (above, below) = match (moved(name, step), moved(name, -step)) {
            (Ok(above), Ok(below)) => ((above, step), (below, -step)),
            (Ok(above), Err(_)) => ((above, step), (observe(pattern.simulator()?, &[])?.0, 0.0)),
            (Err(_), Ok(below)) => ((observe(pattern.simulator()?, &[])?.0, 0.0), (below, -step)),
            (Err(errors), Err(_)) => return Err(errors),
        };
        let width = above.1 - below.1;
        for ((own, above), below) in found.iter_mut().zip(&above.0).zip(&below.0) {
            own.slopes.push((above.extended - below.extended) / width);
        }
    }
    if !parameters.is_empty() {
        warnings.push(from_pairs());
    }
    Ok((found, warnings))
}

/// How much more precise runs in pairs are.
const PAIRED: f64 = 1e-3;

/// Advances to a time, also if the model pauses on the way.
pub(crate) fn advance(run: &mut Simulator, stop: f64) -> Outcome<()> {
    while run.advance(stop)? == Progress::Paused {}
    Ok(())
}

/// Positions and weights of Gauss's rule with four points on 0 to 1.
const RULE: [(f64, f64); 4] = [
    (0.069_431_844_202_973_71, 0.173_927_422_568_726_93),
    (0.330_009_478_207_571_87, 0.326_072_577_431_273_07),
    (0.669_990_521_792_428_1, 0.326_072_577_431_273_07),
    (0.930_568_155_797_026_3, 0.173_927_422_568_726_93),
];

/// How exactly a moment within a step is found, as a part of the step. An
/// extreme value has only half of the digits of a number for its time.
const EXACT: f64 = 1e-8;

/// A value at a time with its slopes.
#[derive(Debug, Clone)]
struct Mark {
    time: f64,
    value: f64,
    slopes: Vec<f64>,
}

/// What is known about one measure so far.
struct Track {
    symbol: usize,
    kind: MeasureKind,
    /// The value at the last moment that was seen.
    last: f64,
    /// The extreme, or the closest value to one that is waited for.
    best: Option<Mark>,
    /// The integral and its slopes.
    sum: f64,
    sums: Vec<f64>,
    /// On which side of the level the variable was last, or zero.
    side: f64,
    reached: Option<Mark>,
    /// The values after the last event, with slopes that follow its time.
    ended: Option<Mark>,
    /// The size that a distance from the level is compared with.
    size: f64,
}

/// What a run has shown so far.
struct Seen {
    tracks: Vec<Track>,
    /// The time of the last event, and how it moves with each parameter. The run
    /// may end there.
    event: Option<(f64, Vec<f64>)>,
}

/// Follows measures during a run.
pub(crate) struct Meter {
    seen: Arc<Mutex<Seen>>,
    /// For each measure the name of a parameter, which needs no track, and
    /// whether it is integrated.
    constants: Vec<Option<(String, bool)>>,
}

/// Watches a run that a program drives itself, and measures it.
///
/// ```no_run
/// # use rustscape_analysis::{Experiment, Measure, Observer};
/// # fn measure(experiment: &Experiment) -> Result<(), Vec<rustscape_ir::Diagnostic>> {
/// let mut run = experiment.simulator()?;
/// let observer = Observer::new(&mut run, &[Measure::largest("i")])?;
/// run.start(&experiment.start)?;
/// run.advance(experiment.stop)?;
/// println!("{:?}", observer.readings(&run, experiment.stop)?[0].value);
/// # Ok(())
/// # }
/// ```
pub struct Observer(Meter);

impl Observer {
    /// Begins to watch a run that has not started. It takes the place of another
    /// watcher of this run.
    ///
    /// # Errors
    ///
    /// Fails if a measure is of something that is neither computed nor an
    /// adjustable parameter, or is a function of the program.
    pub fn new(run: &mut Simulator, measures: &[Measure]) -> Outcome<Self> {
        let unknown = |own: &&Measure| {
            let known = run.symbol(&own.variable).is_some();
            own.kind == MeasureKind::Function || !known && !is_constant(run.model(), &own.variable)
        };
        let errors: Vec<Diagnostic> = measures
            .iter()
            .filter(unknown)
            .map(|own| error(format!("there is nothing to measure for {own}")))
            .collect();
        if errors.is_empty() { Ok(Self(Meter::attach(run, measures))) } else { Err(errors) }
    }

    /// What was measured, in the order of the request, after the run has ended.
    /// `stop` is the time that it was meant to reach.
    ///
    /// # Errors
    ///
    /// Fails if a value is not finite.
    pub fn readings(&self, run: &Simulator, stop: f64) -> Outcome<Vec<Reading>> {
        Ok(self.0.finish(run, stop, &[])?.into_iter().map(|own| own.reading).collect())
    }
}

/// Whether a name is that of a parameter, which keeps its value during a run.
fn is_constant(model: &CompiledModel, name: &str) -> bool {
    model.adjustable().iter().any(|(own, _)| own == name)
}

impl Meter {
    /// Watches a run that has not started. Functions of the program are left out.
    pub fn attach(run: &mut Simulator, measures: &[Measure]) -> Self {
        let track = |own: &Measure| {
            let symbol = run.symbol(&own.variable)?;
            let size = match own.kind {
                MeasureKind::Reaches { level, .. } if level != 0.0 => level.abs(),
                _ => run.model().scaling(run.model().symbol_at(symbol)).0,
            };
            Some(Track {
                symbol,
                kind: own.kind,
                last: f64::NAN,
                best: None,
                sum: 0.0,
                sums: Vec::new(),
                side: 0.0,
                reached: None,
                ended: None,
                size,
            })
        };
        let known: Vec<&Measure> =
            measures.iter().filter(|own| own.kind != MeasureKind::Function).collect();
        let constant = |own: &&Measure| {
            let integrated = own.kind == MeasureKind::Integral;
            is_constant(run.model(), &own.variable).then(|| (own.variable.clone(), integrated))
        };
        let constants: Vec<Option<(String, bool)>> = known.iter().map(constant).collect();
        let changing = known.iter().zip(&constants).filter(|(_, constant)| constant.is_none());
        let list: Vec<Track> = changing.filter_map(|(own, _)| track(own)).collect();
        let changes = !list.is_empty() || constants.iter().flatten().any(|own| own.1);
        let seen = Arc::new(Mutex::new(Seen { tracks: list, event: None }));
        if changes {
            let own = Arc::clone(&seen);
            let watcher = move |run: &Simulator, glance| {
                see(&mut own.lock().unwrap_or_else(PoisonError::into_inner), run, glance);
            };
            run.set_watcher(Some(Box::new(watcher)));
        }
        Self { seen, constants }
    }

    /// The measures of a run that has ended, in the order in which they were
    /// asked for, without functions of the program. `followed` names the
    /// parameters by which the run has derivatives.
    pub fn finish(&self, run: &Simulator, stop: f64, followed: &[&str]) -> Outcome<Vec<Found>> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let Seen { tracks, event } = &mut *seen;
        let values = run.values_during(run.time());
        // If the model has ended the run, this moment can depend on parameters.
        let early = event.as_ref().filter(|own| run.time() < stop && own.0 >= run.time());
        let mut shift = early.map_or_else(Vec::new, |own| own.1.clone());
        shift.resize(followed.len(), 0.0);
        let mut tracks = tracks.iter_mut();
        let changing = |own: &mut Track| {
            let slopes = run.present_slopes().iter().map(|list| list[own.symbol]).collect();
            let end = Mark { time: run.time(), value: values[own.symbol], slopes };
            own.finish(end, stop, &shift)
        };
        let constant = |name: &str, integrated: bool| {
            let factor = if integrated { run.time() } else { 1.0 };
            let now = current(run, name);
            let value = factor * now;
            let slopes = followed.iter().zip(&shift).map(|(own, shift)| {
                let moved = if integrated { now * shift } else { 0.0 };
                if *own == name { factor + moved } else { moved }
            });
            let reading = Reading { value: Some(value), time: None };
            Found { reading, extended: value, slopes: slopes.collect() }
        };
        let found = self.constants.iter().filter_map(|own| match own {
            Some((name, integrated)) => Some(constant(name, *integrated)),
            None => tracks.next().map(changing),
        });
        let found: Vec<Found> = found.collect();
        let finite =
            |own: &Found| own.extended.is_finite() && own.slopes.iter().all(|s| s.is_finite());
        if found.iter().all(finite) {
            return Ok(found);
        }
        Err(vec![error("a measured value or its derivative is not finite")])
    }
}

/// Shows a step or an event to all tracks.
fn see(seen: &mut Seen, run: &Simulator, glance: Glance) {
    let tracks = &mut seen.tracks;
    match glance {
        Glance::Step { start } => step(tracks, run, start),
        Glance::Before | Glance::After => {
            seen.event = Some((run.time(), run.event_shift().to_vec()));
            let (values, slopes) = (run.values_during(run.time()), run.present_slopes());
            for own in tracks.iter_mut() {
                let value = values[own.symbol];
                let slopes: Vec<f64> = slopes.iter().map(|list| list[own.symbol]).collect();
                let mark = Mark { time: run.time(), value, slopes };
                own.event(mark, run.event_shift(), glance == Glance::Before);
            }
        }
        _ => {}
    }
}

/// Takes a step into account.
fn step(tracks: &mut [Track], run: &Simulator, start: f64) {
    let (end, length) = (run.time(), run.time() - start);
    let first = run.values_during(start);
    let begins = tracks.iter().any(|own| own.last.is_nan());
    let slopes = if begins { run.slopes_during(start, &first) } else { Vec::new() };
    let mut rows = vec![(start, first)];
    for (position, _) in RULE {
        let time = start + position * length;
        rows.push((time, run.values_during(time)));
    }
    rows.push((end, run.values_during(end)));
    let sums = |own: &Track| matches!(own.kind, MeasureKind::Mean | MeasureKind::Integral);
    let inner: Vec<Vec<Vec<f64>>> = if tracks.iter().any(sums) {
        rows[1..5].iter().map(|(time, values)| run.slopes_during(*time, values)).collect()
    } else {
        Vec::new()
    };
    for own in tracks {
        let mut list: Vec<(f64, f64)> =
            rows.iter().map(|(time, values)| (*time, values[own.symbol])).collect();
        if own.last.is_nan() {
            let slopes = slopes.iter().map(|list| list[own.symbol]).collect();
            own.begin(Mark { time: start, value: list[0].1, slopes });
        }
        match own.kind {
            MeasureKind::Largest => own.follow(run, 1.0, &mut list),
            MeasureKind::Smallest => own.follow(run, -1.0, &mut list),
            MeasureKind::Reaches { level, way } => own.wait(run, &mut list, level, way),
            MeasureKind::Mean | MeasureKind::Integral => {
                for (((_, weight), (_, value)), slopes) in RULE.iter().zip(&list[1..]).zip(&inner) {
                    let weight = weight * length;
                    own.sum += weight * value;
                    own.sums.resize(slopes.len(), 0.0);
                    for (sum, list) in own.sums.iter_mut().zip(slopes) {
                        *sum += weight * list[own.symbol];
                    }
                }
            }
            #[cfg(feature = "site")]
            MeasureKind::MeanFrom { from } if end > from => own.add(run, start.max(from), end),
            #[cfg(feature = "site")]
            MeasureKind::MeanFrom { .. } => {}
            MeasureKind::End | MeasureKind::Function => {}
        }
        own.last = rows[5].1[own.symbol];
    }
}

/// The slopes of a symbol at a time in the step that is shown.
fn slopes_of(run: &Simulator, time: f64, symbol: usize) -> Vec<f64> {
    let values = run.values_during(time);
    run.slopes_during(time, &values).iter().map(|list| list[symbol]).collect()
}

impl Track {
    /// Notes the first values of the run.
    fn begin(&mut self, mark: Mark) {
        self.last = mark.value;
        self.sums = vec![0.0; mark.slopes.len()];
        if let MeasureKind::Reaches { level, .. } = self.kind {
            self.side = side(mark.value, level);
        }
        self.best = Some(mark);
    }

    /// Adds the integral over a part of a step that ends with it.
    #[cfg(feature = "site")]
    fn add(&mut self, run: &Simulator, from: f64, to: f64) {
        for (position, weight) in RULE {
            let (time, weight) = (from + position * (to - from), weight * (to - from));
            let values = run.values_during(time);
            self.sum += weight * values[self.symbol];
            let slopes = run.slopes_during(time, &values);
            self.sums.resize(slopes.len(), 0.0);
            for (sum, list) in self.sums.iter_mut().zip(&slopes) {
                *sum += weight * list[self.symbol];
            }
        }
    }

    /// Looks for a value beyond the best one in a step, in the direction of
    /// `sign`. A summit between the samples becomes one of them.
    fn follow(&mut self, run: &Simulator, sign: f64, list: &mut Vec<(f64, f64)>) {
        let best = self.best.as_ref().map_or(f64::NEG_INFINITY, |best| sign * best.value);
        let at = |time: f64| sign * run.values_during(time)[self.symbol];
        let (position, top) = summit(list, sign, best, at);
        if let Some(position) = position {
            list.insert(position, (top.0, sign * top.1));
        }
        if top.1 > best {
            let slopes = slopes_of(run, top.0, self.symbol);
            self.best = Some(Mark { time: top.0, value: sign * top.1, slopes });
        }
    }

    /// Looks for the moment in a step at which the variable meets a level.
    fn wait(&mut self, run: &Simulator, list: &mut Vec<(f64, f64)>, level: f64, way: Way) {
        if self.reached.is_some() {
            return;
        }
        if self.side == 0.0 {
            self.side = list
                .iter()
                .map(|(_, value)| side(*value, level))
                .find(|s| *s != 0.0)
                .unwrap_or(0.0);
        }
        if self.side == 0.0 {
            return;
        }
        self.follow(run, -self.side, list);
        for pair in list.windows(2) {
            let [(left, from), (right, to)] = [pair[0], pair[1]];
            if self.side * (to - level) > 0.0 || side(from, level) * self.side < 0.0 {
                continue;
            }
            let counts = self.counts(way);
            if !counts && to == level {
                // It has not left its side yet, and may turn back.
                continue;
            }
            if counts {
                let value = |time: f64| run.values_during(time)[self.symbol] - level;
                let time = root((left, from - level), (right, to - level), value);
                self.reached = Some(self.meeting(run, time, (list[0].0, list[list.len() - 1].0)));
                return;
            }
            // It has gone to the other side, from where it may come back.
            self.side = -self.side;
            let slopes = slopes_of(run, right, self.symbol);
            self.best = Some(Mark { time: right, value: to, slopes });
        }
    }

    /// Whether a crossing from the present side is one that is waited for.
    fn counts(&self, way: Way) -> bool {
        match way {
            Way::Either => true,
            Way::Rising => self.side < 0.0,
            Way::Falling => self.side > 0.0,
        }
    }

    /// The time of a crossing. It moves against the slope of the variable,
    /// divided by its speed, both just before: there may be a kink at the level.
    fn meeting(&self, run: &Simulator, time: f64, (start, end): (f64, f64)) -> Mark {
        let (length, way) = (end - start, time - start);
        let value = |time: f64| run.values_during(time)[self.symbol];
        // One that is almost where the step begins has nothing before it.
        let (side, place) =
            if way > 1e-6 * length { (-1.0, time - 1e-9 * length) } else { (1.0, time) };
        let width = side * (1e-4 * length).min(if side < 0.0 { way / 2.0 } else { length });
        let (near, far) = (value(time + width), value(time + 2.0 * width));
        // The slope of the parabola through three points.
        let speed = (4.0 * near - 3.0 * value(time) - far) / (2.0 * width);
        let slopes = slopes_of(run, place, self.symbol);
        Mark { time, value: time, slopes: slopes.iter().map(|slope| -slope / speed).collect() }
    }

    /// Takes the values next to an event into account. The slopes of `mark` are
    /// those at the event, which moves by `shift`.
    fn event(&mut self, mark: Mark, shift: &[f64], before: bool) {
        if self.last.is_nan() {
            // Something happens before the first step.
            self.begin(mark);
            return;
        }
        let value = mark.value;
        if self.kind == MeasureKind::End {
            self.ended = Some(mark);
            return;
        }
        match self.kind {
            MeasureKind::Largest => self.best_of_event(1.0, mark),
            MeasureKind::Smallest => self.best_of_event(-1.0, mark),
            MeasureKind::Mean | MeasureKind::Integral => {
                let sign = if before { 1.0 } else { -1.0 };
                self.sums.iter_mut().zip(shift).for_each(|(sum, own)| *sum += sign * value * own);
            }
            #[cfg(feature = "site")]
            MeasureKind::MeanFrom { from } if mark.time > from => {
                let sign = if before { 1.0 } else { -1.0 };
                self.sums.iter_mut().zip(shift).for_each(|(sum, own)| *sum += sign * value * own);
            }
            MeasureKind::Reaches { level, way } if self.reached.is_none() => {
                let now = side(value, level);
                if self.side != 0.0 && now != self.side && self.counts(way) {
                    // It jumps to the level or over it.
                    let time = mark.time;
                    self.reached = Some(Mark { time, value: time, slopes: shift.to_vec() });
                } else if now != 0.0 && now != self.side {
                    self.side = now;
                    self.best = Some(mark);
                } else {
                    self.best_of_event(-self.side, mark);
                }
            }
            _ => {}
        }
        self.last = value;
    }

    fn best_of_event(&mut self, sign: f64, mark: Mark) {
        if self.best.as_ref().is_none_or(|best| sign * mark.value >= sign * best.value) {
            self.best = Some(mark);
        }
    }

    /// Sums up a run that should have gone on to `stop`. Its end moves by `shift`
    /// for each unit of each parameter, which is zero unless the model ended it.
    fn finish(&mut self, mut end: Mark, stop: f64, shift: &[f64]) -> Found {
        if self.last.is_nan() {
            self.begin(end.clone());
        }
        // The last event took away what the time after it would have added.
        for (sum, shift) in self.sums.iter_mut().zip(shift) {
            *sum += end.value * shift;
        }
        if let Some(last) = self.ended.take().filter(|own| own.time >= end.time && end.time < stop)
        {
            end.slopes = last.slopes;
        }
        let found = |value: f64, time: Option<f64>, slopes: Vec<f64>| Found {
            reading: Reading { value: Some(value), time },
            extended: value,
            slopes,
        };
        let best = self.best.clone().unwrap_or_else(|| end.clone());
        match self.kind {
            MeasureKind::Largest | MeasureKind::Smallest => {
                found(best.value, Some(best.time), best.slopes)
            }
            MeasureKind::Integral => found(self.sum, None, self.sums.clone()),
            MeasureKind::Mean if end.time > 0.0 => {
                let mean = self.sum / end.time;
                let slopes = self.sums.iter().zip(shift);
                let slopes = slopes.map(|(sum, shift)| (sum - mean * shift) / end.time).collect();
                found(mean, None, slopes)
            }
            #[cfg(feature = "site")]
            MeasureKind::MeanFrom { from } => {
                // Not a number if the model has ended the run before.
                let span = if end.time > from { end.time - from } else { f64::NAN };
                let mean = self.sum / span;
                let slopes = self.sums.iter().zip(shift);
                let slopes = slopes.map(|(sum, shift)| (sum - mean * shift) / span).collect();
                found(mean, None, slopes)
            }
            // The mean of no time is the only value.
            MeasureKind::End | MeasureKind::Function | MeasureKind::Mean => {
                found(end.value, None, end.slopes)
            }
            MeasureKind::Reaches { level, .. } => {
                if let Some(mark) = self.reached.clone() {
                    return found(mark.value, Some(mark.time), mark.slopes);
                }
                let span = if stop > 0.0 { stop } else { 1.0 };
                let sign = if best.value < level { -1.0 } else { 1.0 };
                let factor = span * sign / self.size;
                Found {
                    reading: Reading::default(),
                    extended: span + factor * (best.value - level),
                    slopes: best.slopes.iter().map(|slope| factor * slope).collect(),
                }
            }
        }
    }
}

fn side(value: f64, level: f64) -> f64 {
    if value > level {
        1.0
    } else if value < level {
        -1.0
    } else {
        0.0
    }
}

/// The highest place among samples of a step and between them, with heights in
/// the direction of `sign`. Returns where in the list it belongs if it is a new
/// one, its time and its height. Steps that cannot reach `best` are not searched.
fn summit(
    samples: &[(f64, f64)],
    sign: f64,
    best: f64,
    at: impl Fn(f64) -> f64,
) -> (Option<usize>, (f64, f64)) {
    let height = |k: usize| sign * samples[k].1;
    let last = samples.len() - 1;
    let mut top = 0;
    let mut lowest = height(0);
    for k in 1..=last {
        // Of equal ones the later one, which an event at the end can belong to.
        if height(k) >= height(top) {
            top = k;
        }
        lowest = lowest.min(height(k));
    }
    let known = (samples[top].0, height(top));
    if height(top) + (height(top) - lowest) <= best || height(top) <= lowest {
        return (None, known);
    }
    let length = samples[last].0 - samples[0].0;
    let (left, right) = (top.saturating_sub(1), (top + 1).min(last));
    if left == top || right == top {
        // The way may still rise from the first sample, or fall to the last one.
        let inside =
            if top == 0 { samples[0].0 + 1e-3 * length } else { samples[last].0 - 1e-3 * length };
        if at(inside) <= height(top) {
            return (None, known);
        }
    }
    let found = climb(samples[left].0, samples[right].0, EXACT * length, at);
    if found.1 <= known.1 {
        return (None, known);
    }
    (Some(samples.partition_point(|(time, _)| *time < found.0)), found)
}

/// The highest place between two times by the method of Brent (1973), which fits
/// parabolas and divides by the golden section where they do not help.
fn climb(mut left: f64, mut right: f64, tolerance: f64, at: impl Fn(f64) -> f64) -> (f64, f64) {
    const GOLDEN: f64 = 0.381_966_011_250_105_1;
    let mut best = left + GOLDEN * (right - left);
    let mut height = at(best);
    // The second and the third best place.
    let (mut second, mut third) = ((best, height), (best, height));
    let (mut step, mut before) = (0.0_f64, 0.0_f64);
    for _ in 0..60 {
        let middle = f64::midpoint(left, right);
        if (best - middle).abs() + (right - left) / 2.0 <= 2.0 * tolerance {
            break;
        }
        let mut golden = true;
        if before.abs() > tolerance {
            let r = (best - second.0) * (third.1 - height);
            let q = (best - third.0) * (second.1 - height);
            let p = (best - third.0) * q - (best - second.0) * r;
            let q = 2.0 * (q - r);
            let own = -p / q;
            if own.is_finite()
                && own.abs() < 0.5 * before.abs()
                && best + own > left
                && best + own < right
            {
                (before, step) = (step, own);
                golden = false;
                let next = best + step;
                if next - left < 2.0 * tolerance || right - next < 2.0 * tolerance {
                    step = if best < middle { tolerance } else { -tolerance };
                }
            }
        }
        if golden {
            before = if best < middle { right - best } else { left - best };
            step = GOLDEN * before;
        }
        let next = if step.abs() >= tolerance {
            best + step
        } else {
            best + tolerance * if step < 0.0 { -1.0 } else { 1.0 }
        };
        let own = at(next);
        if own >= height {
            if next < best {
                right = best;
            } else {
                left = best;
            }
            (third, second) = (second, (best, height));
            (best, height) = (next, own);
        } else {
            if next < best {
                left = next;
            } else {
                right = next;
            }
            if own >= second.1 || second.0 == best {
                (third, second) = (second, (next, own));
            } else if own >= third.1 || third.0 == best || third.0 == second.0 {
                third = (next, own);
            }
        }
    }
    (best, height)
}

/// Where a value changes its sign between two places, by straight lines that
/// keep both sides (the method called Illinois; Dowell and Jarratt 1971).
fn root(
    (mut left, mut below): (f64, f64),
    (mut right, mut above): (f64, f64),
    at: impl Fn(f64) -> f64,
) -> f64 {
    if below == 0.0 {
        return left;
    }
    let length = right - left;
    for _ in 0..100 {
        // It can stay at the value, of which the first moment is wanted.
        if right - left <= 1e-14 * length {
            break;
        }
        let guess = right - above * (right - left) / (above - below);
        let inside = guess > left && guess < right;
        let next = if inside { guess } else { f64::midpoint(left, right) };
        if next <= left || next >= right {
            break;
        }
        let value = at(next);
        if side(value, 0.0) == side(below, 0.0) {
            (left, below) = (next, value);
            above /= 2.0;
        } else {
            // The right end is always at the level or beyond it.
            let same = side(value, 0.0) == side(above, 0.0);
            (right, above) = (next, value);
            if same {
                below /= 2.0;
            }
        }
    }
    right
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_summit_is_found_exactly() {
        let hill = |t: f64| 3.0 - (t - 0.3) * (t - 0.3) + 0.2 * (t - 0.3).powi(3);
        let (time, height) = climb(0.0, 1.0, 1e-8, hill);
        assert!((time - 0.3).abs() < 1e-7 && height <= 3.0 && height > 3.0 - 1e-13, "{time}");
        // One that lies between the first two samples.
        let list: Vec<(f64, f64)> =
            [0.0, 0.4, 0.7, 1.0].iter().map(|t: &f64| (*t, -(t - 0.1) * (t - 0.1))).collect();
        let at = |t: f64| -(t - 0.1) * (t - 0.1);
        let (position, top) = summit(&list, 1.0, f64::NEG_INFINITY, at);
        assert_eq!(position, Some(1));
        assert!((top.0 - 0.1).abs() < 1e-7, "{top:?}");
        assert_eq!(summit(&list, 1.0, 5.0, at).0, None);
    }

    #[test]
    fn a_root_is_found_exactly() {
        let line = |t: f64| t * t * t - 0.2;
        let found = root((0.0, -0.2), (1.0, 0.8), line);
        assert!((found - 0.2_f64.cbrt()).abs() < 1e-13, "{found}");
        // It stays there.
        let found = root((0.0, -0.3), (1.0, 0.0), |t: f64| (t - 0.3).min(0.0));
        assert!((found - 0.3).abs() < 1e-13, "{found}");
    }
}
