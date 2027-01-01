# drive-reference Specification

## Purpose
Gives other simulators curves and simple parameters of a detailed drive, together with their error.

## Requirements

### Requirement: Curves as tables
The system SHALL write the discharge of a battery, the map of a motor with its controller, and the coefficients of a propeller as tables with names and units in the first line.

#### Scenario: Read again
- **WHEN** a table is read again
- **THEN** its numbers have the same bits as those of the run

### Requirement: Values for a simple model
The system SHALL find the speed for each volt, the resistance and the current without load of a simple motor, and the resistance of a simple battery, from runs or measurements of a drive, and SHALL state how certain they are.

#### Scenario: Known values
- **WHEN** the curves come from the simple model itself, and the solver has a relative tolerance of 1e-9 and an absolute one of 1e-11, as in the command for the battery in the documentation
- **THEN** its values are found within 1e-6 relative

#### Scenario: Error that is left
- **WHEN** the curves come from a detailed drive
- **THEN** the answer states the largest and the mean error of the simple model over the range that was used

### Requirement: Use in a flight simulator
The documentation SHALL compare one drive in rustaerial with the detailed one, with the versions of both, and SHALL state the difference.

#### Scenario: Same manoeuvre
- **WHEN** both run the same throttle, air speed and density over time
- **THEN** the page shows the difference of thrust, current and voltage over the flight
