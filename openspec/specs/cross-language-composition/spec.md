# cross-language-composition Specification

## Purpose
Lets teams combine system-level Scape models with circuit-level Verilog models in one simulation.

## Requirements

### Requirement: Mutual instantiation
Scape components SHALL be able to instantiate Verilog modules, and the reverse, using native syntax and named parameters.

#### Scenario: Verilog device in a Scape circuit
- **WHEN** a Verilog-A diode is placed in a Scape power supply
- **THEN** they are solved together as one system

### Requirement: Discipline mapping
Conserving ports SHALL connect only when discipline and domain represent the same physical quantities, converting units automatically.

#### Scenario: Direct mapping
- **WHEN** an electrical discipline meets an electrical domain
- **THEN** potential and flow map to voltage and current

#### Scenario: Position and velocity
- **WHEN** a position-based discipline is connected to a velocity-based domain
- **THEN** an error suggests the appropriate converter

### Requirement: Unified results
Results and diagnostics SHALL use one hierarchy across languages.

#### Scenario: Error inside a device
- **WHEN** a Verilog module inside a Scape component fails to converge
- **THEN** the message gives the full path and Verilog source line
