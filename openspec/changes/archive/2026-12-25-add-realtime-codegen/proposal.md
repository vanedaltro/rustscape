# Proposal

## Why

Control engineers test controllers against a simulated plant that must meet a deadline every step. A variable-step solver cannot promise that, and target hardware often cannot host the full engine.

## What Changes

- Add fixed-step solvers with bounded iterations.
- Add automatic partitioning for faster steps.
- Add native-code JIT for desktop speed.
- Generate standalone C with no heap use.

## Capabilities

### New Capabilities

- `realtime-simulation`: bounded-time stepping and partitioning
- `code-generation`: standalone source for embedded and real-time targets
- `accelerated-evaluation`: run-time native compilation

### Modified Capabilities

None.

## Impact

New crates `rustscape-jit` and `rustscape-codegen-c`; adds a `no_std` runtime core.
