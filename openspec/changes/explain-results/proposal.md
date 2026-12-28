# Say why a result happened

## Why

A run shows what happens, but not why. Finding the part that causes a spike, a wrong value or a slow stretch of time is among the most tedious work with a model. The engine knows the equations, the events and what limited each step, and today it tells this only for the start of a run and as totals of a whole run.

## What Changes

- A user points at a variable and a moment or a span of a finished run, and gets the parts, equations and events behind it, with numbers.
- A user points at a slow stretch, and gets what made it slow at that time.
- The model editor offers both at the curves, and shows the parts in the diagram and the lines in the text.
- The command line and all languages offer the same answers.

## Capabilities

### New Capabilities

- `result-explanation`: explains values, changes and slow stretches of a finished run by parts, equations and events

### Modified Capabilities

None.

## Impact

- Affected code: `rustscape-solve`, `rustscape-analysis`, the module `session`, the command line, all bindings, the browser engine and the model editor
- The page on debugging, which describes only the start and the profile of a whole run
