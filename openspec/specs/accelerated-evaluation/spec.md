# accelerated-evaluation Specification

## Purpose
Shortens simulation time by compiling models to native code at run time.

## Requirements

### Requirement: Transparent acceleration
Native compilation SHALL be selectable without changing the model and SHALL agree with the reference evaluator within documented tolerance.

#### Scenario: Same model both ways
- **WHEN** a model runs with and without acceleration
- **THEN** results agree within solver tolerance

### Requirement: Graceful fallback
The system SHALL use the reference evaluator when native compilation is unavailable.

#### Scenario: Restricted platform
- **WHEN** the platform forbids executable memory
- **THEN** the simulation runs and notes that acceleration is off
