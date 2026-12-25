# mode-charts Specification

## Purpose
Describes components with distinct operating regimes, such as friction, contact and switching devices.

## Requirements

### Requirement: Exclusive modes
Exactly one mode of each chart SHALL be active at any time, and only its equations apply.

#### Scenario: Switch opens
- **WHEN** a switch chart moves from closed to open
- **THEN** the open equations replace the closed equations at that instant

### Requirement: Initial mode
The initial mode SHALL be the first whose initial condition holds, or the first declared mode when none does; initial conditions may depend only on parameters.

#### Scenario: No initial condition
- **WHEN** a chart declares no initial condition
- **THEN** it starts in its first mode

#### Scenario: Transition true at start
- **WHEN** a transition out of the initial mode is already true during initialisation
- **THEN** the run starts in the mode it leads to

#### Scenario: Variable in an initial condition
- **WHEN** an initial condition refers to a variable
- **THEN** compilation fails and names it

### Requirement: Deterministic transitions
When several transitions are enabled together, the first declared SHALL be taken.

#### Scenario: Two enabled
- **WHEN** two transitions from the active mode become true at the same instant
- **THEN** the first declared one is taken in every run

### Requirement: Entry actions
Entry actions SHALL run once each time a mode is entered and update event variables from values just before entry.

#### Scenario: Counter on entry
- **WHEN** an entry action increments a counter and the mode is entered three times
- **THEN** the counter increases by three

### Requirement: State resets
A transition SHALL be able to pass through one intermediate mode that is active for a single event iteration.

#### Scenario: Ideal bounce
- **WHEN** a mass hits an ideal stop with restitution 0.6
- **THEN** it leaves at 0.6 times the impact speed after one event

#### Scenario: Trigger remains true
- **WHEN** the reset leaves its own trigger true
- **THEN** the run stops at the event limit and names the transition

### Requirement: Conserving impacts
The system SHALL optionally conserve through-variable impulses when a mode change forces an instantaneous state change.

#### Scenario: Clutch lock
- **WHEN** two inertias at different speeds lock with impulse handling on
- **THEN** total angular momentum is unchanged within 1e-9 relative

### Requirement: Observable modes
The active mode SHALL be available in results.

#### Scenario: Inspect mode
- **WHEN** a user requests a chart's mode
- **THEN** the results contain its value at every change
