# Design

## Context

Depends on `add-scape-language`. The Simscape Language Guide (R2026b) documents transition order, entry actions, initial modes and state resets; the rules below agree with it. Behaviour it does not state is marked unverified in the matrix.

## Goals / Non-Goals

**Goals:**

- Results independent of declaration order wherever the language promises it.
- Bounded work at each instant.

**Non-Goals:**

- Digital four-state logic (`add-verilog-ams`).

## Decisions

- **Superdense time (real time plus micro-step).** Several updates can share one instant without ambiguity.
- **Right-hand sides read values from before the event; all updates commit together.** Order-independent by construction.
- **Transitions tested in declaration order, first true wins, one per chart per micro-step.** This matches the documented Simscape rule. Transitions are also tested during initialisation, after the initial mode is chosen, so a run may start in a later mode.
- **State resets use a pass-through mode that lasts one micro-step.** The entry action captures the value just before impact and the mode's equations impose the new one, so no separate reset statement is needed.
- **Micro-step limit, default 1,000,** then a diagnostic listing the cycling conditions.
- **Hysteresis is the author's responsibility,** though diagnostics recommend it; adding it silently would alter models.
- **Delay buffers store solver interpolants,** giving solver-order accuracy where sampling would not. Steps are limited so variable delays never read the future.

- **Resets of integrals read discrete values after the updates of the same micro-step.** Everything else reads values from before the event.
- **Conditions made true by the start event count as having become true,** so they can cause further events.
- **Impulses are balanced only for mode changes during a run,** and not when a position itself has to jump. Both give a warning or the documented start values.
- **Delays and windows of zero are refused,** and a table that ends at its data cannot supply the history of a delay.

## Risks / Trade-offs

- [A reset whose trigger stays true repeats forever] → the micro-step limit applies, and the diagnostic suggests adding a direction condition.
- [Undocumented details differ from ours] → isolated in the `.ssc` profile and tracked as unverified.
- [Impulse balance is ill-posed for some topologies] → report and fall back to consistent reinitialisation.
