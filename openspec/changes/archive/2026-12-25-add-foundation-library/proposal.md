# Proposal

## Why

An engine without components is not useful. The base library also tests the language: if a standard part cannot be written well in Scape, the language is wrong.

## What Changes

- Add electrical, three-phase, translational, rotational, magnetic and thermal domains with elements, sensors and sources.
- Add position- and angle-based mechanical domains.
- Add causal signal blocks for control and measurement.
- Document and test every component.

## Capabilities

### New Capabilities

- `foundation-library`: conserving domains and their basic components
- `signal-library`: directed, unit-aware signal blocks

### Modified Capabilities

None.

## Impact

New `library/` tree of `.scape` files, embedded in the binary and readable by users.
