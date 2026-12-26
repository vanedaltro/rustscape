# Spec Delta

## Purpose

Turns assemblies of parts into mechanisms that move.

## ADDED Requirements

### Requirement: Mechanisms from assemblies
The system SHALL write a mechanism from an assembly, with one body for each group of fixed parts, their places, and the names of the file.

#### Scenario: Parts used twice
- **WHEN** an assembly has the same part in several places
- **THEN** each one is a body in its place, and the shape is read once

### Requirement: Joints
The system SHALL propose joints where the geometry suggests them, and SHALL use only those that the user states.

#### Scenario: Pin in a hole
- **WHEN** a pin of one part is in a hole of another
- **THEN** a hinge about their common axis is proposed, with the reason

#### Scenario: Part without a joint
- **WHEN** a part has no joint and is not fixed
- **THEN** a message names it

### Requirement: Changed assemblies
The system SHALL read a changed assembly again and keep the joints, settings and changes of the user.

#### Scenario: New part
- **WHEN** a part is added, one removed and one made longer
- **THEN** masses and places are new, joints of the other parts stay, and the message lists what changed

### Requirement: Same in every language
The system SHALL offer parts and assemblies in the command line, in Rust, C, C++, Python and Lua, and in the model editor.

#### Scenario: Arm from an assembly
- **WHEN** an arm is read from an assembly and driven by a motor in each of them
- **THEN** all results are identical
