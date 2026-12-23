# Design

## Context

Depends on `add-dae-compiler`. `diffsol` is a capable MIT-licensed Rust solver, but its documented form is `M y' = f(t, y)`. This engine needs fully implicit residuals, prioritised initialisation, run-time state changes and later fixed-cost stepping.

## Goals / Non-Goals

**Goals:**

- Errors close to the requested tolerance on published stiff test problems.
- Solver state can be saved, restored and moved between threads.

**Non-Goals:**

- GPU execution; fixed-cost stepping; adjoint sensitivities.

## Decisions

- **Own a fixed-leading-coefficient BDF solver of orders 1 to 5 on residual form.** The alternative, wrapping `diffsol`, would mean adding an algebraic variable for each derivative and losing control over restarts. It is tested against closed forms and the reference solutions of the Bari test set.
- **Trapezoidal and backward Euler too:** users need non-dissipative oscillation, and both are reused for real-time work. Each restart takes a backward Euler step first to avoid ringing.
- **Own sparse LU behind a trait.** The benchmark of task 1.1 rejected `faer`: it fills in heavily on circuit matrices and cannot reuse pivots. A left-looking block factorisation repeats as fast as KLU. Results are in `docs/architecture.md`.
- **Register-based bytecode evaluator first, JIT later.** It works on every platform and becomes the oracle for the JIT.
- **Initialisation as constrained least squares:** equations are hard constraints, high-priority targets come next, low-priority targets last. Failure falls back to homotopy, then pseudo-transient continuation. The homotopy follows the path by its arc length, because the path turns back for circuits with several stable states.
- **Event location by bisection on the solver's interpolant,** which is also checked at three points inside each step. Without a limit given by the user, a step covers at most 1/50 of the run, so that short events are not overlooked.
- **Saved operating points replace the initial equations.** Both together would usually contradict each other.
- **Delays and shaped signals are refused** with a message until `add-hybrid-events` supports them.

## Risks / Trade-offs

- [Writing a DAE solver is hard to get right] → order-of-convergence tests and published reference solutions.
- [Sparse LU slower than KLU on circuits] → the trait permits an optional KLU backend, off by default because of its LGPL licence.
- [Chattering events] → minimum-interval detection with a diagnostic naming the condition.
- [A step jumps over the zone where the compiler switches to projection, and the solution leaves a singular point the wrong way without an error] → call `System::reselect` within steps and shorten a step that crosses the zone.
