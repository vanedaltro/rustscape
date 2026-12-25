# Proposal

## Why

Basic elements can describe a motor or gearbox, but engineers expect ready parts with datasheet parameters. These packs cover the most common applications and test the package system with large libraries.

## What Changes

- Add an electrical pack: semiconductors, converters, machines and three-phase networks.
- Add a driveline pack: clutches, gear sets, belts, tyres and engines.
- Add a battery pack: cells, modules, thermal coupling and ageing.
- Add phasor simulation for power networks.

## Capabilities

### New Capabilities

- `electrical-pack`: power electronics, machines and networks
- `driveline-pack`: rotational power transmission and vehicles
- `battery-pack`: cells, modules and packs
- `phasor-simulation`: fast simulation around one nominal frequency

### Modified Capabilities

None.

## Impact

Three separately versioned packages; phasor mode adds a transformation to the compiler.
