# foundation-library Specification

## Purpose
Supplies the basic parts for multi-domain models, readable and modifiable by users.

## Requirements

### Requirement: Domain coverage
The library SHALL provide electrical, three-phase, translational, rotational, magnetic and thermal domains with a reference, basic elements, sensors and ideal sources for each.

#### Scenario: Build a motor
- **WHEN** a user connects electrical, rotational and thermal library parts
- **THEN** the model simulates without custom components

### Requirement: Energy consistency
Each component SHALL balance supplied, stored and dissipated energy within solver tolerance.

#### Scenario: Ideal impact
- **WHEN** a mass rebounds from a restitution-based stop
- **THEN** the kinetic energy lost is recorded as dissipated by the stop

#### Scenario: RLC energy audit
- **WHEN** an RLC circuit is simulated
- **THEN** source energy equals stored plus resistive energy within 1e-5 relative

### Requirement: Readable source
Library components SHALL be available to users as Scape source.

#### Scenario: Customise a part
- **WHEN** a user copies a library resistor into a project and edits it
- **THEN** it compiles without access to private features

### Requirement: Valid parameters
Components SHALL reject physically invalid parameters with a message naming the parameter and its valid range.

#### Scenario: Negative mass
- **WHEN** a mass is set below zero
- **THEN** compilation fails with the permitted range

### Requirement: Discontinuous elements
Friction, hard stops and switches SHALL be offered in event-based form and in smoothed form.

#### Scenario: Hard-stop impact
- **WHEN** a mass strikes an event-based hard stop
- **THEN** penetration stays within the stop's stated compliance

### Requirement: Component documentation
Each public component SHALL document its assumptions, equations, ports, parameters and one runnable example.

#### Scenario: Missing example
- **WHEN** a component lacks an example
- **THEN** the documentation check fails
