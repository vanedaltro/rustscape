# Proposal

## Why

Semiconductor and circuit designers publish models in Verilog-A. Supporting the analog subset of Verilog-AMS gives access to that work and lays the base for mixed-signal simulation.

## What Changes

- Add preprocessing, parsing and semantic checks for the analog subset.
- Lower analog blocks, contributions and analog operators to the shared equation model.
- Add noise analysis.
- Allow Verilog-A modules and Scape components to instantiate each other.

## Capabilities

### New Capabilities

- `verilog-a`: language support for analog modules
- `cross-language-composition`: connecting Scape components and Verilog modules
- `noise-analysis`: small-signal noise from device and behavioural sources

### Modified Capabilities

None.

## Impact

New crate `rustscape-vams`. Exercises the procedural side of the equation model and hidden-state operators.
