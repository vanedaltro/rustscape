# Design

## Context

Depends on `add-simulation-kernel` and `add-language-bindings`. Exact Jacobians already exist, so linearisation is assembly work and not new differentiation.

## Goals / Non-Goals

**Goals:**

- Analyses share one compiled model and run in parallel.

**Non-Goals:**

- Harmonic balance, periodic steady state and adjoint sensitivities; noted in the roadmap backlog.

## Decisions

- **Linearise the implicit system, then reduce to state space by eliminating algebraic variables.** Descriptor form is also exposed because some systems have no proper state-space form.
- **State-space output keeps only independent states.** Constrained states would add empty rows and columns that users then have to remove.
- **AC analysis solves the sparse complex system per frequency.** It avoids dense reduction on large networks.
- **Forward sensitivities solved alongside the state** suit few parameters; adjoints are deferred until a use case needs many.
- **Results stored in columns, spilling to disk above a limit.** Export to CSV, Parquet and Arrow.
- **Sweeps seed random draws from run index,** so results do not depend on thread scheduling.

## Risks / Trade-offs

- [Linearising at a discontinuity is meaningless] → detect active boundaries and warn.
- [Logging everything exhausts memory] → selection patterns, decimation and spill.
