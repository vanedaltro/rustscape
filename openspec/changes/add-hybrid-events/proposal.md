# Proposal

## Why

Diodes, clutches, hard stops, valves and controllers change behaviour at instants. Without defined event semantics these models chatter, stall or give answers that depend on step size.

## What Changes

- Execute `events` sections with simultaneous updates.
- Execute mode charts with entry actions and transitions.
- Add fixed and variable time delays and running integrals.
- Add impulse handling for instantaneous state changes.

## Capabilities

### New Capabilities

- `discrete-events`: event conditions, event variables, simultaneous updates, delays and running integrals
- `mode-charts`: operating modes, transitions and entry actions

### Modified Capabilities

None.

## Impact

Extends the solver restart loop and activates syntax already parsed. The library's switching components depend on it.
