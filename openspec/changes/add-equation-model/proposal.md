# Proposal

## Why

Scape, `.ssc` and Verilog-AMS describe the same mathematics with different syntax. A single semantic model lets all of them share one compiler and solver, and lets components written in different languages connect.

## What Changes

- Add dimensional units with checked conversion.
- Add domains, nodes, components, branches and connection sets, and generate conservation equations.
- Add the hybrid equation model: continuous, algebraic, discrete and event content with source locations.
- Add a public Rust builder so models can be created without a language front end.

## Capabilities

### New Capabilities

- `physical-units`: dimensions, unit expressions, conversion and affine temperatures
- `physical-network`: domains, nodes, connections and conservation laws
- `equation-model`: the language-neutral representation of component behaviour

### Modified Capabilities

None.

## Impact

New crates `rustscape-units` and `rustscape-ir`; the builder becomes the first public Rust API.
