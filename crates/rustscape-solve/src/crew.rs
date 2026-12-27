//! Threads that share the work inside one solution.
//!
//! They only ever get work whose parts do not touch each other, and each part
//! does the same operations in the same order whoever does it. So the number of
//! threads never changes a result.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

type Job = Box<dyn FnOnce() + Send>;

/// Threads that wait for work, beside the one that has the work.
#[derive(Debug, Default)]
pub(crate) struct Crew {
    /// A channel to each of them. Only the end of the crew closes them.
    workers: Vec<(Sender<Job>, JoinHandle<()>)>,
}

impl Crew {
    /// A crew for as many threads in total. Targets that have only one get no
    /// others, and a system that refuses to start some gets fewer.
    pub fn new(threads: usize) -> Self {
        let mut workers = Vec::new();
        let more = if cfg!(target_family = "wasm") { 0 } else { threads.saturating_sub(1) };
        for _ in 0..more {
            let (sender, jobs): (Sender<Job>, Receiver<Job>) = channel();
            let work = move || jobs.into_iter().for_each(|job| job());
            let thread = std::thread::Builder::new().name("equations".to_owned()).spawn(work);
            let Ok(thread) = thread else { break };
            workers.push((sender, thread));
        }
        Self { workers }
    }

    /// The number of threads with the one that asks.
    pub fn threads(&self) -> usize {
        self.workers.len() + 1
    }

    /// Does `own` on this thread and the others on those of the crew, and returns
    /// what they give, in their order.
    ///
    /// # Panics
    ///
    /// Panics if one of them does.
    pub fn share<R: Send + 'static, O>(
        &self,
        jobs: impl IntoIterator<Item = impl FnOnce() -> R + Send + 'static>,
        own: impl FnOnce() -> O,
    ) -> (O, Vec<R>) {
        let mut results = Vec::new();
        for (index, job) in jobs.into_iter().enumerate() {
            let (sender, result) = channel();
            let work = move || {
                // Nobody listens if the other work has failed.
                let _ = sender.send(catch_unwind(AssertUnwindSafe(job)));
            };
            let (worker, _) = &self.workers[index % self.workers.len()];
            worker.send(Box::new(work)).expect("workers wait as long as the crew exists");
            results.push(result);
        }
        let own = own();
        let wait = |result: Receiver<std::thread::Result<R>>| match result.recv() {
            Ok(Ok(result)) => result,
            Ok(Err(panic)) => resume_unwind(panic),
            Err(_) => unreachable!("a worker always answers"),
        };
        (own, results.into_iter().map(wait).collect())
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        for (sender, thread) in self.workers.drain(..) {
            drop(sender);
            // Its panics were passed on already.
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_come_in_the_order_of_the_work() {
        let crew = Crew::new(3);
        let (own, others) = crew.share((0..7).map(|k| move || k * k), || "own");
        assert_eq!((own, others), ("own", vec![0, 1, 4, 9, 16, 25, 36]));
    }

    #[test]
    fn a_panic_of_a_worker_reaches_the_owner_and_the_crew_goes_on() {
        let crew = Crew::new(2);
        let failing = || crew.share([|| -> i32 { panic!("lost") }], || ());
        assert!(catch_unwind(AssertUnwindSafe(failing)).is_err());
        assert_eq!(crew.share([|| 4], || ()).1, [4]);
    }
}
