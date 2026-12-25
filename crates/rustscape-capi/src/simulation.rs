//! Simulations.
//!
//! Only one thread can use a simulation at a time; a second one is refused with
//! `RUSTSCAPE_STATUS_INVALID_ARGUMENT`. It can move from thread to thread.
//!
//! Values are in the unit that is named, or in SI units if it is null.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard, TryLockError};

use rustscape::analysis::Stop;
use rustscape::session::{Outcome, Simulation, Snapshot, ViewOptions};
use rustscape::solver::{Cancel, Progress};

use crate::callback::{
    self, equation_function, rustscape_equation_function, rustscape_input_function,
    rustscape_release_function,
};
use crate::foreign::{Give, In, Made, Out, RecordIn, Text, Texts, Use};
use crate::message::{Messages, rustscape_messages};
use crate::object::{Opaque, broken};
use crate::report::{Accounts, Work, rustscape_energy, rustscape_summary};
use crate::results::{Recorded, rustscape_results};
use crate::status::{call, invalid, rustscape_status};

/// One run, which can pause, change its inputs, go back and be analysed.
pub struct rustscape_simulation {
    _private: [u8; 0],
}

/// A simulation that only one can use at a time.
#[derive(Debug)]
pub struct Run(Mutex<Simulation>);

impl Run {
    pub fn new(simulation: Simulation) -> Self {
        Self(Mutex::new(simulation))
    }

    /// Never waits: a function of the program that uses the simulation that
    /// calls it would wait forever.
    pub fn lock(&self) -> Outcome<MutexGuard<'_, Simulation>> {
        self.0.try_lock().map_err(|problem| match problem {
            TryLockError::Poisoned(_) => broken(rustscape_simulation::NAME),
            TryLockError::WouldBlock => {
                invalid("this simulation is in use by another thread, or by the caller itself")
            }
        })
    }
}

/// A simulation that a function of the program gets for a while.
pub struct Lent(Use<rustscape_simulation>);

impl Lent {
    pub fn new(run: Run) -> Self {
        Self(Use::lend(run))
    }

    pub fn handle(&self) -> Use<rustscape_simulation> {
        self.0
    }

    /// The time that it has reached, or zero if the program has released it.
    pub fn time(&self) -> f64 {
        with_simulation(self.0, |run| Ok(run.time())).unwrap_or(0.0)
    }
}

impl Drop for Lent {
    fn drop(&mut self) {
        // The program may have released it, although it should not.
        let _ = self.0.take_back();
    }
}

/// Runs a function with a simulation, which only one can use at a time.
pub fn with_simulation<R>(
    handle: In<rustscape_simulation>,
    body: impl FnOnce(&mut Simulation) -> Outcome<R>,
) -> Outcome<R> {
    let run = handle.get()?;
    let mut run = run.lock()?;
    body(&mut run)
}

impl Opaque for rustscape_simulation {
    type Value = Run;
    const NAME: &'static str = "simulation";
}

/// Sets an input or an adjustable parameter from the present time on.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_set(
    simulation: Use<rustscape_simulation>,
    name: Text,
    value: f64,
    unit: Text,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        with_simulation(simulation, |run| run.set(name, value, unit))
    })
}

/// Lets an input grow at a constant rate for each second, beginning with a value
/// at the present time.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_set_ramp(
    simulation: Use<rustscape_simulation>,
    name: Text,
    value: f64,
    rate: f64,
    unit: Text,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        with_simulation(simulation, |run| run.set_ramp(name, value, rate, unit))
    })
}

/// Lets a function of the program supply an input, until the input is set again.
///
/// The simulation, its snapshots and its copies for analyses keep the function.
/// `release` is called when the last of them is gone, or before this function
/// returns if it fails. The only exception is a struct that cannot be read,
/// because it is null or has a wrong size.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_set_input_function(
    simulation: Use<rustscape_simulation>,
    name: Text,
    function: RecordIn<rustscape_input_function>,
) -> rustscape_status {
    call(|| {
        let function = callback::input_function(function)?;
        let name = name.get("name")?;
        with_simulation(simulation, |run| run.set_input_function(name, function))
    })
}

/// Supplies a function that the equations of the model call.
///
/// `user` is passed to it. `release` can be null; it is called with `user` once,
/// when nothing needs the function any more, or before this function returns if
/// it fails.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_set_function(
    simulation: Use<rustscape_simulation>,
    name: Text,
    function: rustscape_equation_function,
    user: *mut c_void,
    release: rustscape_release_function,
) -> rustscape_status {
    call(|| {
        let function = equation_function(function, user, release)?;
        let name = name.get("name")?;
        with_simulation(simulation, |run| run.set_function(name, function))
    })
}

/// Whether a run went as far as it should.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_progress {
    /// It reached the time.
    Reached = 0,
    /// It was cancelled before. It can go on.
    Cancelled = 1,
    /// The model paused it, as `$stop` in Verilog-A does. It can go on.
    Paused = 2,
    /// The model ended it, as `$finish` in Verilog-A does. It goes no further.
    Finished = 3,
}

/// Runs something and tells how far it went.
fn advance(
    simulation: In<rustscape_simulation>,
    progress: &Out<i32>,
    body: impl FnOnce(&mut Simulation) -> Outcome<Progress>,
) -> rustscape_status {
    call(|| {
        progress.offer(ending(with_simulation(simulation, body)?));
        Ok(())
    })
}

/// One of `rustscape_progress`.
pub fn ending(progress: Progress) -> i32 {
    let ended = match progress {
        Progress::Reached => rustscape_progress::Reached,
        Progress::Cancelled => rustscape_progress::Cancelled,
        Progress::Paused => rustscape_progress::Paused,
        Progress::Finished => rustscape_progress::Finished,
    };
    ended as i32
}

/// Finds the values that the run starts from. Advancing does this too if it was
/// not done before.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_start(
    simulation: Use<rustscape_simulation>,
) -> rustscape_status {
    call(|| with_simulation(simulation, Simulation::start))
}

/// Advances to a time in seconds.
///
/// `progress` gets one of `rustscape_progress`. It can be null if nothing
/// cancels the run. If this fails, the simulation stays at the last good step,
/// its results can be read, and it can go on once the cause is gone.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_advance_to(
    simulation: Use<rustscape_simulation>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(simulation, &progress, |run| run.advance_to(time))
}

/// Advances by a time in seconds, like `rustscape_simulation_advance_to`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_advance_by(
    simulation: Use<rustscape_simulation>,
    time: f64,
    progress: Out<i32>,
) -> rustscape_status {
    advance(simulation, &progress, |run| run.advance_by(time))
}

/// Advances to the `stop` time of the options, like
/// `rustscape_simulation_advance_to`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_run(
    simulation: Use<rustscape_simulation>,
    progress: Out<i32>,
) -> rustscape_status {
    advance(simulation, &progress, Simulation::run)
}

/// Lets everything happen that the model does at the end, such as
/// `@(final_step)` in Verilog-A. The run is over then and advances no further.
/// Models without such events need no end. Fails if the run has not started.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_finish(
    simulation: Use<rustscape_simulation>,
) -> rustscape_status {
    call(|| with_simulation(simulation, Simulation::finish))
}

/// Gives the present time in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_time(
    simulation: In<rustscape_simulation>,
    time: Out<f64>,
) -> rustscape_status {
    call(|| time.put(with_simulation(simulation, |run| Ok(run.time()))?, "time"))
}

/// Gives 1 if the start of the run has been computed, otherwise 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_is_started(
    simulation: In<rustscape_simulation>,
    started: Out<i32>,
) -> rustscape_status {
    call(|| {
        let own = with_simulation(simulation, |run| Ok(run.is_started()))?;
        started.put(i32::from(own), "started")
    })
}

/// Gives the present value of a variable, input or adjustable parameter. Before
/// the start, only inputs and parameters have values.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_value(
    simulation: In<rustscape_simulation>,
    name: Text,
    unit: Text,
    value: Out<f64>,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        value.put(with_simulation(simulation, |run| run.value(name, unit))?, "value")
    })
}

/// The state of a simulation at one moment.
pub struct rustscape_snapshot {
    _private: [u8; 0],
}

impl Opaque for rustscape_snapshot {
    type Value = Snapshot;
    const NAME: &'static str = "snapshot";
}

/// Saves the present state. This is cheap; results are not copied.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_snapshot(
    simulation: In<rustscape_simulation>,
    snapshot: Made<rustscape_snapshot>,
) -> rustscape_status {
    call(|| {
        snapshot.clear("snapshot")?;
        snapshot.put(with_simulation(simulation, |run| Ok(run.snapshot()))?);
        Ok(())
    })
}

/// Returns to a saved state, any number of times. The snapshot can be one of
/// another simulation of the same compiled model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_restore(
    simulation: Use<rustscape_simulation>,
    snapshot: In<rustscape_snapshot>,
) -> rustscape_status {
    call(|| {
        let snapshot = snapshot.get()?;
        with_simulation(simulation, |run| run.restore(&snapshot))
    })
}

/// Releases a snapshot.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_snapshot_release(
    snapshot: Give<rustscape_snapshot>,
) -> rustscape_status {
    call(|| snapshot.release())
}

/// Stops a run or a study from any thread, also from a function that it calls.
pub struct rustscape_canceller {
    _private: [u8; 0],
}

/// What a canceller stops.
#[derive(Debug)]
pub enum Canceller {
    Run(Cancel),
    Study(Stop),
}

impl Opaque for rustscape_canceller {
    type Value = Canceller;
    const NAME: &'static str = "canceller";
}

/// Makes a canceller for the runs of a simulation. Make it before the run
/// begins.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_canceller(
    simulation: In<rustscape_simulation>,
    canceller: Made<rustscape_canceller>,
) -> rustscape_status {
    call(|| {
        canceller.clear("canceller")?;
        canceller.put(Canceller::Run(with_simulation(simulation, |run| Ok(run.canceller()))?));
        Ok(())
    })
}

/// Makes a canceller for the options of a study.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_canceller_new(
    canceller: Made<rustscape_canceller>,
) -> rustscape_status {
    call(|| {
        canceller.clear("canceller")?;
        canceller.put(Canceller::Study(Stop::default()));
        Ok(())
    })
}

/// Asks a run to end after its present step, or a study to end soon. If the
/// simulation is not running, its next advance stops at once. A study that was
/// cancelled stays so, and the canceller cannot be used for another one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_canceller_cancel(
    canceller: Use<rustscape_canceller>,
) -> rustscape_status {
    call(|| {
        match &*canceller.get()? {
            Canceller::Run(run) => run.cancel(),
            Canceller::Study(study) => study.stop(),
        }
        Ok(())
    })
}

/// Releases a canceller.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_canceller_release(
    canceller: Give<rustscape_canceller>,
) -> rustscape_status {
    call(|| canceller.release())
}

/// Gives the results so far. They never change; a simulation that goes on
/// continues with a list of its own. To do so it copies them, so do not keep
/// them while advancing in many small steps.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_results(
    simulation: In<rustscape_simulation>,
    results: Made<rustscape_results>,
) -> rustscape_status {
    call(|| {
        results.clear("results")?;
        results.put(Recorded::new(with_simulation(simulation, |run| Ok(run.results()))?));
        Ok(())
    })
}

/// Writes a page in HTML that shows the mechanisms of the model in motion. All
/// is in this one file, which works without a network. `plots` are patterns of
/// recorded variables to be plotted beside it, and may be null if `plot_count`
/// is 0. `title` may be null, and is then the name of the model. The positions
/// of all joints must be recorded, as they are by default.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_save_view(
    simulation: In<rustscape_simulation>,
    path: Text,
    plots: Texts,
    plot_count: usize,
    title: Text,
) -> rustscape_status {
    call(|| {
        let path = path.get("path")?;
        let options = view_options(plots, plot_count, title)?;
        with_simulation(simulation, |run| run.save_view(path, &options))
    })
}

/// The options that C gives in pieces.
pub fn view_options(plots: Texts, count: usize, title: Text) -> Outcome<ViewOptions> {
    let mut options = ViewOptions::plotting(&plots.get(count, "plots")?);
    options.title = title.optional("title")?.map(str::to_owned);
    Ok(options)
}

/// Gives the energy accounts so far, for a run with the option `energy`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_energy(
    simulation: In<rustscape_simulation>,
    energy: Made<rustscape_energy>,
) -> rustscape_status {
    call(|| {
        energy.clear("energy")?;
        energy.put(Accounts::new(&with_simulation(simulation, |run| run.energy())?));
        Ok(())
    })
}

/// Gives the steps, iterations, events and elapsed time so far.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_summary(
    simulation: In<rustscape_simulation>,
    summary: Made<rustscape_summary>,
) -> rustscape_status {
    call(|| {
        summary.clear("summary")?;
        summary.put(Work::new(&with_simulation(simulation, |run| Ok(run.summary()))?));
        Ok(())
    })
}

/// Gives problems that did not prevent the run, with those of the model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_warnings(
    simulation: In<rustscape_simulation>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&with_simulation(simulation, |run| Ok(run.warnings()))?));
        Ok(())
    })
}

/// Releases a simulation. Its results and snapshots stay.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_release(
    simulation: Give<rustscape_simulation>,
) -> rustscape_status {
    call(|| simulation.release())
}
