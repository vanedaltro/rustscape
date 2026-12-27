//! Runs the equations of a model as native code, or on several threads.

use std::sync::Arc;

use rustscape_compile::native::{Acceleration, Accelerator};

use super::Simulator;
use crate::crew::Crew;
use crate::plan::{Factors, Plan};

/// More threads than any network can use.
const MOST_THREADS: usize = 64;

/// The accelerator and the threads of a run, and what the first did.
#[derive(Debug, Default)]
pub(super) struct Boost {
    accelerator: Option<Arc<dyn Accelerator>>,
    account: Acceleration,
    crew: Option<Arc<Crew>>,
}

impl Boost {
    /// Translates the expressions of a plan, if there is an accelerator.
    pub fn plan(&mut self, plan: &mut Plan, factors: &mut Factors) {
        if let Some(accelerator) = &self.accelerator {
            plan.accelerate(&**accelerator, &mut self.account);
            if let Some(projection) = &mut factors.projection {
                projection.accelerate(&**accelerator, &mut self.account);
            }
        }
        if let Some(crew) = &self.crew {
            plan.share(crew);
            factors.share(crew);
        }
    }
}

impl Simulator {
    /// Runs the model as native code from now on.
    ///
    /// The equations, their derivatives, replaced unknowns, conditions, delays,
    /// constraints and the signals that cause events are translated, for each
    /// combination of switches when it first occurs. That takes a few
    /// milliseconds for a small model and pays off in long runs. The search for a
    /// start, jumps and sensitivities still use bytecode.
    ///
    /// What the accelerator cannot translate runs as bytecode, and
    /// [`warnings`](Self::warnings) contains a note that says why. Results agree
    /// within the tolerances of the solver.
    pub fn set_accelerator(&mut self, accelerator: Arc<dyn Accelerator>) {
        // What was said about another accelerator is no longer true.
        let old = std::mem::take(&mut self.boost.account.notes);
        self.warnings.retain(|note| !old.contains(note));
        let mut account = Acceleration::default();
        self.signals.tape.accelerate(&*accelerator, &mut account);
        self.monitor.accelerate(&*accelerator, &mut account);
        self.boost =
            Boost { accelerator: Some(accelerator), account, crew: self.boost.crew.take() };
        for (plan, factors) in &mut self.plans {
            // Nothing else holds a plan while no method runs.
            if let Some(plan) = Arc::get_mut(plan) {
                self.boost.plan(plan, factors);
            }
        }
        self.warn_of_bytecode();
    }

    /// How much of the run uses native code so far, and what the translation took.
    #[must_use]
    pub fn acceleration(&self) -> &Acceleration {
        &self.boost.account
    }

    /// Uses up to so many threads for the equations and their slopes from
    /// now on, or one for each processor if it is zero.
    ///
    /// The results are the same to the last bit for every number. Threads only
    /// help with networks of hundreds of parts, so that smaller lists of
    /// expressions stay on the thread of the caller, and so does everything on
    /// targets that have no others. Threads wait without using a processor while
    /// there is nothing to do, and end with the simulator.
    pub fn set_threads(&mut self, threads: usize) {
        let wanted = match threads {
            0 => std::thread::available_parallelism().map_or(1, usize::from),
            wanted => wanted,
        };
        let crew = Arc::new(Crew::new(wanted.min(MOST_THREADS)));
        self.signals.tape.share(&crew);
        self.monitor.share(&crew);
        for (plan, factors) in &mut self.plans {
            // Nothing else holds a plan while no method runs.
            if let Some(plan) = Arc::get_mut(plan) {
                plan.share(&crew);
            }
            factors.share(&crew);
        }
        self.boost.crew = Some(crew);
    }

    /// How many threads compute large models.
    #[must_use]
    pub fn threads(&self) -> usize {
        self.boost.crew.as_ref().map_or(1, |crew| crew.threads())
    }

    /// Notes among the warnings why something runs as bytecode.
    pub(super) fn warn_of_bytecode(&mut self) {
        for note in self.boost.account.notes.clone() {
            self.warn(note);
        }
    }
}
