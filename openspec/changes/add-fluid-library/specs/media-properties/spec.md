# Spec Delta

## Purpose

Supplies accurate, fast and range-checked fluid properties to components and users.

## ADDED Requirements

### Requirement: Property access
The system SHALL provide density, internal energy, enthalpy, heat capacity, viscosity and conductivity for supplied fluids and their mixtures where applicable.

#### Scenario: Water density
- **WHEN** density of water is requested at 25 degC and 1 atm
- **THEN** it is 997.05 kg/m^3 within 0.1 percent

### Requirement: Validity range
The system SHALL detect use outside a fluid's stated range and follow the configured policy.

#### Scenario: Too hot
- **WHEN** temperature exceeds the table limit under the default policy
- **THEN** simulation stops and names the component, value and limit

### Requirement: Custom fluids
Users SHALL be able to define fluids from tables or constant properties.

#### Scenario: Inconsistent table
- **WHEN** a supplied density table is not monotonic where it must be
- **THEN** loading fails and shows the offending entry
