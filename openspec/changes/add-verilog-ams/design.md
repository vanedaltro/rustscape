# Design

## Context

Depends on `add-verilog-a` and `add-hybrid-events`. Full IEEE 1364 is large. Most mixed-signal work uses behavioural code, continuous assignment and hierarchy, not switch-level or timing-check features.

## Goals / Non-Goals

**Goals:**

- Behavioural controllers, data converters and testbenches run unmodified.

**Non-Goals:**

- SystemVerilog classes and verification features, synthesis, switch-level primitives, specify-block timing and VPI. Users needing these can co-simulate through FMI.

## Decisions

- **Own digital kernel with stratified event regions, sharing superdense time with the analog engine.** Embedding an existing simulator was rejected for licence and synchronisation reasons.
- **The analog engine leads tentatively and rolls back** when a digital event lands inside its step. Solver snapshots already exist. Lock-step would force tiny steps.
- **Integer time at the finest precision,** converted once at the boundary, so digital times never drift.
- **Connect modules are inserted during elaboration and listed in a report,** because hidden converters are a common source of confusion.
- **Supported digital subset published by clause.**

## Risks / Trade-offs

- [Scope growth toward a full Verilog simulator] → the published subset is the contract; additions need their own change.
- [Rollback cost with fast clocks] → limit analog steps by the next scheduled digital event.
