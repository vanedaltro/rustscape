//! Many runs of one model with different values, in parallel.

use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use rustscape_ir::{Diagnostic, HostError};
use rustscape_solve::{Cancel, Simulator, interruptible, is_interrupted, is_interruptible};

use crate::design::Design;
use crate::experiment::set;
use crate::{Experiment, Outcome, error};

/// Stops a study from another thread or from its progress report.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Running>);

#[derive(Debug, Default)]
struct Running {
    stopped: AtomicBool,
    /// Stops the runs that are being computed, by the number of the thread.
    runs: Mutex<Vec<(usize, Cancel)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Stop {
    /// Asks the study to stop. Runs that are being computed end after their
    /// current step, also those of analyses within a sample, and no others are
    /// begun.
    pub fn stop(&self) {
        self.0.stopped.store(true, Ordering::SeqCst);
        lock(&self.0.runs).iter().for_each(|(_, run)| run.cancel());
    }

    /// Whether the study was asked to stop.
    #[must_use]
    pub fn is_stopped(&self) -> bool {
        self.0.stopped.load(Ordering::SeqCst)
    }

    /// Does work with a run that [`stop`](Self::stop) also ends. `thread` tells
    /// the runs of a study apart that are computed at the same time.
    pub fn during<T>(&self, thread: usize, run: Cancel, work: impl FnOnce() -> T) -> T {
        self.enter(thread, run);
        let result = work();
        self.leave(thread);
        result
    }

    pub(crate) fn enter(&self, thread: usize, run: Cancel) {
        let mut runs = lock(&self.0.runs);
        if self.is_stopped() {
            run.cancel();
        }
        runs.push((thread, run));
    }

    pub(crate) fn leave(&self, thread: usize) {
        lock(&self.0.runs).retain(|(own, _)| *own != thread);
    }
}

/// Is told how many samples are finished, and how many there are.
pub type Progress = Arc<dyn Fn(usize, usize) + Send + Sync>;

/// The most threads of one study. Systems refuse to start very many.
pub const MOST_THREADS: usize = 256;

/// How a study is computed. None of this changes its results.
#[derive(Clone, Default)]
pub struct SweepOptions {
    /// Number of threads, or zero for one on each processor. No more than
    /// [`MOST_THREADS`] are used.
    pub threads: usize,
    /// Called after each sample, by one thread at a time.
    pub progress: Option<Progress>,
    /// Stops the study early.
    pub stop: Stop,
}

/// How a sample ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Completion<T> {
    /// It was computed.
    Done(T),
    /// It failed, for these reasons. The others go on.
    Failed(Vec<Diagnostic>),
    /// The study was stopped before the sample was finished.
    Cancelled,
}

/// One sample of a study.
#[derive(Debug, Clone, PartialEq)]
pub struct Sample<T> {
    /// Its number in the design.
    pub index: usize,
    /// The names and values that belong to it, in SI units.
    pub values: Vec<(String, f64)>,
    /// How it ended.
    pub result: Completion<T>,
}

impl<T> Sample<T> {
    /// The result, if the sample was computed.
    #[must_use]
    pub fn done(&self) -> Option<&T> {
        match &self.result {
            Completion::Done(result) => Some(result),
            _ => None,
        }
    }
}

/// Writes the number of the sample, its values and why it failed if it did.
impl<T> fmt::Display for Sample<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sample {}", self.index)?;
        for (k, (name, value)) in self.values.iter().enumerate() {
            write!(f, "{} {name} = {value}", if k == 0 { " with" } else { "," })?;
        }
        match &self.result {
            Completion::Done(_) => Ok(()),
            Completion::Cancelled => write!(f, " was cancelled"),
            Completion::Failed(reasons) => {
                write!(f, " failed")?;
                reasons.iter().try_for_each(|reason| write!(f, "\n{reason}"))
            }
        }
    }
}

/// Runs an experiment to its end for each sample of a design, and measures
/// something in each run.
///
/// All runs share the compiled model. The results are in the order of the
/// design and the same for any number of threads. A sample that fails is
/// reported together with its values and does not stop the others.
///
/// # Errors
///
/// Fails before anything is computed if the experiment or the design is not
/// valid.
pub fn sweep<T: Send>(
    experiment: &Experiment,
    design: &Design,
    options: &SweepOptions,
    measure: impl Fn(&Simulator) -> T + Sync,
) -> Outcome<Vec<Sample<T>>> {
    experiment.check_stop()?;
    sweep_with(experiment, design, options, |run| {
        run.start(&experiment.start)?;
        run.advance(experiment.stop)?;
        Ok(measure(run))
    })
}

/// Like [`sweep`], but leaves it to `compute` what to do with the run of each
/// sample, which has the values of the sample and has not started yet. This is
/// the way to study operating points or linear models.
///
/// # Errors
///
/// Fails before anything is computed if the experiment or the design is not
/// valid.
pub fn sweep_with<T: Send>(
    experiment: &Experiment,
    design: &Design,
    options: &SweepOptions,
    compute: impl Fn(&mut Simulator) -> Outcome<T> + Sync,
) -> Outcome<Vec<Sample<T>>> {
    sweep_owned(experiment, design, options, |mut run| compute(&mut run))
}

/// Like [`sweep_with`], but gives the run of each sample away, so that it can
/// be part of the result.
///
/// # Errors
///
/// Fails before anything is computed if the experiment or the design is not
/// valid.
pub fn sweep_owned<T: Send>(
    experiment: &Experiment,
    design: &Design,
    options: &SweepOptions,
    compute: impl Fn(Simulator) -> Outcome<T> + Sync,
) -> Outcome<Vec<Sample<T>>> {
    design.check(&experiment.model)?;
    experiment.simulator()?;
    let mut samples = in_parallel(design.len(), options, |index, thread| {
        let values = design.sample(index)?;
        let values: Vec<(String, f64)> = design.names().iter().cloned().zip(values).collect();
        let result = if options.stop.is_stopped() {
            Completion::Cancelled
        } else {
            attempt(experiment, &values, options, thread, &compute)
        };
        Some(Sample { index, values, result })
    });
    samples.sort_by_key(|sample| sample.index);
    Ok(samples)
}

/// Calls a function for each number below `count` on several threads, with the
/// number of the thread, and returns the results in no certain order. A thread
/// takes the next number when it is done with one, and stops at `None`.
///
/// The threads tell `options.progress` when a number is done, and note in
/// `options.stop` if the program is interrupted; it is up to the function to
/// return quickly then.
pub fn in_parallel<T: Send>(
    count: usize,
    options: &SweepOptions,
    compute: impl Fn(usize, usize) -> Option<T> + Sync,
) -> Vec<T> {
    let available = || thread::available_parallelism().map_or(1, usize::from);
    let threads = if options.threads == 0 { available() } else { options.threads };
    let threads = threads.clamp(1, count.clamp(1, MOST_THREADS));
    let (next, finished) = (AtomicUsize::new(0), Mutex::new(0));
    let work = |thread: usize| {
        let mut own = Vec::new();
        loop {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(result) = (index < count).then(|| compute(index, thread)).flatten() else {
                return own;
            };
            own.push(result);
            if is_interrupted() {
                options.stop.stop();
            }
            let mut finished = lock(&finished);
            *finished += 1;
            if let Some(progress) = &options.progress {
                progress(*finished, count);
            }
        }
    };
    // A sample can make other runs than the one that `stop` knows.
    let work = |thread: usize| {
        let stop = options.stop.clone();
        let check = move || {
            let refusal = stop.is_stopped().then(|| HostError::new("the study was stopped", ()));
            refusal.map_or(Ok(()), Err)
        };
        interruptible(check, || work(thread))
    };
    let mut samples = Vec::with_capacity(count);
    thread::scope(|scope| {
        let work = &work;
        let others: Vec<_> = (1..threads).map(|k| scope.spawn(move || work(k))).collect();
        samples.extend(work(0));
        // Only this thread can be interrupted, so it must not simply wait.
        while is_interruptible() && others.iter().any(|other| !other.is_finished()) {
            if is_interrupted() {
                options.stop.stop();
            }
            thread::sleep(Duration::from_millis(1));
        }
        for other in others {
            match other.join() {
                Ok(own) => samples.extend(own),
                // Only the progress report of the caller can panic.
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
    });
    samples
}

/// Computes one sample.
fn attempt<T>(
    experiment: &Experiment,
    values: &[(String, f64)],
    options: &SweepOptions,
    thread: usize,
    compute: &(impl Fn(Simulator) -> Outcome<T> + Sync),
) -> Completion<T> {
    let run = || {
        let mut run = experiment.simulator()?;
        for (name, value) in values {
            set(&mut run, name, *value).map_err(|error| vec![error])?;
        }
        options.stop.enter(thread, run.canceller());
        compute(run)
    };
    let result = catch_unwind(AssertUnwindSafe(run));
    options.stop.leave(thread);
    match result {
        // It may have ended early.
        _ if options.stop.is_stopped() => Completion::Cancelled,
        Ok(Ok(result)) => Completion::Done(result),
        Ok(Err(reasons)) => Completion::Failed(reasons),
        Err(_) => Completion::Failed(vec![error("a function of the program panicked")]),
    }
}
