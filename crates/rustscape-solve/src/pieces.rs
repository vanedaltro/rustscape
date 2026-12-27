//! Runs a model in pieces that only meet at delays.
//!
//! Each piece has its own steps. What it gets from another one is late by the time
//! of a delay, so that all pieces can go on for that time without knowing what the
//! others do meanwhile. Then they exchange the past of these signals. It is kept in
//! the form in which one simulator with the whole model would keep it, and a jump
//! arrives in another piece as an event at its own time.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};

use rustscape_ir::{Diagnostic, Passage};

use crate::simulator::{Outcome, Progress, Simulator};

/// A delay by its piece and its number there.
type Place = (usize, usize);

/// Simulators that run together.
pub struct Pieces {
    runs: Vec<Simulator>,
    /// Which past each delay gets, as sender and receiver.
    links: Vec<(Place, Place)>,
    window: f64,
    time: f64,
}

impl Pieces {
    /// Puts the simulators of the pieces of a [`Division`](rustscape_ir::Division)
    /// together, in the same order. None may have started.
    ///
    /// # Errors
    ///
    /// Fails if a delay between them is missing.
    pub fn new(mut runs: Vec<Simulator>, passages: &[Passage]) -> Outcome<Self> {
        let place = |(piece, name): &(usize, String)| {
            let delay = runs.get(*piece).and_then(|run| run.delay_named(name));
            delay.map(|delay| (*piece, delay)).ok_or_else(|| {
                vec![Diagnostic::error("cannot-split", format!("there is no delay `{name}`"))]
            })
        };
        let mut links = Vec::new();
        for passage in passages {
            links.push((place(&passage.from)?, place(&passage.to)?));
        }
        for ((from, sent), (to, received)) in &links {
            runs[*from].send_past(*sent);
            runs[*to].expect_past(*received);
        }
        Ok(Self { runs, links, window: f64::INFINITY, time: 0.0 })
    }

    /// The simulators.
    #[must_use]
    pub fn runs(&self) -> &[Simulator] {
        &self.runs
    }

    /// The simulators, to set inputs or parameters. Advancing one alone would
    /// separate it from the others.
    pub fn runs_mut(&mut self) -> &mut [Simulator] {
        &mut self.runs
    }

    /// The time that all have reached.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.time
    }

    /// How long the pieces go on before they exchange values, in seconds. It is known
    /// once they have started.
    #[must_use]
    pub fn window(&self) -> f64 {
        self.window
    }

    /// Finds the values of all pieces at the start.
    ///
    /// # Errors
    ///
    /// Fails if a piece cannot start.
    pub fn start(&mut self, start: &crate::Start) -> Outcome<()> {
        for run in &mut self.runs {
            run.start(start)?;
        }
        self.time = self.runs.first().map_or(0.0, Simulator::time);
        for (_, (piece, delay)) in &self.links {
            self.window = self.window.min(self.runs[*piece].delay_length(*delay));
        }
        exchange(&mut self.runs.iter_mut().collect::<Vec<_>>(), &self.links)
    }

    /// Advances all pieces to a time after the start, on up to so many threads.
    /// `advance` advances one of them to a time and may use what belongs to it in
    /// `own`; `look` sees all of them after each exchange. The number of threads has no
    /// influence on the results.
    ///
    /// # Errors
    ///
    /// Fails if one piece does. The others may then have gone on for a moment.
    ///
    /// # Panics
    ///
    /// Panics if there is not one item of `own` for each piece.
    pub fn advance_with<T: Send>(
        &mut self,
        to: f64,
        threads: usize,
        own: &mut [T],
        advance: impl Fn(&mut Simulator, &mut T, f64) -> Outcome<Progress> + Sync,
        mut look: impl FnMut(&[&mut Simulator]),
    ) -> Outcome<Progress> {
        assert_eq!(own.len(), self.runs.len(), "something for each piece");
        let Self { runs, links, window, time } = self;
        let cells: Vec<Cell<T>> = runs.iter_mut().zip(own).map(Mutex::new).collect();
        let next = AtomicUsize::new(0);
        // Advances pieces that nobody else has taken yet, up to the first with an error.
        // All before it have been taken, so that the first error of all is always found.
        let work = |end: f64| {
            let mut progress = Progress::Reached;
            loop {
                let number = next.fetch_add(1, Ordering::Relaxed);
                let Some(cell) = cells.get(number) else { return Ok(progress) };
                let (run, own) = &mut *lock(cell);
                match advance(run, own, end).map_err(|errors| (number, errors))? {
                    Progress::Reached => {}
                    other => progress = other,
                }
            }
        };
        let threads = if cfg!(target_family = "wasm") { 1 } else { threads.min(cells.len()) };
        std::thread::scope(|scope| {
            // Threads that stay for the whole time, since the time between two exchanges
            // can be shorter than the start of a thread takes.
            let mut helpers = Vec::new();
            for _ in 1..threads {
                let (order, orders) = mpsc::channel::<f64>();
                let (report, reports) = mpsc::channel();
                let help = || {
                    let (orders, report) = (orders, report);
                    while let Ok(end) = orders.recv() {
                        if report.send(work(end)).is_err() {
                            break;
                        }
                    }
                };
                // A system without more threads leaves the work to this one.
                if std::thread::Builder::new().spawn_scoped(scope, help).is_ok() {
                    helpers.push((order, reports));
                }
            }
            while *time < to {
                let left = to - *time;
                // Not a tiny rest because of rounding.
                let end = if left <= *window * (1.0 + 1e-9) { to } else { *time + *window };
                next.store(0, Ordering::Relaxed);
                let busy = helpers.iter().filter(|(order, _)| order.send(end).is_ok());
                let busy: Vec<_> = busy.collect();
                let mut results = vec![work(end)];
                // Nothing comes from a thread that panicked; the scope passes that on.
                results.extend(busy.iter().filter_map(|(_, reports)| reports.recv().ok()));
                if results.len() <= busy.len() {
                    return Ok(Progress::Cancelled);
                }
                let (good, bad): (Vec<_>, Vec<_>) = results.into_iter().partition(Result::is_ok);
                let bad = bad.into_iter().filter_map(Result::err);
                if let Some((_, errors)) = bad.min_by_key(|(number, _)| *number) {
                    return Err(errors);
                }
                let progress = good.into_iter().flatten().find(|own| *own != Progress::Reached);
                if let Some(progress) = progress {
                    return Ok(progress);
                }
                *time = end;
                let mut pieces: Vec<_> = cells.iter().map(lock).collect();
                let mut runs: Vec<&mut Simulator> =
                    pieces.iter_mut().map(|piece| &mut *piece.0).collect();
                exchange(&mut runs, links)?;
                look(&runs);
            }
            Ok(Progress::Reached)
        })
    }
}

/// A piece and what belongs to it, for one thread at a time.
type Cell<'a, T> = Mutex<(&'a mut Simulator, &'a mut T)>;

fn lock<'a, 'b, T>(cell: &'a Cell<'b, T>) -> MutexGuard<'a, (&'b mut Simulator, &'b mut T)> {
    cell.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Hands over the past of all signals between pieces.
fn exchange(runs: &mut [&mut Simulator], links: &[(Place, Place)]) -> Outcome<()> {
    for ((from, sent), (to, received)) in links {
        let past = runs[*from].past(*sent);
        runs[*to].receive_past(*received, past);
    }
    runs.iter_mut().try_for_each(|run| run.follow_past())
}
