# Proposal

## Why

Hydraulics, cooling, pneumatics and HVAC are among the main reasons to use physical-network tools. They are also numerically the hardest, so they come after the solver and library have matured.

## What Changes

- Add a media-property service with checked validity ranges.
- Add five fluid domains and their pipes, restrictions, chambers, pumps, valves, sources and sensors.
- Add flow-direction handling for energy and species transport.

## Capabilities

### New Capabilities

- `media-properties`: thermodynamic and transport properties of fluids
- `fluid-library`: fluid domains and components

### Modified Capabilities

None.

## Impact

New crate `rustscape-media` and a `library/fluid` tree. Adds the first large data files.
