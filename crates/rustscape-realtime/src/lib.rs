//! Steps with a fixed cost, for simulation against a deadline.
//!
//! [`prepare`](prepare()) turns a compiled model into a [`StepPlan`]: plain data that says
//! what one step does. A [`Stepper`] runs a plan. All its steps have the same
//! length, take the same number of operations and allocate no memory.
//! [`advise`](advise()) finds the length and the numbers of iterations for a wanted
//! accuracy.
//!
//! ```
//! use std::sync::Arc;
//!
//! use rustscape_compile::{Options, compile};
//! use rustscape_lang::model::Project;
//! use rustscape_realtime::{Initial, Settings, Stepper, prepare};
//!
//! let text = "
//! component lag
//!   inputs
//!     u = 0;
//!   end
//!   variables
//!     x = {value = 0, priority = priority.high};
//!   end
//!   equations
//!     {0.1, 's'}*der(x) == u - x;
//!   end
//! end";
//! let model = Project::new().source("lag.scape", text).model("lag", &[])?;
//! let model = Arc::new(compile(&model, &Options::default())?);
//! let plan = prepare(&model, &Settings::new(1e-3), &Initial::default())?;
//! let mut run = Stepper::new(Arc::new(plan));
//! run.set_input("u", 1.0).map_err(|error| vec![error])?;
//! for _ in 0..100 {
//!     let status = run.step();
//!     assert!(status.is_good());
//! }
//! assert!((run.value("x").unwrap() - 0.632).abs() < 0.005);
//! # Ok::<(), Vec<rustscape_ir::Diagnostic>>(())
//! ```
//!
//! # Accuracy
//!
//! A step does not adapt to anything. Its error depends on its length, and
//! nothing but [`Status`] tells when its iterations were too few.
//!
//! **Events happen at the end of the step** in which their condition becomes
//! true, not at the moment itself.
//!
//! - An event is up to one step late. The error of everything it changes is
//!   therefore proportional to the length of the step, also with the trapezoidal
//!   rule. Where one event decides when the next one happens, as with a ball that
//!   bounces or a thermostat, these errors add up over time.
//! - A condition that becomes true and false again within one step causes no
//!   event. Pulses must be longer than a step.
//! - Actions read the values at the end of the step. If a source jumps in the
//!   same step, they see the value after the jump, unlike with variable steps.
//! - Conditions in equations, as in `if v > 0`, belong to the end of the step as
//!   well, and the whole step uses the equations that hold there.
//!
//! A change of mode can make speeds or voltages jump. Sudden forces then keep
//! momentum and charge, as with `conserve_impulses` in the variable-step solver.
//! In models whose constraints limit positions, forces can be wrong in the first
//! two steps after a jump and after the start. Assertions that fail set a flag,
//! and the run goes on.
//!
//! # What a step does
//!
//! This is what the parts of a [`StepPlan`] are for. Everything that a program
//! writes to symbols and latches is assigned after all its results are known.
//!
//! The formula with length `g` and weight `w` sets, for each of `integrals` in
//! order, `value = old value + g*w*(old rate) + g*rate`. Backward Euler has
//! `g = step` and `w = 0`, the trapezoidal rule `g = step/2` and `w = 1`.
//!
//! *Solve* with a formula and a number of iterations: apply the formula to the
//! present rates. Then, for each iteration, run `linearised`; set the right side
//! to its first results times the scales of `equations`; set all cells to zero and
//! add `entries`; follow [`Elimination`]; subtract each part of the solution times
//! the scale of its unknown from the symbol, or nothing at all if any part is not
//! finite; apply the formula again. A division by a pivot that is zero or not
//! finite gives zero.
//!
//! *Search* with a formula and a number of iterations: repeat `mode_iterations`
//! times: run `conditions` and hold the results; solve. Each of these solutions
//! starts from the same old values. Then run `conditions` again, only to see
//! whether they still change.
//!
//! *Check* a solution: run `residuals`, set the right side as above, and solve once
//! more with the factors of the last iteration. The largest of the right side is
//! [`Status::residual`]. The largest change that the solution would make, relative
//! to value plus typical size, is [`Status::correction`]. For rates this is the
//! change of the integrated value.
//!
//! A step:
//!
//! 1. Set the time to `start + n*step`. Remember values and rates of `integrals`.
//! 2. Repeat `mode_iterations` times: run `conditions` and hold the results; solve
//!    with `newton_iterations`. The trapezoidal rule is used if the step before had
//!    no event, no parameter changed, and no condition has changed in this step.
//!    Otherwise it is backward Euler.
//! 3. Run `conditions` again, only to see whether they still change. Check the
//!    solution. Run `definitions` and give the results to `defined`.
//! 4. If there are `events`, repeat `event_iterations` times:
//!    1. Run `react`. If its first result is not zero, or if the round before asked
//!       for another one, this round counts. Assign the results to `targets`.
//!       Remember all symbols and held values as *before*.
//!    2. Take the values of `integrals` as old values. Search with backward Euler
//!       of the length `step*JUMP` and `impulse_iterations`; check. The jump is
//!       not exact if conditions still change. The values are now those after
//!       it. Take them as old values.
//!    3. Set each unknown to `before + (now - before)*JUMP/SPREAD`; run
//!       `definitions`; run `during` of `overload` and keep its results in the
//!       latches.
//!    4. Set each unknown to its value before. Search with the same length and
//!       `newton_iterations`; check. Then set each integral, from the last to the
//!       first, to `old value - step*JUMP*rate`, which takes back the ordinary
//!       motion in the first of the two short steps. Run `definitions`. If
//!       `conditions` have changed since the last solution, the next round counts.
//!    5. Run `decide` of `overload` and keep its results except the first in the
//!       latches. All of them are zero instead if this round does not count. If
//!       the first is not zero, go back to *before*, run `follow`, assign its
//!       results, and the next round counts.
//!    6. If this round does not count, go back to *before*.
//! 5. Run `react` once more, only to see whether something is still due.
//! 6. Run `watch`. See whether all symbols are finite.
//!
//! [`Flags`] says which of these checks failed. Checks of rounds that do not count
//! are left out.
//!
//! All of this happens in every step, whether needed or not. So the time of a step
//! varies only as far as single operations do: division, powers and functions such
//! as `sin` can take longer for some arguments, and the search in a table takes one
//! comparison more or less.
//!
//! # In parts
//!
//! [`prepare_split`] cuts the equations of a plan into parts and returns a
//! [`SplitPlan`]. [`Stepper::split`] runs it, and [`compare`](compare()) shows how much that
//! changes the results.
//!
//! ```
//! # use std::sync::Arc;
//! # use rustscape_compile::{Options, compile};
//! # use rustscape_lang::model::Project;
//! use rustscape_realtime::{Initial, Settings, SplitSettings, Stepper, compare, prepare_split};
//! # let text = "
//! # component heater
//! #   variables
//! #     i = {value = {0, 'A'}, priority = priority.high};
//! #     T = {value = {300, 'K'}, priority = priority.high};
//! #   end
//! #   equations
//! #     {10, 'mH'}*der(i) == {10, 'V'} - {1, 'Ohm'}*i*(T/{300, 'K'});
//! #     {5, 'J/K'}*der(T) == {1, 'Ohm'}*i^2 - {1, 'W/K'}*(T - {300, 'K'});
//! #   end
//! # end";
//! # let model = Project::new().source("heater.scape", text).model("heater", &[])?;
//! # let model = Arc::new(compile(&model, &Options::default())?);
//!
//! let (settings, split) = (Settings::new(1e-4), SplitSettings::default());
//! let plan = Arc::new(prepare_split(&model, &settings, &Initial::default(), &split)?);
//! println!("{plan}");
//! assert!(compare(&plan, 1000).largest < 1e-3);
//! let mut run = Stepper::split(plan);
//! run.step();
//! # Ok::<(), Vec<rustscape_ir::Diagnostic>>(())
//! ```
//!
//! Such a run differs from the description above only in how it searches for a
//! solution and checks it:
//!
//! 1. If there are [`continued`](SplitPlan::continued) symbols, apply the formula
//!    to all integrals with the present rates, which are those from before.
//! 2. For each [`Part`] in order:
//!    1. Set its integrals to their old values.
//!    2. As often as [`Part::solutions`] says: run its `conditions` and hold the
//!       results; if any of them changed, use backward Euler from then on, also
//!       for the parts after it; apply the formula to its integrals; iterate. An
//!       iteration is that of the whole plan with the lists of the part. If its
//!       matrix is one that is kept, only `residuals` are needed.
//!    3. Check the solution with `residuals`, while the continued values of later
//!       parts are still in place.
//! 3. Run `conditions` of the split plan and hold the results. Run `conditions` of
//!    the whole plan, only to see whether any still change.
//! 4. Compare each continued value with the one that its part found. The largest
//!    difference is [`Stepper::deviation`].
//!
//! The matrix of a part of the kind [`Constant`](Kind::Constant) or
//! [`Switched`](Kind::Switched) follows from its [`keys`](Part::keys), the length
//! of the formula and the parameters. Its factors are kept in memory that is
//! allocated at the beginning, never more than [`SplitSettings::memory`]. If all
//! modes have room, all factors are computed before the first step, and every step
//! takes the same number of operations. Otherwise, and after a parameter changed,
//! factors are computed when they are needed. Each matrix has a few places, and
//! replaces the one there that was not used for the longest time. No step ever
//! takes more operations than [`Effort::most`].

mod advise;
mod cache;
mod compare;
mod cut;
mod extract;
mod machine;
mod order;
mod plan;
mod prepare;
mod program;
mod react;
mod reads;
mod sample;
mod settings;
mod solver;
mod split;
mod stable;
mod stepper;

pub use advise::{Advice, Goal, Trial, advise};
pub use compare::{Difference, compare};
pub use order::{BackwardStep, Elimination, FactorStep, Kernel, Pivot, Update};
pub use plan::{
    CheckEntry, EquationEntry, EventPlan, InputEntry, IntegralEntry, JUMP, MatrixEntry,
    OverloadPlan, Role, SINGULAR, SPREAD, StepPlan, SymbolEntry, UnknownEntry,
};
pub use prepare::{Initial, prepare};
pub use program::{Operand, Operation, Program};
pub use settings::{Method, Settings};
pub use split::{Coupling, Effort, Kind, Part, SplitPlan, SplitSettings, prepare_split};
pub use stepper::{Flags, Kept, Status, Stepper, Work};
