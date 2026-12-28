# design-optimiser Specification

## Purpose
Finds the parameters with which a model reaches a goal best and keeps the limits that a user states, and explains the answer.

## Requirements

### Requirement: Best design
The system SHALL find values of chosen parameters, within their limits, that make a goal as small or as large as possible while all stated limits hold.

#### Scenario: Known optimum
- **WHEN** a published test problem with limits is solved
- **THEN** the design is within 1e-4 relative of the known one, and every limit holds within its tolerance

#### Scenario: Limit along a run
- **WHEN** a variable must stay below a value during the whole run
- **THEN** it does so between the recorded times too

### Requirement: Goals and limits
Goals and limits SHALL be the end, the largest or smallest value, the mean or the integral of a variable, or the time when it reaches a value. Rust and Python SHALL also accept a function of a finished run. If a model ends its run early, means and integrals SHALL go to that end.

#### Scenario: Time that never comes
- **WHEN** a goal is the time when a variable reaches a value, and it never does
- **THEN** the progress and the answer say so and give no number

### Requirement: Whole numbers and lists
The system SHALL accept parameters that are whole numbers and those chosen from a list of values or parts. It SHALL compute all combinations up to a number that the user can set, and SHALL say in the answer when it only searched among them.

#### Scenario: Gears with whole teeth
- **WHEN** the numbers of teeth of two gears are chosen for a ratio, with fewer combinations than that number
- **THEN** the answer is the best of all combinations

### Requirement: Several cases
The system SHALL find one design that keeps the limits in every case that the user states.

#### Scenario: Light and heavy load
- **WHEN** a drive has to hold a limit with two loads
- **THEN** the design holds it with both, and the answer names the case that decides

### Requirement: Two goals
The system SHALL compute designs of which none is better than another in both of two goals. The ends of the curve SHALL be the designs that are best for one goal and, among those, best for the other.

#### Scenario: Known compromise
- **WHEN** a problem with a known curve of compromises is solved
- **THEN** the designs lie on that curve within 1e-3 relative

### Requirement: Explained answers
The system SHALL say which limits decide the design, how strongly the goal reacts to each parameter, how many starts reached the answer, and why the search ended.

#### Scenario: No design
- **WHEN** no design keeps all limits
- **THEN** the system names limits that conflict and the design that comes closest

### Requirement: Repeatable answers
The system SHALL give identical answers for every number of threads, in every language and on the command line.

#### Scenario: One and many threads
- **WHEN** a search is done with 1, 4 and 16 threads
- **THEN** all designs are identical to the last bit
