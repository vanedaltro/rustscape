# Find the best design

## Why

A model answers what a machine does, but the usual question is which machine to build: which gear ratio, spring or controller. Sweeps answer it slowly and only for few parameters. The derivatives of a run by its parameters exist already, also across events, and so does fitting to measurements. A search for the best design is a small step from there.

## What Changes

- A user states parameters with limits, a goal, and what must hold, and gets the best design with the reasons for it.
- Whole numbers and lists of parts can be chosen as well as continuous values.
- One design can have to hold in several cases, and two goals give a curve of compromises.
- The command line, all languages and the model editor offer the same search.

## Capabilities

### New Capabilities

- `design-optimiser`: finds parameters with which a model reaches a goal and keeps its limits

### Modified Capabilities

None.

## Impact

- Affected code: `rustscape-analysis`, the module `session`, the command line, all bindings, the browser engine and the model editor
- The browser engine is close to its limit of size, so the panel needs savings there or a higher limit
