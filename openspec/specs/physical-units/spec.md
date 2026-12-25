# physical-units Specification

## Purpose
Gives every quantity a dimension and unit, so mistakes are caught before simulation instead of producing wrong numbers.

## Requirements

### Requirement: Unit expressions
The system SHALL accept unit expressions combining registered units with multiplication, division, parentheses and integer or rational powers.

#### Scenario: Compound unit
- **WHEN** a value is declared in `kg*m^2/s^3`
- **THEN** it is accepted as commensurate with `W`

#### Scenario: Unknown unit
- **WHEN** a value uses an unregistered unit symbol
- **THEN** an error names the symbol and its location

### Requirement: Commensurate operations
The system SHALL reject addition, comparison or equality between quantities of different dimensions.

#### Scenario: Mismatched sum
- **WHEN** a model adds a voltage to a current
- **THEN** compilation fails and reports both units

#### Scenario: Automatic conversion
- **WHEN** a model adds `1 km` and `1 m`
- **THEN** the result equals `1001 m`

### Requirement: Temperature conversion
The system SHALL distinguish absolute temperatures from temperature differences when converting between units.

#### Scenario: Absolute value
- **WHEN** `25 degC` is declared as an absolute temperature
- **THEN** its value in kelvin is 298.15

#### Scenario: Difference value
- **WHEN** `25 degC` is declared as a temperature difference
- **THEN** its value in kelvin is 25

### Requirement: Angle and frequency units
Angular units SHALL be dimensionless, and mixing cyclic frequency with angular velocity SHALL produce a warning because the factor of 2*pi is not applied automatically.

#### Scenario: Hertz given for an angular velocity
- **WHEN** `50 Hz` is assigned to a quantity declared in `rad/s`
- **THEN** a warning explains the missing 2*pi factor

#### Scenario: Work from torque and angle
- **WHEN** torque times an angle in radians is added to an energy
- **THEN** the units are accepted as commensurate

### Requirement: Offset units in expressions
Units with an offset, such as degrees Celsius, SHALL be rejected inside compound unit expressions.

#### Scenario: Celsius in a compound unit
- **WHEN** a value is declared in `W/degC`
- **THEN** an error suggests a temperature-difference unit

### Requirement: User-defined units
The system SHALL let users register units defined in terms of existing ones.

#### Scenario: Conflicting definition
- **WHEN** a user registers an existing symbol with a different meaning
- **THEN** registration fails and shows the existing definition
