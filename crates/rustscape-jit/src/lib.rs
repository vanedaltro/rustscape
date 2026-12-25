//! Native code at run time for rustscape models.
//!
//! The solvers evaluate the equations of a model and their derivatives with
//! bytecode. A [`Jit`] translates the same programs into machine code with
//! Cranelift. It is an option of a run, and the model stays the same:
//!
//! ```
//! use std::sync::Arc;
//!
//! use rustscape_compile::{Options, compile};
//! use rustscape_jit::Jit;
//! use rustscape_lang::model::Project;
//! use rustscape_realtime::{Initial, Stepper, prepare};
//! use rustscape_solve::{Settings, Simulator};
//!
//! let text = "
//! component decay
//!   variables
//!     x = {value = 1, priority = priority.high};
//!   end
//!   equations
//!     {1, 's'}*der(x) == -x^3;
//!   end
//! end";
//! let model = Project::new().source("decay.scape", text).model("decay", &[])?;
//! let model = Arc::new(compile(&model, &Options::default())?);
//!
//! // With variable steps.
//! let mut run = Simulator::new(Arc::clone(&model), Settings::default())?;
//! run.set_accelerator(Arc::new(Jit::new()));
//! run.advance(1.0)?;
//! assert!((run.value("x").unwrap() - 1.0 / 3.0_f64.sqrt()).abs() < 1e-5);
//! println!("{:?}", run.acceleration().cost);
//!
//! // With steps of a fixed cost.
//! let plan = prepare(&model, &rustscape_realtime::Settings::new(1e-3), &Initial::default())?;
//! let mut run = Stepper::new(Arc::new(plan));
//! let account = run.accelerate(&Jit::new());
//! println!("{} programs are native, {} are not", account.programs, account.refused);
//! run.step();
//! # Ok::<(), Vec<rustscape_ir::Diagnostic>>(())
//! ```
//!
//! # Accuracy
//!
//! Every operation gives the same bits as bytecode, except for powers with the
//! constant exponents -1, 0.5, 1, 2, 3 and 4. They are computed with
//! multiplications, a division or a square root, and differ by at most 4 units in
//! the last place. Exponential, trigonometric and all other functions are the very
//! ones that the bytecode calls, and lookups in tables do the same operations in
//! the same order. What is not a number stays so, but which of the many such values
//! it is can differ.
//!
//! These differences change the steps of the solver only by rounding, so that
//! results agree within its tolerances.
//!
//! # Speed
//!
//! `cargo bench -p rustscape-jit` measures how long the equations and their
//! derivatives take, in time of the processor. On an Apple M2 that was busy with
//! other work, December 2026, medians of three runs:
//!
//! | Model | Operations | Times faster |
//! |---|---|---|
//! | Rod that radiates, 60 parts | 1079 | 16 to 23 |
//! | 20 controlled motors | 820 | 14 to 21 |
//! | Train of 30 wagons with friction | 1307 | 14 |
//! | Ladder of 40 diodes | 1041 | 7 to 12 |
//! | 20 magnets with tables | 960 | 6 to 10 |
//! | 44 examples of the library with 50 or more operations | 66 to 12398 | 5.5 to 25, mean 11 |
//! | 16 examples with 10 to 49 operations | 11 to 47 | 2.4 to 13, mean 6.2 |
//! | 19 examples with fewer | 1 to 9 | 1.6 to 4.6, mean 3.2 |
//!
//! The geometric mean of these 79 examples is 7.2. Of the other seven, four have
//! nothing to compute, and three cannot run at a fixed cost, which the benchmark
//! needs. Three things limit it:
//!
//! - An evaluation has a fixed cost of about seven nanoseconds, in which bytecode
//!   does two operations. A model with a few equations gains little.
//! - Exponential, trigonometric and similar functions take the same time in both,
//!   because they are the same functions.
//! - Host functions, scattered points and isolines are evaluated as before.
//!
//! Lookups in tables on a grid are part of the native code. Those at the same
//! point share most of their work.
//!
//! A run also solves linear equations and, with variable steps, chooses their
//! length, which native code does not make faster. Whole runs of the first five
//! with a fixed cost took 23 to 69 percent of the time. Short runs with variable
//! steps, of 4 to 40 ms, gained little or became slower, because of the
//! translation.
//!
//! Translation takes about three microseconds for each operation, and 30 to 200
//! for each lookup in a table with one or two coordinates. Smooth tables with more
//! take longer: about 0.3 ms with three coordinates and 1 ms with four. It happens
//! again for each combination of switches that occurs, and pays off in long runs. A
//! lookup alone has to be evaluated about a thousand to thirty thousand times
//! before its translation has paid off.
//!
//! # Where native code is not possible
//!
//! Then the bytecode runs instead, and a note says why:
//!
//! - `no-native-code`: the processor is not supported, or the system does not let
//!   the program execute new code. A program for macOS with the hardened runtime
//!   needs the entitlement `com.apple.security.cs.allow-jit`.
//! - `native-code-limit`: the code would need more memory than allowed; see
//!   [`Jit::with_limit`].
//! - `no-native-program`: this program cannot be translated.
//!
//! This crate cannot be compiled for WebAssembly, which has no such memory.
//!
//! Memory for code is written first and executed afterwards. No page is ever
//! writable and executable at the same time.

mod emit;
mod functions;
mod grid;
mod memory;
mod program;
mod schedule;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use cranelift_codegen::Context;
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use rustscape_compile::native::{Accelerator, Cost, Listing, Native, Operand, Step};
use rustscape_ir::Diagnostic;

use memory::Code;
use program::{Program, Share, Task};
use schedule::{Schedule, Stage};

/// Memory for native code that a [`Jit`] uses at most, unless told otherwise.
const LIMIT: usize = 256 << 20;

/// Translates programs into native code with Cranelift.
#[derive(Clone)]
pub struct Jit {
    /// The kind of processor, or why it is not supported.
    target: Result<OwnedTargetIsa, String>,
    limit: usize,
    used: Arc<AtomicUsize>,
}

impl Default for Jit {
    fn default() -> Self {
        Self::new()
    }
}

impl std::fmt::Debug for Jit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let target = self.target.as_ref().map(|target| target.triple().to_string());
        f.debug_struct("Jit")
            .field("target", &target)
            .field("limit", &self.limit)
            .field("used", &self.used)
            .finish()
    }
}

fn target() -> Result<OwnedTargetIsa, String> {
    if cfg!(not(target_pointer_width = "64")) || cfg!(target_endian = "big") {
        return Err("only 64-bit little-endian processors are supported".to_owned());
    }
    let mut flags = settings::builder();
    // The compiler of models has already removed what is computed twice, and more
    // optimisation made no program faster. Large frames touch every page of the
    // stack, as Windows requires.
    // The verifier looks for mistakes of this crate, which its tests have to find;
    // it takes about a quarter of the time.
    let options = [
        ("opt_level", "none"),
        ("enable_probestack", "true"),
        ("probestack_strategy", "inline"),
        ("enable_verifier", if cfg!(debug_assertions) { "true" } else { "false" }),
    ];
    for (name, value) in options {
        flags.set(name, value).map_err(|error| error.to_string())?;
    }
    let builder = cranelift_native::builder().map_err(ToOwned::to_owned)?;
    builder.finish(settings::Flags::new(flags)).map_err(|error| error.to_string())
}

/// The note that a program runs as bytecode.
fn off(code: &'static str, reason: &str) -> Diagnostic {
    Diagnostic::note(code, format!("native code is not used: {reason}"))
        .help("the bytecode gives the same results but takes longer")
}

impl Jit {
    /// Prepares translation for the processor of this computer.
    ///
    /// This always succeeds. If the processor is not supported, every translation
    /// fails with a note that says so.
    #[must_use]
    pub fn new() -> Self {
        Self { target: target(), limit: LIMIT, used: Arc::default() }
    }

    /// Sets how many bytes of memory all native code from this translator and its
    /// clones may take up at the same time, 256 MiB unless this is called. Programs
    /// beyond this run as bytecode. If several runs share a translator, which of
    /// them reaches the limit can depend on the order in which they run.
    #[must_use]
    pub fn with_limit(self, bytes: usize) -> Self {
        Self { limit: bytes, ..self }
    }

    /// The memory in bytes that native code takes up now.
    #[must_use]
    pub fn used(&self) -> usize {
        self.used.load(Ordering::Relaxed)
    }

    /// Reserves memory.
    fn share(&self, bytes: usize) -> Option<Share> {
        let used = &self.used;
        let more = |used: usize| used.checked_add(bytes).filter(|sum| *sum <= self.limit);
        used.try_update(Ordering::Relaxed, Ordering::Relaxed, more).ok()?;
        Some(Share { used: Arc::clone(used), bytes })
    }

    fn translate(&self, listing: &Listing) -> Result<Program, Diagnostic> {
        let start = Instant::now();
        let target = self.target.as_ref();
        let target = target.map_err(|reason| off("no-native-code", reason))?;
        let refused = |reason: String| off("no-native-program", &reason);
        let schedule = Schedule::new(listing).map_err(refused)?;
        let (mut functions, mut tasks) = (Vec::new(), Vec::new());
        let mut context = Context::new();
        let mut size = 0;
        for (index, stage) in schedule.stages.iter().enumerate() {
            match stage {
                Stage::Native(steps) => {
                    let work = (listing, &schedule);
                    let made = emit::function(&**target, &mut context, work, steps, index == 0);
                    let made = made.map_err(refused)?;
                    size += made.bytes().len();
                    // No need to go on with what will not be used.
                    if size > self.limit {
                        return Err(self.full());
                    }
                    tasks.push(Task::Native(functions.len()));
                    functions.push(made);
                }
                Stage::Step(k) => {
                    let step = &listing.steps[*k as usize];
                    // What nobody needs is not computed.
                    let mut places = schedule.targets(*k);
                    if let Some(first) = places.next() {
                        tasks.push(Task::Step(resolve(step, &schedule), first));
                        tasks.extend(places.map(|place| Task::Copy(first, place)));
                    }
                }
            }
        }
        let share = self.share(memory::pages(&functions)).ok_or_else(|| self.full())?;
        let code = if functions.is_empty() {
            None
        } else {
            let code = Code::new(&functions, &schedule.rooms).map_err(|error| {
                off("no-native-code", &format!("memory cannot be made executable ({error})"))
            })?;
            Some(code)
        };
        let cost = Cost { steps: listing.steps.len(), bytes: 0, time: start.elapsed() };
        let tables = Listing { tables: listing.tables.clone(), ..Listing::default() };
        Ok(Program { code, tasks, listing: tables, rooms: schedule.rooms, cost, share })
    }

    fn full(&self) -> Diagnostic {
        off("native-code-limit", &format!("it would need more than {} bytes", self.limit))
    }
}

/// Replaces operands from other steps by their places.
fn resolve(step: &Step, schedule: &Schedule) -> Step {
    let place = |operand: &Operand| match operand {
        Operand::Step(k) => {
            schedule.places[*k as usize].map_or(Operand::Constant(f64::NAN), Operand::Place)
        }
        other => *other,
    };
    let all = |list: &[Operand]| list.iter().map(place).collect();
    match step {
        Step::Unary(op, a) => Step::Unary(*op, place(a)),
        Step::Binary(op, a, b) => Step::Binary(*op, place(a), place(b)),
        Step::Select(c, a, b) => Step::Select(place(c), place(a), place(b)),
        Step::Call(host, list) => Step::Call(*host, all(list)),
        Step::CallDifference(host, index, list) => Step::CallDifference(*host, *index, all(list)),
        Step::Lookup(table, partial, list) => Step::Lookup(*table, *partial, all(list)),
        Step::Inside(table, list) => Step::Inside(*table, all(list)),
        Step::Draw(draw, list) => Step::Draw(*draw, all(list)),
    }
}

impl Accelerator for Jit {
    fn compile(&self, listing: &Listing) -> Result<Arc<dyn Native>, Diagnostic> {
        Ok(Arc::new(self.translate(listing)?))
    }
}
