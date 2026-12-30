# wave-energy Specification

## Purpose
Bodies that float in waves and the converters that take power from them: seas, coefficients from files, motions, moorings, power take-off, and the energy of a site over a year.

## Requirements

### Requirement: Waves
The system SHALL provide regular waves and irregular seas from known spectra, tables and measured heights, with direction and water depth.

#### Scenario: Significant height
- **WHEN** a sea with a significant height of 2.5 m runs for 1000 peak periods
- **THEN** four times the standard deviation of the surface is 2.5 m within 3 percent

#### Scenario: Repeat a sea
- **WHEN** a sea is made twice with the same seed, in two languages
- **THEN** its heights are the same to the last bit

### Requirement: Coefficients from files
The system SHALL read coefficients of floating bodies from the files of WEC-Sim, Capytaine, NEMOH, WAMIT and Aqwa, and SHALL report values that no body can have.

#### Scenario: False band
- **WHEN** the damping of a table is below zero in a narrow band of frequencies
- **THEN** the report names the body, the direction and the band, and nothing is changed without consent

### Requirement: Memory of the water
The system SHALL represent the memory of the water by equations that never give out energy, and SHALL state their error against the table.

#### Scenario: Free decay
- **WHEN** a floating sphere is released above its rest position
- **THEN** its height agrees with the exact linear answer within 1 percent of the drop

### Requirement: Bodies in water
The system SHALL apply buoyancy, wave forces, added mass, memory and drag to the bodies of a mechanism, and SHALL include the forces between bodies when the file has them.

#### Scenario: Two bodies
- **WHEN** the converter RM3 runs in the regular wave of the regression case of WEC-Sim, without forces between the bodies as there
- **THEN** the amplitude of its power take-off agrees with that case within 2 percent

### Requirement: Real shape
The system SHALL offer the pressure of the undisturbed sea on the closed shape of a body, up to the surface of the waves, and SHALL refuse a body on which a lift or stiffness would count twice.

#### Scenario: Ball under water
- **WHEN** a ball rests at any depth in calm water
- **THEN** its lift agrees with the closed form within 0.2 percent of the largest lift

### Requirement: Limits of the theory
The system SHALL warn when a body moves so far that the linear theory is not valid.

#### Scenario: Large drop
- **WHEN** a sphere is released half a diameter above its rest position in the linear theory
- **THEN** the run warns when the limit is crossed, and names the body and its motion compared with its size

### Requirement: Moorings
The system SHALL provide moorings as matrices, as tables and as lines that move and touch the seabed. Lines SHALL start at rest, also in a current, and a run SHALL warn if no such shape is found.

#### Scenario: Line at rest
- **WHEN** a line hangs between a float and an anchor at rest, in pieces shorter than a quarter of its level tension over its weight for each metre in water
- **THEN** its tension agrees with the elastic catenary within 1 percent

#### Scenario: Weight on the seabed
- **WHEN** a knot with a weight lies on the seabed
- **THEN** the seabed of the first line that ends at it carries it

### Requirement: Converters
The package `marine` SHALL provide converters with a hydraulic and a direct power take-off, and the energy of each SHALL be accounted for.

#### Scenario: Best damping
- **WHEN** the damping of an ideal power take-off is searched for one body in one regular wave
- **THEN** the result agrees with the closed form within 1 percent

### Requirement: Energy of a site
The system SHALL compute the mean power for each sea state of a table and the energy of a year.

#### Scenario: Two sea states
- **WHEN** a site has two sea states with known hours
- **THEN** the energy is the sum of mean power times hours, and each state is listed

#### Scenario: State that fails
- **WHEN** the run of one sea state fails
- **THEN** the state is named, its hours are reported as missing, and its power is not counted as zero

#### Scenario: No state is known
- **WHEN** no state of a site gives a mean power
- **THEN** its energy is reported as not known, and not as zero

#### Scenario: Best setting for a site
- **WHEN** a setting of the power take-off is searched for the energy of a year
- **THEN** all candidates meet the same seas, and the best one is computed again in other seas

### Requirement: Moorings from lines
The command line SHALL make the text of a mooring from a table of lines.

#### Scenario: Body held by the text
- **WHEN** a body is held at rest by the mooring that was made from a table of lines
- **THEN** it is pulled as by the lines themselves

### Requirement: Sea in pictures
The views of motions SHALL show the surface of the sea of the run, and the lines that hold bodies.

#### Scenario: Surface at a time
- **WHEN** a view shows a run with waves at some time
- **THEN** the drawn height at a place is that of the waves of the run at this place and time
