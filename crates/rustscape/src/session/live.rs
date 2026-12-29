//! Looking at a run while it goes on.
//!
//! The run never waits for who looks: there is room for one [`Picture`]
//! between them, and a new one takes the place of an older one. Nothing here
//! changes where steps end, except a change of an input, which is an event.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::json;

use super::journal::Journal;
use super::quantity::to_si;
use super::view::{length, numbers, singles, water};
use super::{Channel, CompiledModel, Outcome, Simulation, Snapshot};
use crate::results::Selection;
use crate::solver::{Progress, poll};
use crate::{Diagnostic, Pose};

/// Whether the program can ask for the time. In a browser, asking would end it.
const HAS_CLOCK: bool = !cfg!(all(target_family = "wasm", target_os = "unknown"));
/// The longest time in seconds that a run waits before it looks whether it
/// should end.
const NAP: f64 = 0.02;
/// A change waits for the end of a step if that is not farther away, in seconds
/// of the clock.
const SOON: f64 = 0.02;
/// A picture may take this part of the time of a run.
const SHARE: f64 = 0.02;

/// What to see of a run, and how fast it goes; see [`Simulation::watch`].
#[derive(Debug, Clone, PartialEq)]
pub struct WatchOptions {
    /// Patterns of variables whose values are in each picture, as in
    /// `robot.*.q`. They need not be recorded. See [`Selection`].
    pub variables: Vec<String>,
    /// The most pictures in a second of the clock.
    pub rate: f64,
    /// Seconds of the model in a second of the clock. Without it, the run is as
    /// fast as it can be.
    pub pace: Option<f64>,
    /// Whether the run waits at its start until somebody lets it go on.
    pub paused: bool,
}

impl Default for WatchOptions {
    fn default() -> Self {
        Self { variables: Vec::new(), rate: 60.0, pace: None, paused: false }
    }
}

impl WatchOptions {
    /// Pictures with the variables that match these patterns.
    #[must_use]
    pub fn of(patterns: &[&str]) -> Self {
        let variables = patterns.iter().map(ToString::to_string).collect();
        Self { variables, ..Self::default() }
    }

    /// The same at a pace: seconds of the model in a second of the clock.
    #[must_use]
    pub fn at_pace(self, pace: f64) -> Self {
        Self { pace: Some(pace), ..self }
    }
}

/// What a run was doing when a picture was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RunState {
    /// It goes on.
    Running,
    /// Somebody who watches has paused it.
    Paused,
    /// It is not being advanced: it has reached a time, ended or failed.
    Resting,
}

/// A run at one moment.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Picture {
    /// The time in the model, in seconds.
    pub time: f64,
    /// Where the bodies are, in the order of [`Watch::bodies`].
    pub places: Vec<Pose>,
    /// The values in SI units, in the order of [`Watch::variables`].
    pub values: Vec<f64>,
    /// How many seconds of the clock the run is behind its pace. Zero if it
    /// keeps it or has none.
    pub behind: f64,
    /// What the run was doing.
    pub state: RunState,
    /// Counts the pictures of the run from one. Some are missing for whoever is
    /// too slow for them.
    pub number: u64,
    /// The points of the mooring lines between their ends, one line after the other,
    /// as [`Simulation::shapes`] names them.
    pub bends: Vec<[f64; 3]>,
}

impl Picture {
    /// The picture as JSON, for a program that draws it: `time`, `behind`,
    /// `state` as `running`, `paused` or `resting`, `number`, `values` with
    /// `null` for what is not finite, and `places` and `bends` as the fields `poses`
    /// and `bends` of [`Simulation::motion`]: seven numbers of 32 bits for each body in
    /// base 64, and three for each point of a mooring line.
    #[must_use]
    pub fn to_json(&self) -> String {
        json!({
            "time": self.time,
            "behind": self.behind,
            "state": match self.state {
                RunState::Running => "running",
                RunState::Paused => "paused",
                RunState::Resting => "resting",
            },
            "number": self.number,
            "values": self.values,
            "places": singles(numbers(&self.places)),
            "bends": singles(self.bends.iter().flatten().copied())
        })
        .to_string()
    }
}

/// A change of an input or an adjustable parameter during a run.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct InputChange {
    /// When it took place, in seconds.
    pub time: f64,
    /// The input or parameter.
    pub name: String,
    /// Its new value in SI units.
    pub value: f64,
}

impl InputChange {
    /// A change to a value in SI units.
    #[must_use]
    pub fn new(time: f64, name: impl Into<String>, value: f64) -> Self {
        Self { time, name: name.into(), value }
    }
}

const HEAD: &str = "time,value,name";

/// Changes as a table that [`read_changes`] reads without a loss.
#[must_use]
pub fn write_changes(changes: &[InputChange]) -> String {
    let line = |own: &InputChange| format!("{:?},{:?},{}\n", own.time, own.value, own.name);
    std::iter::once(format!("{HEAD}\n")).chain(changes.iter().map(line)).collect()
}

/// Reads the table of [`write_changes`]: the line `time,value,name`, then one
/// line for each change, in seconds and SI units.
///
/// # Errors
///
/// Fails at a line that is something else.
pub fn read_changes(text: &str) -> Outcome<Vec<InputChange>> {
    let wrong = |line: usize, what: String| {
        let text = format!("line {} of the changes {what}", line + 1);
        Diagnostic::error("invalid-value", text).help(format!(
            "the first line is `{HEAD}`; the others are as `2.5,10,load`, in seconds and SI units"
        ))
    };
    let mut lines = text.lines().map(str::trim).enumerate();
    match lines.next() {
        Some((_, HEAD)) => {}
        _ => return Err(wrong(0, format!("is not `{HEAD}`")).into()),
    }
    let mut changes = Vec::new();
    for (k, line) in lines.filter(|(_, line)| !line.is_empty()) {
        // A name can contain commas, as `u(1,2)`.
        let mut parts = line.splitn(3, ',').map(str::trim);
        let mut number = || parts.next()?.parse::<f64>().ok().filter(|own| own.is_finite());
        let numbers = (number(), number());
        let (Some(time), Some(value), Some(name)) = (numbers.0, numbers.1, parts.next()) else {
            return Err(wrong(k, format!("is `{line}`")).into());
        };
        changes.push(InputChange::new(time, name, value));
    }
    Ok(changes)
}

/// Which inputs have changed, and which will.
#[derive(Debug, Clone, Default)]
pub(super) struct Log {
    done: Arc<Vec<InputChange>>,
    /// Those that wait, in the order of their times.
    planned: Arc<Vec<InputChange>>,
    /// Everything that was done to the run.
    pub journal: Journal,
}

impl Log {
    /// The time of the next change.
    fn next(&self) -> Option<f64> {
        self.planned.first().map(|own| own.time)
    }

    /// Plans a change after those with the same time.
    fn plan(&mut self, change: InputChange) {
        let planned = Arc::make_mut(&mut self.planned);
        let place = planned.partition_point(|own| own.time <= change.time);
        planned.insert(place, change);
    }
}

/// How a part of an advance ended; see [`Simulation::advance_while`].
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Turn {
    /// The advance has ended.
    Done(Progress),
    /// The clock said that it is enough for now.
    More,
    /// The run is paused or ahead of its pace. There is nothing to do for this
    /// many seconds, unless somebody who watches wants something.
    Wait(f64),
}

/// What a run and those who watch it share.
#[derive(Debug, Default)]
struct Desk {
    picture: Option<Arc<Picture>>,
    /// Changes that the run has not seen: names with values in SI units.
    wishes: Vec<(String, f64)>,
    pace: Option<f64>,
    paused: bool,
    /// The run is gone.
    over: bool,
}

#[derive(Debug, Default)]
struct Shared {
    desk: Mutex<Desk>,
    /// There is a new picture, or there will be no more.
    shown: Condvar,
    /// Somebody wants something of the run.
    asked: Condvar,
    /// Whether the run has to look at the desk.
    news: AtomicBool,
}

impl Shared {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What does not change while somebody watches.
#[derive(Debug)]
struct Subject {
    model: CompiledModel,
    bodies: Vec<String>,
    variables: Vec<Channel>,
}

/// Follows a run while another thread advances it, or between the parts of an
/// advance; see [`Simulation::watch`].
///
/// A copy looks at the same run and gets every picture that it asks for in
/// time, whatever others took.
#[derive(Debug, Clone)]
pub struct Watch {
    shared: Arc<Shared>,
    subject: Arc<Subject>,
    /// The number of the picture that was taken last.
    seen: u64,
}

impl Watch {
    /// The names of the bodies, with the path of their mechanism.
    #[must_use]
    pub fn bodies(&self) -> &[String] {
        &self.subject.bodies
    }

    /// The variables whose values are in each picture.
    #[must_use]
    pub fn variables(&self) -> &[Channel] {
        &self.subject.variables
    }

    /// The newest picture, unless it was taken already. This never waits.
    pub fn latest(&mut self) -> Option<Arc<Picture>> {
        let picture = self.shared.desk().picture.clone();
        self.take(picture)
    }

    /// The newest picture that was not taken yet. If there is none, this waits
    /// for one, for at most this many seconds. `None` also means that there will
    /// be no more, which [`is_over`](Self::is_over) tells.
    pub fn wait(&mut self, seconds: f64) -> Option<Arc<Picture>> {
        let (long, seen) = (duration(seconds), self.seen);
        let nothing =
            |own: &mut Desk| !own.over && own.picture.as_ref().is_none_or(|own| own.number <= seen);
        let desk = self.shared.shown.wait_timeout_while(self.shared.desk(), long, nothing);
        let picture = desk.unwrap_or_else(PoisonError::into_inner).0.picture.clone();
        self.take(picture)
    }

    fn take(&mut self, picture: Option<Arc<Picture>>) -> Option<Arc<Picture>> {
        let picture = picture.filter(|own| own.number > self.seen)?;
        self.seen = picture.number;
        Some(picture)
    }

    /// Whether the simulation is gone and its last picture was taken, so that no
    /// new picture will come.
    #[must_use]
    pub fn is_over(&self) -> bool {
        let desk = self.shared.desk();
        desk.over && desk.picture.as_ref().is_none_or(|own| own.number <= self.seen)
    }

    fn ask(&self, change: impl FnOnce(&mut Desk)) {
        change(&mut self.shared.desk());
        self.shared.news.store(true, Ordering::Release);
        self.shared.asked.notify_all();
    }

    /// Lets the run wait. The clock of its pace waits too.
    pub fn pause(&self) {
        self.ask(|own| own.paused = true);
    }

    /// Lets the run go on.
    pub fn resume(&self) {
        self.ask(|own| own.paused = false);
    }

    /// Whether the run is paused, or will be after its present step.
    #[must_use]
    pub fn is_paused(&self) -> bool {
        self.shared.desk().paused
    }

    /// Seconds of the model in a second of the clock, if there is a pace.
    #[must_use]
    pub fn pace(&self) -> Option<f64> {
        self.shared.desk().pace
    }

    /// Chooses how many seconds of the model go by in a second of the clock.
    /// Without a pace, the run is as fast as it can be.
    ///
    /// # Errors
    ///
    /// Fails if the pace is not above zero.
    pub fn set_pace(&self, pace: Option<f64>) -> Outcome<()> {
        check_pace(pace)?;
        self.ask(|own| own.pace = pace);
        Ok(())
    }

    /// Changes an input or an adjustable parameter from the moment on that the
    /// run shows. The value is in the given unit, or in SI units without one.
    ///
    /// The run does this between two steps and notes it among
    /// [`Simulation::changes`]. If several values for one name come between two
    /// steps, only the last counts.
    ///
    /// # Errors
    ///
    /// Fails if there is no such name, the unit does not fit, the value is not
    /// finite, or the simulation is gone.
    pub fn set(&self, name: &str, value: f64, unit: Option<&str>) -> Outcome<()> {
        let own = self.subject.model.changeable(name)?;
        let value = to_si(name, &own, value, unit)?;
        check_finite(name, value)?;
        if self.shared.desk().over {
            return Err(Diagnostic::error("invalid-request", "this run is over").into());
        }
        self.ask(|desk| {
            desk.wishes.retain(|own| own.0 != name);
            desk.wishes.push((name.to_owned(), value));
        });
        Ok(())
    }
}

fn check_finite(name: &str, value: f64) -> Outcome<()> {
    if value.is_finite() {
        return Ok(());
    }
    let text = format!("`{name}` cannot become {value}");
    Err(Diagnostic::error("invalid-value", text).into())
}

fn check_pace(pace: Option<f64>) -> Outcome<()> {
    if pace.is_none_or(|own| own > 0.0 && own.is_finite()) {
        return Ok(());
    }
    let text = "a pace is a number of seconds of the model in one of the clock, above zero";
    Err(Diagnostic::error("invalid-setting", text).into())
}

/// A time that is no error if it is endless or below zero.
fn duration(seconds: f64) -> Duration {
    Duration::try_from_secs_f64(seconds.max(0.0)).unwrap_or(Duration::from_hours(24 * 365))
}

/// The clock of a run, in seconds of an own count.
#[derive(Debug, Clone, Copy)]
struct Clock(Option<Instant>);

impl Clock {
    fn start() -> Self {
        Self(HAS_CLOCK.then(Instant::now))
    }

    fn now(self) -> f64 {
        self.0.map_or(0.0, |own| own.elapsed().as_secs_f64())
    }
}

/// The run before its last step.
struct Before {
    snapshot: Snapshot,
    time: f64,
    /// How many messages the model had written.
    written: usize,
    /// The values of the symbols that pictures need.
    values: Vec<f64>,
}

/// The side of a run that somebody watches.
pub(super) struct Live {
    shared: Arc<Shared>,
    /// The symbols that pictures need: those that decide where the bodies of
    /// each scene are, then the chosen variables, and then the points of lines.
    symbols: Vec<usize>,
    /// How many of them belong to each scene.
    counts: Vec<usize>,
    /// How many of them belong to lines.
    bends: usize,
    clock: Clock,
    /// The shortest time between two pictures.
    interval: f64,
    pace: Option<f64>,
    /// A moment of the clock and the time of the model that belongs to it.
    anchor: Option<(f64, f64)>,
    /// The time of the model at which the run is paused.
    paused: Option<f64>,
    /// The run before its last step, if it has a pace.
    before: Option<Before>,
    /// How the advance to a time ended, which the clock has not reached.
    ended: Option<(Progress, f64)>,
    /// When the last picture was made, and how long that took.
    last: (f64, f64),
    /// The time of the model in the last picture.
    shown: f64,
    /// The clock when the run was asked last.
    now: f64,
    count: u64,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.shared.desk().over = true;
        self.shared.shown.notify_all();
    }
}

impl Live {
    /// The time of the model that the clock has reached. Without a pace, it is
    /// that of the run.
    fn wanted(&self, time: f64) -> f64 {
        match (self.paused, self.pace, self.anchor) {
            (Some(own), ..) => own,
            (None, Some(pace), Some((since, begin))) => begin + (self.now - since) * pace,
            _ => time,
        }
    }

    /// The program changed something at the end of the last step, so that this
    /// step cannot be undone any more.
    pub fn touch(&mut self) {
        self.before = None;
    }

    /// The program took the run to another time.
    pub fn jump(&mut self, time: f64) {
        (self.before, self.ended, self.anchor) = (None, None, None);
        self.shown = f64::NEG_INFINITY;
        self.paused = self.paused.map(|_| time);
    }

    /// Seconds until the next picture may be made.
    fn rest(&self) -> f64 {
        self.last.0 + self.interval.max(self.last.1 / SHARE) - self.now
    }

    /// Whether a run that goes on needs a picture before its next step. With a
    /// pace it will soon be where the clock is, which is the better picture. If
    /// it does not come there, it is shown where it is.
    fn is_overdue(&self) -> bool {
        self.rest() <= self.pace.map_or(0.0, |_| -self.interval)
    }

    /// The next picture is due at once.
    fn hurry(&mut self) {
        self.last.0 = f64::NEG_INFINITY;
    }
}

impl CompiledModel {
    /// The unit of something that can change during a run.
    pub(super) fn changeable(&self, name: &str) -> Result<crate::units::Unit, Diagnostic> {
        let is_input = self.inner().runtime().inputs.contains_key(name);
        if is_input || self.inner().adjustable().iter().any(|(own, _)| own == name) {
            return self.known_unit(name);
        }
        let text = format!("`{name}` is neither an input nor an adjustable parameter");
        let message = Diagnostic::error("unknown-name", text);
        if self.inner().model().parameter(name).is_some() {
            return Err(message.help("name the parameter as adjustable when compiling"));
        }
        let known = [self.inputs(), self.parameters()].concat();
        let names: Vec<String> = known.iter().map(|own| format!("`{}`", own.name)).collect();
        Err(message.help(match names.as_slice() {
            [] => "this model has none".to_owned(),
            _ => format!("there are {}", names.join(", ")),
        }))
    }
}

impl Simulation {
    /// Lets somebody follow this run while it goes on. The [`Watch`] can move to
    /// another thread, and [`advance_for`](Self::advance_for) serves programs
    /// that have only one.
    ///
    /// The results stay the same to the last bit, whether somebody watches or
    /// not. Pictures show only steps that count. Whoever is too slow for them
    /// misses some, and the run does not wait: making them takes at most a
    /// fiftieth of its time.
    ///
    /// With a pace, the run waits for the clock after each step, and pictures
    /// show it where the clock is, also within a step. The results are up to one
    /// step ahead then. The clock goes on between two advances; pause the run
    /// if it should not.
    ///
    /// Another call takes the place of the first one, whose [`Watch`] is over.
    /// When the last copy of the watch is gone, the run waits no more: neither
    /// for its pace nor for the end of a pause.
    ///
    /// ```
    /// use rustscape::session::{CompileOptions, Options, Project, WatchOptions};
    ///
    /// let text = "mechanism pendulum
    ///   bodies
    ///     bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
    ///   end
    ///   joints
    ///     hinge = revolute(ground, bob, [0 -1 0]);
    ///   end
    /// end";
    /// let model = Project::from_text("pendulum.scape", text).model(None, &[])?;
    /// let mut run = model.compile(&CompileOptions::default())?.simulate(&Options::until(1.0))?;
    /// let mut watch = run.watch(&WatchOptions::of(&["hinge.q"]))?;
    /// let screen = std::thread::spawn(move || {
    ///     let mut last = None;
    ///     while !watch.is_over() {
    ///         last = watch.wait(1.0).or(last);
    ///     }
    ///     last
    /// });
    /// run.run()?;
    /// let angle = run.value("hinge.q", None)?;
    /// drop(run);
    /// let last = screen.join().unwrap().unwrap();
    /// assert_eq!((last.time, last.values[0]), (1.0, angle));
    /// # Ok::<(), rustscape::session::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if a pattern matches nothing, or the rate or pace is not above zero.
    pub fn watch(&mut self, options: &WatchOptions) -> Outcome<Watch> {
        check_pace(options.pace)?;
        if options.rate.is_nan() || options.rate <= 0.0 {
            let text = "the rate of pictures must be above zero";
            return Err(Diagnostic::error("invalid-setting", text).into());
        }
        let model = self.model().clone();
        let mut variables = Vec::new();
        if !options.variables.is_empty() {
            variables = model.variables();
            let names: Vec<&str> = variables.iter().map(|own| own.name.as_str()).collect();
            let patterns: Vec<&str> = options.variables.iter().map(String::as_str).collect();
            let chosen = Selection::new(&patterns).choose(&names)?;
            let chosen: std::collections::HashSet<String> =
                chosen.into_iter().map(str::to_owned).collect();
            variables.retain(|own| chosen.contains(&own.name));
        }
        let symbol = |name: &str| {
            self.run.symbol(name).ok_or_else(|| {
                let text = format!("the view needs `{name}`, which this run does not compute");
                Diagnostic::error("nothing-to-show", text)
            })
        };
        let (mut symbols, mut counts, mut bodies) = (Vec::new(), Vec::new(), Vec::new());
        for scene in &model.inner().model().scenes {
            let names = scene.needed();
            counts.push(names.len());
            for name in &names {
                symbols.push(symbol(name)?);
            }
            bodies
                .extend(scene.scenery.figures(1.0).iter().map(|own| body(&scene.path, &own.name)));
        }
        for own in &variables {
            symbols.push(symbol(&own.name)?);
        }
        let strands = self.strands_now();
        let bends: Vec<usize> =
            water::needed(&strands).filter_map(|name| self.run.symbol(name)).collect();
        symbols.extend(&bends);
        let shared = Arc::new(Shared::default());
        (shared.desk().pace, shared.desk().paused) = (options.pace, options.paused);
        self.live = Some(Box::new(Live {
            shared: Arc::clone(&shared),
            symbols,
            counts,
            bends: bends.len(),
            clock: Clock::start(),
            interval: 1.0 / options.rate,
            pace: options.pace,
            anchor: None,
            paused: options.paused.then(|| self.time()),
            before: None,
            ended: None,
            last: (f64::NEG_INFINITY, 0.0),
            shown: f64::NEG_INFINITY,
            now: 0.0,
            count: 0,
        }));
        let subject = Arc::new(Subject { model, bodies, variables });
        Ok(Watch { shared, subject, seen: 0 })
    }

    /// The changes of inputs and adjustable parameters since the run started, as
    /// far as they took place while somebody watched or came from
    /// [`repeat`](Self::repeat). Together with the inputs at the start they
    /// repeat the run.
    #[must_use]
    pub fn changes(&self) -> &[InputChange] {
        &self.log.done
    }

    /// Lets changes happen that [`changes`](Self::changes) of another run
    /// returned. If that is a run of the same compiled model with the same
    /// options, inputs and advances, all results are the same to the last bit,
    /// whether somebody watches or not.
    ///
    /// After a [`restore`](Self::restore) the solver begins anew with what it
    /// had computed, so a run that went back is repeated except for rounding.
    ///
    /// Other lists work too: a step that would pass a change ends there. Only
    /// with simulation units, a change waits for the end of the step that
    /// reaches it. Changes that were planned before and did not happen yet are
    /// forgotten.
    ///
    /// # Errors
    ///
    /// Fails if a time is in the past, a value is not finite, or a name is
    /// neither an input nor an adjustable parameter.
    pub fn repeat(&mut self, changes: &[InputChange]) -> Outcome<()> {
        for own in changes {
            self.model().changeable(&own.name)?;
            check_finite(&own.name, own.value)?;
            if own.time.is_nan() || own.time < self.time() {
                let text = format!(
                    "`{}` cannot change at {} s, since the run is at {} s",
                    own.name,
                    own.time,
                    self.time()
                );
                return Err(Diagnostic::error("invalid-request", text).into());
            }
        }
        let mut planned = changes.to_vec();
        planned.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.log.planned = Arc::new(planned);
        Ok(())
    }

    /// Advances to a time like [`advance_to`](Self::advance_to), but returns
    /// after about so many seconds of the clock, for a program that has something
    /// else to do in between. `None` means that there is more to do: call it
    /// again with the same time.
    ///
    /// The results do not depend on how often it returns. That is different if a
    /// program advances to times in between, where steps then have to end.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_for(&mut self, time: f64, seconds: f64) -> Outcome<Option<Progress>> {
        let clock = self.live.as_ref().map_or_else(Clock::start, |own| own.clock);
        let (end, mut first) = (clock.now() + seconds.max(0.0), true);
        loop {
            // At least one step, so that it ends some time.
            let mut ask = || {
                let now = clock.now();
                (std::mem::take(&mut first) || now < end).then_some(now)
            };
            match self.advance_while(time, &mut ask)? {
                Turn::Done(progress) => return Ok(Some(progress)),
                Turn::More => return Ok(None),
                Turn::Wait(long) => {
                    let left = end - clock.now();
                    if left <= 0.0 {
                        return Ok(None);
                    }
                    self.nap(long.min(left))?;
                }
            }
        }
    }

    /// Advances to a time without ever asking for the time or waiting, for
    /// surroundings that have no clock or no way to wait, such as a browser.
    ///
    /// `clock` gives seconds that count from any moment, always the same one. It
    /// is asked before each step, and ends this part of the advance with `None`.
    /// The results do not depend on where parts end.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn advance_while(
        &mut self,
        time: f64,
        clock: &mut dyn FnMut() -> Option<f64>,
    ) -> Outcome<Turn> {
        let turn = self.turn(time, clock);
        let reached = self.time();
        self.log.journal.advance(time, reached);
        if !matches!(turn, Ok(Turn::More | Turn::Wait(_))) {
            self.show_rest();
        }
        turn
    }

    /// Whether an advance has to look at more than the equations.
    pub(super) fn is_followed(&self) -> bool {
        self.live.is_some() || !self.log.planned.is_empty()
    }

    /// Advances with somebody who watches, or with planned changes. It is apart
    /// from other advances, since runs can nest and share one stack.
    #[inline(never)]
    pub(super) fn advance_followed(&mut self, time: f64) -> Outcome<Progress> {
        let clock = self.live.as_ref().map_or(Clock(None), |own| own.clock);
        loop {
            match self.advance_while(time, &mut || Some(clock.now()))? {
                Turn::Done(progress) => return Ok(progress),
                Turn::More => {}
                Turn::Wait(seconds) => self.nap(seconds)?,
            }
        }
    }

    /// Waits until somebody wants something, but only shortly.
    fn nap(&self, seconds: f64) -> Outcome<()> {
        let Some(live) = self.live.as_ref().filter(|_| HAS_CLOCK) else {
            let text = "a run cannot wait here, since there is no clock";
            return Err(Diagnostic::error("invalid-request", text)
                .help("advance it with `advance_while`")
                .into());
        };
        let shared = &live.shared;
        let nothing = |_: &mut Desk| !shared.news.load(Ordering::Acquire);
        let long = duration(seconds.min(NAP));
        drop(shared.asked.wait_timeout_while(shared.desk(), long, nothing));
        Ok(())
    }

    fn turn(&mut self, to: f64, clock: &mut dyn FnMut() -> Option<f64>) -> Outcome<Turn> {
        self.start()?;
        if let Some(live) = &mut self.live {
            // A longer advance goes on from where the last one has ended.
            live.ended = live.ended.filter(|own| own.0 != Progress::Reached || own.1 == to);
        }
        let waits = self.live.as_ref().is_some_and(|own| own.ended.is_some());
        if !(waits || to > self.time()) {
            // Either it is there, or it says why this cannot be.
            return Ok(self.proceed(to)?.map_or(Turn::More, Turn::Done));
        }
        let Some(mut now) = clock() else { return Ok(Turn::More) };
        loop {
            self.hear(now)?;
            if let Some(seconds) = self.waits() {
                if self.canceller().take() {
                    return Ok(Turn::Done(Progress::Cancelled));
                }
                poll(self.time()).map_err(|errors| self.explain(errors))?;
                return Ok(Turn::Wait(seconds));
            }
            if let Some((progress, _)) = self.live.as_mut().and_then(|own| own.ended.take()) {
                return Ok(Turn::Done(progress));
            }
            // A step that is made again begins before what was shown.
            let time = self.time();
            if self.live.as_ref().is_some_and(|own| own.is_overdue() && time >= own.shown) {
                self.show(self.time(), RunState::Running);
            }
            self.change_inputs(to)?;
            if let Some(progress) = self.one_step(to)? {
                match &mut self.live {
                    Some(live) if live.pace.is_some() && progress != Progress::Cancelled => {
                        live.ended = Some((progress, to));
                    }
                    _ => return Ok(Turn::Done(progress)),
                }
            }
            let Some(next) = clock() else { return Ok(Turn::More) };
            now = next;
        }
    }

    /// Takes over what somebody who watches wants.
    fn hear(&mut self, now: f64) -> Outcome<()> {
        let time = self.time();
        let Some(live) = &mut self.live else { return Ok(()) };
        live.now = now;
        if live.anchor.is_none() {
            live.anchor = Some((now, time));
        }
        let waits = live.pace.is_some() || live.paused.is_some();
        if waits && Arc::strong_count(&live.shared) == 1 {
            // Nobody is left who could let it go on.
            let mut desk = live.shared.desk();
            (desk.pace, desk.paused) = (None, false);
            live.shared.news.store(true, Ordering::Release);
        }
        if !live.shared.news.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        let (wishes, pace, paused) = {
            let mut desk = live.shared.desk();
            (std::mem::take(&mut desk.wishes), desk.pace, desk.paused)
        };
        // A run that was behind has no debts after this.
        let shown = live.wanted(time).min(time);
        if pace != live.pace || paused != live.paused.is_some() {
            live.anchor = Some((now, shown));
            (live.pace, live.paused) = (pace, paused.then_some(shown));
            live.hurry();
        }
        if wishes.is_empty() {
            return Ok(());
        }
        let mut at = time;
        // Simulation units may be unable to go back.
        if self.units.is_none()
            && (time - shown) / pace.unwrap_or(1.0) > SOON
            && let Some(before) = live.before.take()
        {
            // The step went on where somebody has not looked yet. It is made again
            // and ends at the change.
            at = shown.max(before.time + 1e-3 * (time - before.time));
            live.paused = live.paused.map(|_| at);
            live.ended = None;
            self.undo(&before)?;
        }
        let planned = Arc::make_mut(&mut self.log.planned);
        planned.retain(|own| own.time != at || wishes.iter().all(|(name, _)| *name != own.name));
        for (name, value) in wishes {
            self.log.plan(InputChange { time: at, name, value });
        }
        Ok(())
    }

    /// Returns to the beginning of the last step.
    fn undo(&mut self, before: &Before) -> Outcome<()> {
        let planned = std::mem::take(&mut self.log);
        self.go_back(&before.snapshot)?;
        self.log = planned;
        self.run.forget_messages(before.written);
        Ok(())
    }

    /// How long there is nothing to do, if the clock has to come first.
    fn waits(&mut self) -> Option<f64> {
        let time = self.time();
        let live = self.live.as_ref()?;
        let wanted = live.wanted(time);
        if live.paused.is_some() {
            if time < wanted {
                return None;
            }
            if live.last.0 == f64::NEG_INFINITY {
                self.show(wanted, RunState::Paused);
            }
            return Some(f64::INFINITY);
        }
        let ahead = (time - wanted) / live.pace?;
        if ahead <= 0.0 {
            return None;
        }
        if live.rest() <= 0.0 {
            self.show(wanted, RunState::Running);
        }
        Some(ahead.min(self.live.as_ref()?.rest().max(0.0)))
    }

    /// Lets planned changes happen whose time has come. At the end of an advance
    /// they wait for the next one.
    fn change_inputs(&mut self, to: f64) -> Outcome<()> {
        let time = self.time();
        while time < to && self.log.next().is_some_and(|own| own <= time) {
            let own = Arc::make_mut(&mut self.log.planned).remove(0);
            self.change(&own.name, own.value, None)?;
            let own = InputChange { time, ..own };
            self.log.journal.change(own.clone());
            Arc::make_mut(&mut self.log.done).push(own);
        }
        Ok(())
    }

    /// One step of an advance that is made again, with the changes before it.
    pub(super) fn next_step(&mut self, to: f64) -> Outcome<Option<Progress>> {
        self.change_inputs(to)?;
        self.one_step(to)
    }

    /// Notes a change that the program has made itself.
    pub(super) fn note(&mut self, name: &str, value: f64) {
        let time = self.time();
        if self.live.is_some() && self.is_started() {
            let change = InputChange { time, name: name.to_owned(), value };
            Arc::make_mut(&mut self.log.done).push(change);
        }
    }

    /// A step that ends at the next planned change if it would pass it. Which
    /// steps end there must not depend on whether the change was planned or came
    /// from somebody who watched, so the step is always tried as if there were
    /// no change.
    fn one_step(&mut self, to: f64) -> Outcome<Option<Progress>> {
        // Simulation units may be unable to go back.
        let cuts = self.units.is_none();
        let next = self.log.next().filter(|own| cuts && *own < to);
        let has_pace = self.live.as_ref().is_some_and(|own| own.pace.is_some());
        let before = (next.is_some() || has_pace).then(|| Before {
            snapshot: self.snapshot(),
            time: self.time(),
            written: self.run.messages().len(),
            values: self.gather(None),
        });
        let mut ended = self.proceed(to);
        if let (Some(next), Some(before)) = (next, &before) {
            // A step that fails beyond the change has done nothing.
            let passed = self.time() > next;
            if passed {
                self.undo(before)?;
            }
            if passed || ended.is_err() {
                ended = self.proceed(next);
                ended = ended.map(|own| own.filter(|own| *own != Progress::Reached));
            }
        }
        if let Some(live) = &mut self.live {
            live.before = before.filter(|_| has_pace);
        }
        ended
    }

    /// The present values of the symbols that pictures need, or those of all.
    fn gather(&self, from: Option<&[f64]>) -> Vec<f64> {
        let Some(live) = &self.live else { return Vec::new() };
        let all = from.or_else(|| Some(self.run.moment()?.values())).unwrap_or_default();
        live.symbols.iter().map(|own| all.get(*own).copied().unwrap_or(f64::NAN)).collect()
    }

    /// What pictures need, at a time that is not after the present one.
    fn values_at(&self, time: f64) -> Vec<f64> {
        let now = self.time();
        let last = self.gather(None);
        let before = self.live.as_ref().and_then(|own| own.before.as_ref());
        let Some(before) = before.filter(|own| time < now && own.time < now) else { return last };
        // The functions of a simulation unit are only for its own steps.
        if self.units.is_none()
            && let Some(own) = self.run.values_within(time)
        {
            return self.gather(Some(&own));
        }
        let part = ((time - before.time) / (now - before.time)).clamp(0.0, 1.0);
        before.values.iter().zip(&last).map(|(a, b)| a + part * (b - a)).collect()
    }

    /// Makes a picture. One that cannot be made is left out: it must not end the
    /// run.
    fn show(&mut self, at: f64, state: RunState) {
        let begin = Clock::start();
        let mut values = self.values_at(at);
        let time = self.time();
        let scenes = &self.model().inner().model().scenes;
        let Some(live) = &self.live else { return };
        let mut places = Vec::new();
        let mut from = 0;
        for (scene, count) in scenes.iter().zip(&live.counts) {
            let Ok(own) = scene.scenery.poses(&values[from..from + count]) else { return };
            places.extend(own);
            from += count;
        }
        values.drain(..from);
        let bends = values.split_off(values.len().saturating_sub(live.bends));
        let bends = bends.as_chunks().0.to_vec();
        let behind = live.pace.map_or(0.0, |pace| (live.wanted(time) - time) / pace).max(0.0);
        let Some(live) = &mut self.live else { return };
        live.count += 1;
        let picture =
            Picture { time: at, places, values, behind, state, number: live.count, bends };
        live.shared.desk().picture = Some(Arc::new(picture));
        live.shared.shown.notify_all();
        live.last = (live.now, begin.now());
        live.shown = at;
    }

    /// Shows where the run stays.
    pub(super) fn show_rest(&mut self) {
        if self.live.is_some() && self.is_started() {
            self.show(self.time(), RunState::Resting);
        }
    }

    /// Where all bodies are. This starts the run if nobody did.
    pub(super) fn places_now(&mut self) -> Outcome<Vec<Pose>> {
        self.check_scenes()?;
        self.start()?;
        let mut places = Vec::new();
        for scene in &self.model().inner().model().scenes {
            let names = scene.needed();
            let values: Vec<f64> =
                names.iter().map(|name| self.run.value(name).unwrap_or(0.0)).collect();
            places.extend(scene.scenery.poses(&values)?);
        }
        Ok(places)
    }

    /// The shapes of the bodies that [`Watch::bodies`] names, as JSON: the field
    /// `bodies` of [`motion`](Self::motion), and its fields `sea` and `strands` if
    /// there are such. What has no end, as the ground, is drawn as far as the run may
    /// need at its present place.
    ///
    /// # Errors
    ///
    /// Fails if the model has no mechanism, or its bodies have more than a
    /// million triangles.
    pub fn shapes(&mut self) -> Outcome<String> {
        let places = self.places_now()?;
        let reach = places.iter().map(|own| length(&own.position)).fold(0.0, f64::max);
        let bodies = self.bodies(2.0 * reach, &std::collections::BTreeSet::new());
        let mut shapes = json!({ "bodies": bodies });
        water::add(&mut shapes, &self.model().inner().model().scenes, &self.strands_now());
        Ok(shapes.to_string())
    }
}

/// The name of a body with the path of its mechanism.
pub(super) fn body(path: &str, name: &str) -> String {
    if path.is_empty() { name.to_owned() } else { format!("{path}.{name}") }
}
