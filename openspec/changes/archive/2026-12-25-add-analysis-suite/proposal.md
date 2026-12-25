# Proposal

## Why

Engineers use physical models to design things: choose parameters, tune controllers and check stability. That takes more than transient simulation.

## What Changes

- Add DC operating point, parameter sweeps and Monte Carlo runs.
- Add trimming, linearisation and small-signal frequency response.
- Add forward sensitivities and parameter fitting.
- Add hierarchical, unit-aware results with export and energy accounting.

## Capabilities

### New Capabilities

- `model-analysis`: analyses beyond transient simulation
- `simulation-results`: recording, navigating and exporting results

### Modified Capabilities

None.

## Impact

New crate `rustscape-analysis`; extends every binding.
