# Design

## Context

Depends on `add-equation-model`. Conditionals and mode changes can alter structure, so analysis cannot assume one fixed structure for the whole run.

## Goals / Non-Goals

**Goals:**

- Near-linear behaviour in practice on networks up to 100,000 equations.
- Results preserve the original equations for consistency checks.

**Non-Goals:**

- Partitioning for real-time use (`add-realtime-codegen`).

## Decisions

- **Pantelides plus dummy derivatives as the default reduction.** Well understood, and keeps original constraints so there is no drift. Projection is the fallback when no valid state selection exists. Baumgarte stabilisation was rejected: its gains are model-dependent.
- **Matching by Hopcroft–Karp, ordering by Tarjan.** Standard, near-linear on sparse structures.
- **Dynamic state selection by pivoting at events and on ill-conditioning,** needed for systems such as a Cartesian pendulum.
- **Parallel lossless paths get minimum-norm regularisation** and a note, because parallel ideal switches and clutches are legitimate models.
- **Structure analysed per active mode, cached by mode signature,** instead of one conservative structure that hides singular modes.
- **Every elimination is recorded** so eliminated variables remain observable.

## Risks / Trade-offs

- [Structurally sound but numerically singular systems] → numeric rank check at initialisation with the same diagnostic format.
- [Mode count explosion] → analyse lazily, only for modes reached.
- [Tearing picks near-zero pivots] → restrict to provably non-zero or guarded pivots and re-tear on failure.
