# simulation-results Specification

## Purpose
Makes recorded data easy to find, trust and use in other tools.

## Requirements

### Requirement: Hierarchical access
Results SHALL be addressable by the model's component hierarchy and include units.

#### Scenario: Nested variable
- **WHEN** a user requests a current inside a subsystem
- **THEN** the series is returned with its unit and full name

### Requirement: Selective logging
Users SHALL be able to select what is recorded by name pattern and interval.

#### Scenario: Pattern
- **WHEN** logging is limited to one subsystem with the pattern `motor.**`
- **THEN** only the variables of that subsystem and of the parts inside it are stored

### Requirement: Unit conversion
Results SHALL be convertible to any commensurate unit on request.

#### Scenario: Speed in rpm
- **WHEN** a speed recorded in rad/s is requested in rpm
- **THEN** converted values are returned

### Requirement: Events in results
Results SHALL preserve values immediately before and after each event. A recording at fixed intervals SHALL do so only if it asks for events.

#### Scenario: Discontinuous current
- **WHEN** a switch opens at 1 ms
- **THEN** both sides of the discontinuity are recorded at 1 ms

### Requirement: Export
Results SHALL be exportable to CSV, Parquet and Arrow with names and units.

#### Scenario: Round trip
- **WHEN** results are exported to Parquet and read back
- **THEN** names, units and values are preserved

### Requirement: Run summary
Each run SHALL report steps, rejected steps, iterations, events and elapsed time.

#### Scenario: Slow model
- **WHEN** a user inspects the summary
- **THEN** the conditions that caused the most events are listed

### Requirement: Energy accounts
The system SHALL account for the energy that each component supplied, stored and dissipated, and for the heat that left through its thermal ports. A component SHALL be able to state what it stores and loses. A domain SHALL be able to state how its flows carry energy, and a flow that no account can include SHALL be listed as left out.

#### Scenario: Wrong statement
- **WHEN** a component states a store that does not agree with its equations, in a run whose step length follows the tolerance
- **THEN** the run warns with the name of the component and the energy that is not explained

#### Scenario: Wrong statement with fixed steps
- **WHEN** the same component runs with steps of a fixed length, whose error is not known
- **THEN** the run warns only if the energy is infinite or not a number

#### Scenario: Heat between components
- **WHEN** a resistor warms a body that is connected to a thermal reference
- **THEN** the heat of all accounts together is zero, and the reference has an account with the heat that left the model

#### Scenario: Statement outside its table
- **WHEN** a statement about energy reads a table that does not extrapolate, and the value leaves the data of the table
- **THEN** the run ends with an error that names the table and the time

#### Scenario: Operator with a memory in a statement
- **WHEN** a statement about energy uses an integral or a delay
- **THEN** the model is refused, with the advice to compute the value in the equations
