# Spec Delta

## Purpose

Executes behavioural digital models with standard event ordering.

## ADDED Requirements

### Requirement: Four-state logic
Digital nets and variables SHALL support zero, one, unknown and high-impedance values.

#### Scenario: Bus conflict
- **WHEN** two drivers force opposite values of equal strength
- **THEN** the net becomes unknown

### Requirement: Event ordering
The simulator SHALL follow the standard's scheduling regions, including deferred non-blocking updates.

#### Scenario: Register swap
- **WHEN** two registers exchange values through non-blocking assignments on one clock edge
- **THEN** the values are swapped

### Requirement: Behavioural constructs
The system SHALL support the digital constructs listed as supported in the published coverage table.

#### Scenario: Unsupported construct
- **WHEN** a file uses a construct outside the table
- **THEN** an error names it and its clause

### Requirement: Repeatable execution
Identical inputs SHALL give identical event order on every run and platform.

#### Scenario: Racing processes
- **WHEN** two processes write one variable at the same time
- **THEN** the same result occurs on every run

### Requirement: Waveform output
Digital activity SHALL be exportable in VCD and FST.

#### Scenario: View signals
- **WHEN** a run is exported to VCD
- **THEN** a standard viewer shows every selected signal at the right times
