# Proposal

## Why

A machine must also be judged when a part of it fails: a wire opens, a valve sticks, a sensor stops. Today a user has to add switches to a copy of the model. The model that is tested is then no longer the model that is built.

## What Changes

- Parts state the faults that they can have, and a fault is switched on from outside, without a change of the model.
- A fault starts at a time, on a condition, or by a call during a run.
- One command runs a model with each of its faults in turn and compares the results.
- The parts of the library and of the packages get their usual faults.

## Capabilities

### New Capabilities

- `part-faults`: faults that parts state, how they start, and studies over many of them

## Impact

`rustscape-lang`, `rustscape-ir`, `rustscape-solve`, the facade, the command line, all bindings, the library and `packs/`. Models without faults keep their results and their speed.
