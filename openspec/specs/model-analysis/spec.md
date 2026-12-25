# model-analysis Specification

## Purpose
Supports design work on a model: finding operating points, exploring parameters and analysing dynamics.

## Requirements

### Requirement: Operating point
The system SHALL compute a static operating point and report whether each equation is satisfied.

#### Scenario: Biased circuit
- **WHEN** an operating point is requested for a diode circuit
- **THEN** node voltages satisfy current balance within tolerance

### Requirement: Trimming
The user SHALL be able to fix chosen outputs or states and solve for inputs that hold them.

#### Scenario: Constant speed
- **WHEN** motor speed is fixed at 100 rad/s
- **THEN** the required voltage is returned

### Requirement: Linearisation
The system SHALL produce a linear model about an operating point for chosen inputs and outputs, with names and units.

#### Scenario: DC motor
- **WHEN** a linear DC motor is linearised
- **THEN** its matrices match the closed form within 1e-9 relative

#### Scenario: Constrained states
- **WHEN** a model has two rigidly coupled inertias
- **THEN** the linear model has only independent states

#### Scenario: At a boundary
- **WHEN** the operating point lies on a switching threshold
- **THEN** a warning names the condition

### Requirement: Frequency response
The system SHALL compute small-signal gain and phase over a frequency range.

#### Scenario: Low-pass filter
- **WHEN** an RC filter is analysed at its corner frequency
- **THEN** gain is -3.01 dB within 0.01 dB

### Requirement: Parameter studies
The system SHALL run grids, lists and random samples in parallel with reproducible results.

#### Scenario: Same seed
- **WHEN** a Monte Carlo study runs twice with one seed and different thread counts
- **THEN** results are identical

#### Scenario: Failed sample
- **WHEN** one sample fails to converge
- **THEN** the others finish and the failure is reported with its parameters

### Requirement: Sensitivities
The system SHALL compute derivatives of chosen outputs with respect to chosen parameters.

#### Scenario: RC sensitivity
- **WHEN** sensitivity of capacitor voltage to resistance is requested
- **THEN** it matches the closed form within 1e-4 relative
