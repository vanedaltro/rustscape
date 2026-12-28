# mechanics-pack Specification

## Purpose
Offers parts that turn, guide, store and damp motion in machines.

## Requirements

### Requirement: Springs and dampers
The package SHALL have springs of several kinds with preload, dampers with different forces in both directions, and mounts. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Tuned damper
- **WHEN** a damper is tuned to a mass that vibrates
- **THEN** the amplitude over frequency agrees with the closed form within 1 percent

#### Scenario: Preloaded spring
- **WHEN** the load stays below the preload
- **THEN** the spring does not move

### Requirement: Linkages and cams
The package SHALL have linkages that change turning into sliding and back, cams, and drives that move in steps. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Virtual work
- **WHEN** a linkage without friction is loaded
- **THEN** power at both ends is equal at each moment within the tolerance of the run

#### Scenario: Dead point
- **WHEN** a crank with a flywheel passes its dead point
- **THEN** position and speed stay continuous and agree with the geometry

### Requirement: Ropes and guides
The package SHALL have pulley blocks, ropes on drums with friction, counterweights and guides. Each part SHALL state its energy, what it neglects, and the source of its equations.

#### Scenario: Rope on a drum
- **WHEN** a rope lies around a drum
- **THEN** it slips at the ratio of forces that friction and angle give

#### Scenario: Loose rope
- **WHEN** the load is lifted by something else
- **THEN** the rope does not push
