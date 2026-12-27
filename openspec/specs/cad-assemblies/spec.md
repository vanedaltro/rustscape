# cad-assemblies Specification

## Purpose
Turns assemblies of parts into mechanisms that move.

## Requirements

### Requirement: Mechanisms from assemblies
The system SHALL write a mechanism from an assembly, with one body for each use of a part, held at its place in the file, and the names of the file. A text SHALL have the parts of one STEP file only. Mass, centre and inertia SHALL come from the file each time the text is compiled, unless they are given by hand.

#### Scenario: Parts used twice
- **WHEN** an assembly has the same part in several places
- **THEN** each one is a body in its place, and the shape is read once

### Requirement: Joints
The system SHALL propose joints where the geometry suggests them, and SHALL use only those that the user states. What is ambiguous SHALL be said and not guessed.

#### Scenario: Pin in a hole
- **WHEN** a pin of one part is in a hole of another
- **THEN** a hinge about their common axis is proposed, with the reason

#### Scenario: Part without a joint
- **WHEN** a part has no joint and is not fixed
- **THEN** a message names it

### Requirement: Changed assemblies
The system SHALL read a changed assembly again and keep the joints, names, comments, masses and other changes of the user. What refers to a part elsewhere in the text SHALL follow the file or be reported.

#### Scenario: New part
- **WHEN** a part is added, one removed and one made longer
- **THEN** masses and places are new, joints of the other parts stay, and the message lists what changed

#### Scenario: Mass given by hand
- **WHEN** a part whose mass was given by hand is used once more in the new file
- **THEN** the new body has that mass too, and no other body changes its mass unless its shape changed

### Requirement: Same in every language
The system SHALL offer parts and assemblies in the command line, in Rust, C, C++, Python and Lua, and in the model editor.

#### Scenario: Arm from an assembly
- **WHEN** an arm is read from an assembly and driven by a motor in each of them
- **THEN** all results are identical

#### Scenario: Text in the way
- **WHEN** the command line would write over an existing text
- **THEN** it does so only if asked, and shows what changes

### Requirement: CAD files in the editor
The model editor SHALL show the parts of a CAD file, give frames at faces and edges that somebody chooses, and write the accepted joints into the text as one step for undo.

#### Scenario: From a file to the motion
- **WHEN** somebody opens an assembly in a browser, accepts its joints and runs it
- **THEN** the bodies move with their real shapes and the masses of the file

#### Scenario: Newer file
- **WHEN** a file with the name of another file of the model is opened
- **THEN** it takes the place of that one only after its changes were shown

#### Scenario: Damaged file
- **WHEN** a file is damaged or too large
- **THEN** a message says so, and the model stays as it is

#### Scenario: Link
- **WHEN** a model with CAD files is shared as a link
- **THEN** the editor says that the link cannot carry them
