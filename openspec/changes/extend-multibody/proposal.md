# Proposal

## Why

Mechanisms can be simulated, but only Rust can build them, a robot loses its meshes, most shapes cannot touch each other, and no body can bend. These are the largest gaps in 3-D mechanics for people who design robots and machines.

## What Changes

- Describe mechanisms in text, so that every language and the command line can use them.
- Add joints, and constraints such as racks, screws, belts and points on curves.
- Read meshes with their mass properties, and let convex shapes touch.
- Show a run as a page that turns in a browser without a network.
- Add beams that bend.

## Capabilities

### New Capabilities

- `mechanism-language`: mechanisms written in text, with their joints, constraints and sensors
- `mechanism-geometry`: meshes, contact between convex shapes, and a viewer
- `flexible-bodies`: beams that bend and twist, and later plates and reduced bodies

### Modified Capabilities

None.

## Impact

`rustscape-multibody`, the language front end, the command line and all bindings.
