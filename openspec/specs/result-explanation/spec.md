# result-explanation Specification

## Purpose
Explains values, changes and slow stretches of a finished run by the parts, equations and events that caused them.

## Requirements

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

#### Scenario: Input that causes an event
- **WHEN** an input crosses a limit in the span and the event changes the variable
- **THEN** the change counts for the input

#### Scenario: States that were changing before
- **WHEN** a state was already changing when the span began
- **THEN** it is a cause of its own, and the sum still holds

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

### Requirement: Questions without an answer
The system SHALL refuse a question with a message that says why, and SHALL NOT give an answer for another run, if the run cannot be repeated exactly, if the record of the span would need too much memory, or if the model is of a kind without explanations.

#### Scenario: Function that does not repeat
- **WHEN** a function of the program gives another result for the same arguments in the second run
- **THEN** the answer is the error `cannot-repeat`

#### Scenario: Span with too many steps
- **WHEN** the record of a span needs more memory than its limit
- **THEN** the answer is the error `too-large`, and later questions still work

### Requirement: Questions at the curves
The model editor SHALL offer an explanation at a moment or a span that the user chooses in a curve, and SHALL show its parts in the diagram and its places in the text.

#### Scenario: Follow a cause
- **WHEN** the user chooses a cause that is a variable
- **THEN** the editor explains that variable at the same moment or span

#### Scenario: Change after an answer
- **WHEN** the text or the results change while an answer is shown
- **THEN** the answer and its marks in the diagram go away

#### Scenario: Nobody asks
- **WHEN** a user runs models without a question
- **THEN** the page does not load the engine for explanations
