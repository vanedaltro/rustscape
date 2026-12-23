# Design

## Context

Depends on `add-dae-compiler`. `diffsol` is a capable MIT-licensed Rust solver, but its documented form is `M y' = f(t, y)`. This engine needs fully implicit residuals, prioritised initialisation, run-time state changes and later fixed-cost stepping.

## Goals / Non-Goals

**Goals:**

- Accuracy comparable with SUNDIALS IDA at equal tolerances on the reference set.
- Solver state can be saved, restored and moved between threads.

**Non-Goals:**

- GPU execution; fixed-cost stepping; adjoint sensitivities.

## Decisions

- **Own a fixed-leading-coefficient BDF solver of orders 1 to 5 on residual form.** The alternative, wrapping `diffsol`, would mean adding an algebraic variable for each derivative and losing control over restarts. `diffsol` and IDA are used as test oracles.
- **Trapezoidal and backward Euler too:** users need non-dissipative oscillation, and both are reused for real-time work. Each restart takes a backward Euler step first to avoid ringing.
- **Sparse LU behind a trait, `faer` first.** Symbolic analysis is reused while structure is unchanged. Circuit matrices suit KLU-style methods, so task 1.1 benchmarks before committing.
- **Register-based bytecode evaluator first, JIT later.** It works on every platform and becomes the oracle for the JIT.
- **Initialisation as constrained least squares:** equations are hard constraints, high-priority targets come next, low-priority targets last. Failure falls back to homotopy, then pseudo-transient continuation.
- **Event location by safeguarded root finding on the solver's interpolant.**

## Risks / Trade-offs

- [Writing a DAE solver is hard to get right] → order-of-convergence tests and comparison with IDA on published test problems.
- [Sparse LU slower than KLU on circuits] → the trait permits an optional KLU backend, off by default because of its LGPL licence.
- [Chattering events] → minimum-interval detection with a diagnostic naming the condition.
- [A step jumps over the zone where the compiler switches to projection, and the solution leaves a singular point the wrong way without an error] → call `System::reselect` within steps and shorten a step that crosses the zone.
