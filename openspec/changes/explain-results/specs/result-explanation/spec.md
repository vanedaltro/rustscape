# Spec Delta

## Purpose

Explains values, changes and slow stretches of a finished run by the parts, equations and events that caused them.

## ADDED Requirements

### Requirement: Value at a moment
The system SHALL explain the value of a variable at a moment of a run by the terms of the equation that determines it, with their values, their parts and their places in the text.

#### Scenario: Current into a node
- **WHEN** a user asks why the current of a source is 3 A
- **THEN** the answer names the parts that take it, and their currents add up to 3 A within the tolerance of the run

#### Scenario: Variables that determine each other
- **WHEN** the variable belongs to a group of equations that are solved together
- **THEN** the answer names the group and says that it has no order

### Requirement: Change over a span
The system SHALL explain the change of a variable between two moments by the contributions of states, inputs and events, the largest first. The contributions and a stated remainder SHALL add up to the change.

#### Scenario: Two known causes
- **WHEN** a linear model has two inputs whose shares of a change have closed forms
- **THEN** each share is within 1e-3 relative of its closed form

#### Scenario: Spike after a switch
- **WHEN** opening a switch causes a spike in a voltage
- **THEN** the first cause is that event, with the condition, the part and the place in the text

#### Scenario: Large remainder
- **WHEN** more than a tenth of the change is not explained
- **THEN** the answer says so before the causes

### Requirement: Slow stretches
The system SHALL say for a span of time which variables limited the steps, which events came again and again, and which parts made the solver repeat its work.

#### Scenario: Chattering valve
- **WHEN** a valve opens and closes many times within a second
- **THEN** the answer for that second names the valve and its conditions, and not parts that were slow at other times

### Requirement: Ordinary runs
Questions SHALL NOT change results, and runs without questions SHALL NOT become slower for them.

#### Scenario: Question after a run
- **WHEN** a user asks about a run whose inputs changed while it went on
- **THEN** the answer belongs to exactly that run, and its results stay as they are

### Requirement: Questions at the curves
The model editor SHALL offer an explanation at a moment or a span that the user chooses in a curve, and SHALL show its parts in the diagram and its places in the text.

#### Scenario: Follow a cause
- **WHEN** the user chooses a cause that is a variable
- **THEN** the editor explains that variable at the same moment or span
