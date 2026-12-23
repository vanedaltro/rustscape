# Proposal

## Why

The repository is empty. Before any engine code lands, the project needs a build that works on all supported platforms, a way to prove numerical results against independent references, and written rules that keep the implementation legally independent of MathWorks and Accellera material.

## What Changes

- Create the Cargo workspace, lint and format policy, and CI for Linux and Windows, with macOS tested locally.
- Add a `justfile` with shortcuts for building, installing, debugging and checking.
- Add a conformance harness that runs models and compares them with analytic or independently produced references.
- Add source-provenance rules covering contributions, test data and third-party licences.
- Validate OpenSpec artifacts in CI.

## Capabilities

### New Capabilities

- `conformance-suite`: running reference cases, tolerances, and compatibility reporting
- `source-provenance`: what may and may not enter the repository, and how it is checked

### Modified Capabilities

None.

## Impact

New workspace, `conformance/` data directory, `CONTRIBUTING.md`, CI workflows. No runtime API yet.
