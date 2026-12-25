# electrical-pack Specification

## Purpose
Models power conversion, machines and networks at a level suited to system design.

## Requirements

### Requirement: Converter models
The pack SHALL offer averaged and switching converter models with the same ports.

#### Scenario: Swap fidelity
- **WHEN** an averaged inverter is replaced by a switching one
- **THEN** average output matches within 2 percent

### Requirement: Machine models
The pack SHALL provide DC, induction, permanent-magnet and synchronous machines with documented reference-frame conventions.

#### Scenario: Locked rotor
- **WHEN** an induction machine starts from rest
- **THEN** starting torque matches its equivalent circuit within 1 percent

### Requirement: Device losses
Semiconductor models SHALL compute conduction and switching losses and deliver them to a thermal port.

#### Scenario: Heatsink
- **WHEN** a converter runs at constant load
- **THEN** heat reaching the heatsink equals input minus output power within 1 percent
