//! A search that is computed in steps, for programs that must do other work
//! meanwhile and have no threads for that.
//!
//! A search always does the same, so it can begin again from what it has computed
//! before and goes on where that ends. Only the runs take time worth mentioning.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rustscape_ir::Diagnostic;

use super::answer::Optimum;
use super::models::{Models, Shown, Workshop};
use super::problem::{DesignProblem, OptimiseOptions, SearchProgress};
use super::solve::solve;
use crate::Outcome;
use crate::sweep::Stop;

/// The numbers of a design, or the case that failed and why.
pub(super) type Computed = Result<Shown, (usize, Vec<Diagnostic>)>;

/// A place, and whether slopes belong to it.
type Key = (Vec<u64>, bool);

#[derive(Default)]
struct Known {
    designs: HashMap<Key, Arc<Computed>>,
    /// How many runs this step may still begin.
    room: usize,
    /// How many designs are being computed.
    busy: usize,
    /// The step is over. Designs that other threads compute are still finished,
    /// since each step has to achieve something.
    paused: bool,
    /// The search ends where the known designs end.
    ending: bool,
    progress: SearchProgress,
}

/// What a search does about a design.
pub(super) enum Turn {
    /// It is known.
    Known(Arc<Computed>),
    /// It must be computed now.
    Compute,
    /// The step is over.
    Pause,
}

/// The designs that a search has computed.
#[derive(Default)]
pub(super) struct Memory(Mutex<Known>);

impl Memory {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(place: &[f64], slopes: bool) -> Key {
        (place.iter().map(|value| value.to_bits()).collect(), slopes)
    }

    /// What to do about a design that takes so many runs. `stop` is that of the
    /// search.
    pub fn turn(&self, place: &[f64], slopes: bool, runs: usize, stop: &Stop) -> Turn {
        let mut known = self.lock();
        if let Some(found) = known.designs.get(&Self::key(place, slopes)) {
            return Turn::Known(Arc::clone(found));
        }
        if known.ending {
            stop.stop();
        } else if known.paused || known.room == 0 {
            known.paused = true;
            if known.busy == 0 {
                stop.stop();
            }
            return Turn::Pause;
        }
        known.room = known.room.saturating_sub(runs);
        known.busy += 1;
        Turn::Compute
    }

    /// Notes that a design is done, with its numbers if it was not stopped.
    pub fn done(&self, place: &[f64], slopes: bool, found: Option<Computed>, stop: &Stop) {
        let mut known = self.lock();
        if let Some(found) = found {
            known.designs.insert(Self::key(place, slopes), Arc::new(found));
        }
        known.busy -= 1;
        if known.paused && known.busy == 0 {
            stop.stop();
        }
    }

    pub fn report(&self, progress: &SearchProgress) {
        let mut known = self.lock();
        if progress.runs >= known.progress.runs {
            known.progress = progress.clone();
        }
    }
}

/// What a step of a search leads to.
#[derive(Debug, Clone)]
pub enum SearchStep {
    /// The search is not at its end. This is how far it is.
    Paused(SearchProgress),
    /// The answer.
    Done(Box<Optimum>),
}

/// A search that is computed in steps, each of which does only some runs. The
/// answer is the same as that of [`optimise`](super::optimise).
///
/// All steps must be given the same question and options.
#[derive(Default)]
pub struct SearchSteps {
    memory: Memory,
}

impl SearchSteps {
    /// Goes on for about `runs` runs, and for one design at least. The runs of a
    /// design with several cases, and those at the same time on other threads, are
    /// all done.
    ///
    /// Each step looks through what is known, which takes some microseconds for each
    /// run so far. The steps should therefore become longer in a long search.
    /// `options.progress` is not called, and `options.stop` is looked at only
    /// between steps.
    ///
    /// # Errors
    ///
    /// Fails like [`optimise`](super::optimise).
    pub fn advance(
        &mut self,
        workshop: &dyn Workshop,
        problem: &DesignProblem,
        options: &OptimiseOptions,
        runs: usize,
    ) -> Outcome<SearchStep> {
        if options.stop.is_stopped() {
            self.finish();
        }
        {
            let mut known = self.memory.lock();
            known.room = runs.max(1);
            known.paused = false;
        }
        let options = OptimiseOptions { stop: Stop::default(), progress: None, ..options.clone() };
        let models = Models::new(workshop, problem, &options)?.remembering(&self.memory);
        let found = solve(&models, &options);
        let known = self.memory.lock();
        // Whatever a search makes of a pause is no answer.
        if known.paused {
            return Ok(SearchStep::Paused(known.progress.clone()));
        }
        found.map(|own| SearchStep::Done(Box::new(own)))
    }

    /// Ends the search early: the next step returns the best design so far, as after
    /// [`Stop::stop`].
    pub fn finish(&mut self) {
        self.memory.lock().ending = true;
    }
}
