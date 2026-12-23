# Proposal

## Why

Physical networks give large, sparse, often high-index differential-algebraic systems. Solving them directly is slow or impossible. Users also need errors that name their components, not matrix rows.

## What Changes

- Check structural balance and pinpoint over- and under-determined parts.
- Reduce high-index systems and choose states, including at run time.
- Eliminate aliases, order blocks and tear algebraic loops.
- Report model statistics.

## Capabilities

### New Capabilities

- `model-compilation`: structural analysis, index reduction, simplification and model diagnostics

### Modified Capabilities

None.

## Impact

New crate `rustscape-compile`. Consumes the equation model and produces the compiled system used by the solver, JIT and code generators.
