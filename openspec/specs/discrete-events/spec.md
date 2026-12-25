# discrete-events Specification

## Purpose
Defines exactly what happens at an instant, so switching models are repeatable and independent of solver step size.

## Requirements

### Requirement: Event variables
Event variables SHALL hold their value between events and change only through event updates.

#### Scenario: Sample and hold
- **WHEN** an input is sampled on a rising edge
- **THEN** the output is constant until the next rising edge

### Requirement: Edge detection
An edge condition SHALL trigger only when its condition changes from false to true.

#### Scenario: Condition stays true
- **WHEN** a condition remains true for one second
- **THEN** exactly one event occurs

#### Scenario: Suppressed crossing in an event condition
- **WHEN** an event condition contains an expression marked as not generating crossings
- **THEN** the event is still located, because event conditions always generate crossings

### Requirement: Start event
The system SHALL provide an event that fires once, after continuous variables are initialised and before time advances.

#### Scenario: Initial sample
- **WHEN** a held value is set from an input by the start event
- **THEN** it holds the input's initial value until the next event

### Requirement: Prioritised clauses
When several branches of one event clause trigger together, only the first declared branch SHALL run.

#### Scenario: Reset over count
- **WHEN** reset and count conditions trigger at the same instant and reset is declared first
- **THEN** only the reset is applied

### Requirement: Simultaneous updates
Updates in one event SHALL read values from before the event and take effect together.

#### Scenario: Swap
- **WHEN** an event assigns `a = b` and `b = a`
- **THEN** the two values are exchanged

### Requirement: Event iteration limit
The system SHALL stop with a diagnostic when events at one instant exceed a configurable limit.

#### Scenario: Endless switching
- **WHEN** two conditions repeatedly trigger each other
- **THEN** the run stops and lists both conditions and the time

### Requirement: Conflicting updates
The compiler SHALL reject independent event clauses that update the same variable.

#### Scenario: Two writers
- **WHEN** two separate clauses assign one event variable
- **THEN** compilation fails and shows both locations

### Requirement: Running integrals
The system SHALL support integrals from the start of simulation or over a fixed trailing window, treating values before the start as zero.

#### Scenario: Moving average
- **WHEN** a constant input of 2 is averaged over a 1 s window
- **THEN** the result rises linearly to 2 at 1 s and stays there

### Requirement: Time delays
The system SHALL support constant and time-varying delays with a user-defined history.

#### Scenario: Before the delay elapses
- **WHEN** time since start is less than the delay
- **THEN** the history value is returned

#### Scenario: Delay over maximum
- **WHEN** a varying delay exceeds its declared maximum
- **THEN** simulation stops and reports the delay and the maximum
