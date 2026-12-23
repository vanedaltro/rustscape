# Proposal

## Why

Few users will rebuild everything in one tool. Exchange standards let rustscape work with control design tools, other simulators and existing device libraries.

## What Changes

- Export and import FMI 3.0 units, with FMI 2.0 import.
- Read common SPICE netlists and model cards.
- Load compiled OSDI device models.

## Capabilities

### New Capabilities

- `fmi-exchange`: exchanging models through the Functional Mock-up Interface
- `spice-netlists`: reading SPICE circuits and model cards
- `osdi-devices`: using compact models compiled by other tools

### Modified Capabilities

None.

## Impact

New crates `rustscape-fmi`, `rustscape-spice` and `rustscape-osdi`. Loads third-party native code, so trust must be explicit.
