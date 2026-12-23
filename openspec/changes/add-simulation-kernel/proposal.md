# Proposal

## Why

This change produces the first end-to-end result: a model that simulates. Physical networks are stiff and algebraic, so an implicit solver with robust initialisation is the core of the product.

## What Changes

- Add variable-step, variable-order implicit integration for fully implicit systems, plus one-step methods.
- Add initialisation with prioritised targets, bounds, steady state and saved operating points.
- Add event location and consistent restart.
- Add sparse linear algebra and an expression evaluator.

## Capabilities

### New Capabilities

- `time-integration`: advancing a compiled model in time, with error control and event location
- `initialization`: finding consistent starting values from user targets

### Modified Capabilities

None.

## Impact

New crate `rustscape-solve`. First numerical dependency (`amd`, for matrix ordering). Establishes the simulation API that bindings wrap.
