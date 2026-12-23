# Proposal

## Why

Text-based modelling competes with graphical tools. Fast feedback in the editor, shareable packages and good debugging make the difference between an engine and something people choose to use.

## What Changes

- Add a language server for Scape, `.ssc` and Verilog-AMS with a VS Code extension.
- Add packages with versions and lock files.
- Generate documentation and network diagrams from models.
- Add tools that explain slow or failing simulations.

## Capabilities

### New Capabilities

- `editor-support`: diagnostics, navigation and refactoring in editors
- `model-packages`: sharing and versioning model libraries
- `model-documentation`: generated reference pages and diagrams
- `simulation-debugging`: explaining failures and slow runs

### Modified Capabilities

None.

## Impact

New crates `rustscape-lsp` and `rustscape-pkg`, plus a VS Code extension.
