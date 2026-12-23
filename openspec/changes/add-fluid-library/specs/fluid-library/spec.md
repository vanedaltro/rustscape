# Spec Delta

## Purpose

Models hydraulic, cooling, pneumatic, refrigeration and air-conditioning systems.

## ADDED Requirements

### Requirement: Fluid domains
The library SHALL provide isothermal liquid, thermal liquid, gas, two-phase fluid and moist-air domains.

#### Scenario: Different fluids
- **WHEN** two separate circuits use different fluids
- **THEN** each uses its own properties

### Requirement: Conservation
Mass, energy and transported species SHALL balance at every junction and component within solver tolerance.

#### Scenario: Closed loop
- **WHEN** a sealed loop runs for one simulated hour
- **THEN** total mass changes by less than 1e-6 relative

### Requirement: Flow reversal
Components SHALL remain solvable at zero flow and through flow reversal.

#### Scenario: Oscillating flow
- **WHEN** a pump reverses direction every second
- **THEN** simulation completes with energy balance maintained

### Requirement: Component coverage
Each fluid domain SHALL include a reference, reservoir, pipe, restriction, chamber, sources and sensors.

#### Scenario: Cooling loop
- **WHEN** a user builds a pump, pipe, heat source and radiator loop
- **THEN** no custom component is needed

### Requirement: Choked flow
Gas restrictions SHALL limit mass flow at sonic conditions.

#### Scenario: Low downstream pressure
- **WHEN** downstream pressure falls below the critical ratio
- **THEN** mass flow stops increasing
