//! What a run spends its time on.
//!
//! A run that is asked for it notes when it goes from one kind of work to
//! another. All its work happens on one thread, which holds the notes meanwhile,
//! so that nothing has to hand them down to every function. Runs that nobody
//! asks for times only look at one flag.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::time::Duration;

use crate::clock::Stopwatch;
use crate::simulator::Simulator;

/// A kind of work of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Activity {
    /// Finding out in which order the equations of a mode are solved.
    Analysis,
    /// Finding consistent values for the start.
    Start,
    /// Computing the errors of the equations, and everything that follows from
    /// their solution.
    Equations,
    /// Computing the slopes of the equations for the matrix.
    Slopes,
    /// Factorising the matrix.
    Factorisation,
    /// Solving linear equations with the factors.
    Solution,
    /// Checking the choice of states.
    States,
    /// Looking for events and handling them.
    Events,
    /// Taking samples and storing them.
    Recording,
    /// Everything else: predictions, errors, and the length and order of steps.
    Control,
}

impl Activity {
    /// All of them, in the order of a table.
    pub const ALL: [Self; 10] = [
        Self::Analysis,
        Self::Start,
        Self::Equations,
        Self::Slopes,
        Self::Factorisation,
        Self::Solution,
        Self::States,
        Self::Events,
        Self::Recording,
        Self::Control,
    ];

    /// The name in tables.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Analysis => "analysis",
            Self::Start => "start",
            Self::Equations => "equations",
            Self::Slopes => "slopes",
            Self::Factorisation => "factorisation",
            Self::Solution => "solution",
            Self::States => "choice of states",
            Self::Events => "events",
            Self::Recording => "recording",
            Self::Control => "step control",
        }
    }

    /// Whether other work within this one is counted for itself. What events and
    /// samples need is their cost, whatever it is, but the analysis of a new mode
    /// would hide it.
    fn gives_way(self, other: Self) -> bool {
        self == Self::Control || other == Self::Analysis
    }
}

/// How long a run spent on each kind of work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RunTimes([Duration; Activity::ALL.len()]);

impl RunTimes {
    /// The time for one kind of work.
    #[must_use]
    pub fn of(&self, activity: Activity) -> Duration {
        self.0[activity as usize]
    }

    /// The time for all of it.
    #[must_use]
    pub fn total(&self) -> Duration {
        self.0.iter().sum()
    }

    fn add(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(own, other)| *own += other);
    }
}

/// Writes a table of all kinds of work that took any time.
impl fmt::Display for RunTimes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.total().as_secs_f64().max(f64::MIN_POSITIVE);
        writeln!(f, "{:>10}{:>8}  work", "seconds", "share")?;
        for activity in Activity::ALL {
            let own = self.of(activity).as_secs_f64();
            if own > 0.0 {
                writeln!(f, "{own:>10.4}{:>6.1} %  {}", 100.0 * own / total, activity.name())?;
            }
        }
        Ok(())
    }
}

/// The notes of a run that is at work on this thread.
struct Notes {
    present: Activity,
    since: Stopwatch,
    times: RunTimes,
}

impl Notes {
    /// Goes on with something else and returns what it was before.
    fn turn(&mut self, activity: Activity) -> Activity {
        let now = Stopwatch::start();
        self.times.0[self.present as usize] += now.since(self.since);
        self.since = now;
        std::mem::replace(&mut self.present, activity)
    }
}

thread_local! {
    static NOTED: Cell<bool> = const { Cell::new(false) };
    static NOTES: RefCell<Option<Notes>> = const { RefCell::new(None) };
}

fn turn(activity: Activity, always: bool) -> Option<Activity> {
    NOTES.with_borrow_mut(|notes| {
        let notes = notes.as_mut()?;
        (always || notes.present.gives_way(activity)).then(|| notes.turn(activity))
    })
}

/// Does some work and notes what it was, if a run on this thread wants to know.
#[inline]
pub(crate) fn during<T>(activity: Activity, work: impl FnOnce() -> T) -> T {
    if !NOTED.get() {
        return work();
    }
    let before = turn(activity, false);
    let result = work();
    if let Some(before) = before {
        turn(before, true);
    }
    result
}

impl Simulator {
    /// Notes from now on how long each kind of work takes. This costs a little
    /// time and does not change results.
    pub fn enable_times(&mut self) {
        self.times.get_or_insert_default();
    }

    /// How long the run has spent on each kind of work since
    /// [`enable_times`](Self::enable_times) was called, or `None` if it was not.
    /// Where a program cannot ask for the time, as in a browser, all are zero.
    #[must_use]
    pub fn times(&self) -> Option<RunTimes> {
        self.times.as_deref().copied()
    }

    /// Does a part of the run, and notes the times if somebody asked for them.
    pub(crate) fn noted<T>(&mut self, activity: Activity, work: impl FnOnce(&mut Self) -> T) -> T {
        if self.times.is_none() {
            return work(self);
        }
        self.note(activity, work)
    }

    /// On its own, so that runs inside each other need little stack without this.
    #[inline(never)]
    fn note<T>(&mut self, activity: Activity, work: impl FnOnce(&mut Self) -> T) -> T {
        // A function of the host may run another model meanwhile.
        let own =
            Notes { present: activity, since: Stopwatch::start(), times: RunTimes::default() };
        let outer = (NOTED.replace(true), NOTES.replace(Some(own)));
        let result = work(self);
        turn(activity, true);
        NOTED.set(outer.0);
        if let (Some(notes), Some(times)) = (NOTES.replace(outer.1), &mut self.times) {
            times.add(&notes.times);
        }
        result
    }
}
