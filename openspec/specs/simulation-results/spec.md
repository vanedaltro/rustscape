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
The system SHALL account for the energy that each component supplied, stored and dissipated. A component SHALL be able to state what it stores and loses.

#### Scenario: Wrong statement
- **WHEN** a component states a store that does not agree with its equations
- **THEN** the run warns with the name of the component and the energy that is not explained
