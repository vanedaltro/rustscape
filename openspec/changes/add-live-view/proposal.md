# Show the motion while a model runs

## Why

A mechanism can be seen only after its run. Whoever tunes a controller or looks for the moment at which an arm hits something waits for the end, and a long run that went wrong early is noticed late.

## What Changes

- The model editor shows the motion and the curves while the run goes on.
- The command line opens a page that follows the run.
- Programs in every language can take the places of the bodies during a run.
- A run can keep pace with the clock, faster or slower, be paused, and have its inputs changed while one watches.

## Capabilities

### New Capabilities

- `live-view`: shows a mechanism while it is simulated

### Modified Capabilities

None.

## Impact

- Affected code: `rustscape-multibody`, `rustscape-web`, the session, the command line, the editor and all bindings
- After `add-model-editor`, whose view of motion it uses
