# equation-model Specification

## Purpose
Represents component behaviour independently of source language, so all front ends share one compiler and solver.

## Requirements

### Requirement: Mixed behaviour
The equation model SHALL represent continuous, algebraic, discrete and event-driven behaviour within one component.

#### Scenario: Hybrid component
- **WHEN** a component has a differential equation and a variable updated on an event
- **THEN** both are preserved in the equation model

### Requirement: Lazy conditionals
Conditional expressions SHALL evaluate only the selected side.

#### Scenario: Guarded domain error
- **WHEN** a model evaluates a square root only when its argument is non-negative
- **THEN** no numerical error occurs when the argument is negative

### Requirement: Source traceability
Every equation and variable SHALL retain the hierarchical name and source location from which it came.

#### Scenario: Generated equation
- **WHEN** a conservation equation is shown in a diagnostic
- **THEN** it lists the connected ports that produced it

### Requirement: Programmatic construction
Users SHALL be able to build a complete model from Rust without any modelling-language source.

#### Scenario: Built circuit
- **WHEN** a program builds a resistor, capacitor and source
- **THEN** the model is accepted by the same compiler used for language source

### Requirement: Exact derivatives
The system SHALL derive partial derivatives of model equations analytically, except for host functions that do not supply one.

#### Scenario: Host function without derivative
- **WHEN** a model uses a host function lacking a derivative
- **THEN** numerical differencing is used and a note identifies the function
