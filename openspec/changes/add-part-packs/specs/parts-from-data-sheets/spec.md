# Spec Delta

## Purpose

Spares users the search for parameters.

## ADDED Requirements

### Requirement: Parameters from data
Packs SHALL offer functions that find the parameters of a part from the numbers of its data sheet.

#### Scenario: Motor
- **WHEN** no-load speed, stall torque and voltage of a motor are given
- **THEN** the simulated motor has these values

#### Scenario: Impossible numbers
- **WHEN** the numbers contradict each other
- **THEN** an error names them
