# cad-geometry Specification

## Purpose
Uses parts as they come from CAD programs, with their shapes, masses and places.

## Requirements

### Requirement: Parts from STEP
The system SHALL read solids from STEP files of AP203, AP214 and AP242 with their names, colours and units.

#### Scenario: Files of several programs
- **WHEN** the public test files of at least three CAD programs are read
- **THEN** each solid is closed, and its volume agrees with that of another program within 0.1 percent

#### Scenario: Unknown surface
- **WHEN** a file has a surface that cannot be read
- **THEN** an error names the part and the surface, and nothing is left out silently

#### Scenario: Shapes that are no solids
- **WHEN** a file has sheets or wires beside its solids
- **THEN** they are left out with a warning each

#### Scenario: Broken file
- **WHEN** a damaged or very large file is read
- **THEN** an error follows within the limits of time and memory

### Requirement: Mass of parts
The system SHALL compute mass, centre and inertia of a part from a density or a total mass, and accept values given by hand.

#### Scenario: Known solids
- **WHEN** a block, cylinder, cone, sphere and torus with a density are read
- **THEN** mass, centre and inertia agree with the closed forms within 0.01 percent

### Requirement: Frames on features
The system SHALL place frames at the centre of a face or circle, along the axis of a cylinder or edge, and at points.

#### Scenario: New export
- **WHEN** a part is exported again with other numbers inside the file, but the same shape
- **THEN** its frames stay where they were

#### Scenario: Feature gone
- **WHEN** the feature of a frame no longer exists
- **THEN** an error names the frame and the nearest features of its kind
