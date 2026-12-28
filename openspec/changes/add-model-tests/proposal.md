# Test models like programs

## Why

A model changes for years, and a change in one part can break what another needs. Programs have tests for that. Models are text here, so they can have them too, and a change can be reviewed before it is accepted.

## What Changes

- A file beside a model states what must hold, such as "the winding stays below 80 degrees Celsius with the heavy load".
- `rustscape test` runs all tests of a project and says what failed, when and by how much.
- The results can be read by services such as GitHub, and the documentation has a workflow for it.
- A picture shows what changed between two versions of a diagram.
- The model editor shows and runs the tests of a project.

## Capabilities

### New Capabilities

- `model-tests`: states what must hold for a model, checks it, and shows what changed between two versions

### Modified Capabilities

None.

## Impact

- Affected code: the command line, the module `session`, `rustscape-diagram`, the language server, the browser engine and the model editor
