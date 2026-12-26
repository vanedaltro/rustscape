# part-faults Specification

## Purpose
Shows what a machine does when a part of it fails.

## Requirements

### Requirement: Stated faults
A component SHALL be able to state named faults with their own parameters and with what changes in its equations. Tools SHALL list the faults of a model with their description.

#### Scenario: Model without a chosen fault
- **WHEN** a model whose parts state faults runs without choosing one
- **THEN** its equations, steps and results are those of the same model without the statements

#### Scenario: Unknown fault
- **WHEN** a fault is chosen that the part does not state
- **THEN** an error names the part and the faults that it has

### Requirement: Faults of connections
A connection of a model SHALL be able to open, and two nodes of one domain SHALL be able to touch, without a statement in a part.

#### Scenario: Broken wire
- **WHEN** the wire to a coil opens
- **THEN** the run goes on or ends with a message that names the fault, and never with an unexplained result

### Requirement: Start of a fault
A fault SHALL start at a given time, when a condition becomes true, or by a call during a run. It SHALL be able to end again, and to grow slowly where its part permits it.

#### Scenario: Start on a condition
- **WHEN** a winding is to open once its temperature passes a limit
- **THEN** the fault starts at the instant of the crossing, and the results report this time

#### Scenario: Every language
- **WHEN** the same fault is chosen from Rust, C, C++, Python, Lua and the command line
- **THEN** the results are identical

### Requirement: Study of faults
The system SHALL run a model once for each chosen fault and give one table with the values that the user asked for, beside those of the healthy model.

#### Scenario: One run fails
- **WHEN** a model has no solution with one of the faults
- **THEN** the table names this fault and the reason, and has the other results

### Requirement: Faults of the library
The basic parts of the library and the packages SHALL have their usual faults, such as open, shorted, drifted, stuck, leaking, and without a signal. Each SHALL be verified against a closed form or a separate calculation, and SHALL pass the energy audit.

#### Scenario: Shorted resistor
- **WHEN** one of two resistors in series is shorted while a current flows
- **THEN** the current and the energy of each part agree with the closed form before and after
