# Spec Delta

## Purpose

Covers hydraulic and pneumatic machines.

## ADDED Requirements

### Requirement: Valves
The pack SHALL provide directional valves, check valves with pilot, and valves that control pressure and flow.

#### Scenario: Hold a load
- **WHEN** a loaded cylinder is held by a pilot-operated check valve
- **THEN** it does not sink until the pilot opens the valve

### Requirement: Pumps, motors and storage
The pack SHALL provide variable pumps and motors with losses, and accumulators.

#### Scenario: Accumulator
- **WHEN** an accumulator is charged slowly and quickly
- **THEN** the pressures agree with constant temperature and with no exchange of heat

### Requirement: Energy
Every part SHALL pass the energy audit.

#### Scenario: Lifting circuit
- **WHEN** a circuit lifts and lowers a load
- **THEN** work, losses and heat balance
