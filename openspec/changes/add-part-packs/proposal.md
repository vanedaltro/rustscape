# Proposal

## Why

The library has the basic parts of each domain. People who design machines look for the parts that they buy: a stepper motor, a directional valve, a solar cell. Without them, every user has to write the same models again.

## What Changes

- Add packages with ready parts for small electronics and robots, hydraulics and pneumatics, energy, and more parts for drives.
- Fill parts from the numbers that a data sheet has.

## Capabilities

### New Capabilities

- `electronics-pack`: small motors, their drivers, sensors and protection
- `fluid-power-pack`: valves, pumps, cylinders and storage for hydraulics and pneumatics
- `energy-pack`: solar cells, fuel cells, electrolysers and storage
- `parts-from-data-sheets`: parameters found from the numbers of a data sheet

### Modified Capabilities

- `driveline-pack`: more gears, couplings and loads
- `electrical-pack`: isolated, resonant, thyristor and multilevel converters

## Impact

New packages in `packs/`; the engine changes only where a fault is found.
