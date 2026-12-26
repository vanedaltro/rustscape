# Spec Delta

## Purpose

Changes a model through its block diagram, while the text stays the only source.

## ADDED Requirements

### Requirement: Diagram from text
The system SHALL give the diagram of a component with its blocks, ports, connections, parameters and places, together with where each stands in the text.

#### Scenario: Every part has a block
- **WHEN** the diagram of any component of the library, the packages or the examples is made
- **THEN** each of its parts is one block, and each connection of the text is in the diagram

### Requirement: Changes through the diagram
The system SHALL add, remove, rename, move and turn blocks, add and remove connections, and set parameters, by changing only the lines of the text that concern them. What the diagram only shows, such as inherited parts, loops and parts under conditions, SHALL be refused with the reason.

#### Scenario: Comments stay
- **WHEN** a block is added to and removed from a text with comments
- **THEN** the text is the same as before, character by character

#### Scenario: Random changes
- **WHEN** a long random series of permitted changes is made
- **THEN** after each one the text has no syntax errors, and its diagram shows exactly the change

#### Scenario: Ports that do not fit
- **WHEN** a connection between ports of different domains is tried
- **THEN** it is refused with both domains named, and the text does not change

### Requirement: Undo
Each change through the diagram SHALL be one step that undo takes back, in the same order as changes of the text.

#### Scenario: Mixed steps
- **WHEN** changes in the text and in the diagram alternate and all are undone
- **THEN** the first text is there again
