# Spec Delta

## Purpose

Lets models move between rustscape and other simulation tools using an open standard.

## ADDED Requirements

### Requirement: Export
The system SHALL export models as FMI 3.0 units for Co-Simulation and Model Exchange, including names, units and tunable parameters.

#### Scenario: Valid unit
- **WHEN** a model is exported
- **THEN** the resulting unit passes the standard compliance checker

#### Scenario: High-index model
- **WHEN** a model with coupled inertias is exported for Model Exchange
- **THEN** the importer sees only independent states

### Requirement: Import
The system SHALL import FMI 2.0 and 3.0 units as components with typed signal ports.

#### Scenario: Controller unit
- **WHEN** a user connects an imported controller to a plant
- **THEN** both run together and exchange signals

### Requirement: Failure isolation
The system SHALL offer to run imported units in a separate process.

#### Scenario: Unit crashes
- **WHEN** an isolated unit crashes
- **THEN** the simulation ends with an error and the host continues
