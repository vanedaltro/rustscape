# Spec Delta

## Purpose

Solves large networks in useful time with the processors of one computer.

## ADDED Requirements

### Requirement: Same results with any number of threads
The system SHALL give identical results for every number of threads.

#### Scenario: One and many
- **WHEN** a large battery is run with 1, 2, 4, 8 and 16 threads
- **THEN** all recorded values are identical to the last bit

### Requirement: Growth with the network
The time of a step SHALL grow no faster than in proportion to the size of a network whose parts touch only their neighbours, within a factor of two.

#### Scenario: Ten times the cells
- **WHEN** a battery has ten times as many cells in series
- **THEN** a step takes at most twenty times as long

### Requirement: Couplers
The system SHALL split a network at couplers that the user places, and SHALL report an estimate of the error that they cause.

#### Scenario: Power network
- **WHEN** a power network is split at a line and compared with the same network in one piece
- **THEN** the difference is at most the reported error

#### Scenario: Bad place
- **WHEN** a coupler makes the run unstable or its error larger than permitted
- **THEN** the run ends with a message that names the coupler

### Requirement: Proposals
The system SHALL propose places to split, each with its expected gain and error, and SHALL split nothing without being asked.

#### Scenario: Nothing to gain
- **WHEN** a network would not become faster
- **THEN** the system says so and why
