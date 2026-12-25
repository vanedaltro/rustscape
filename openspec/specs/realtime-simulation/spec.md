# realtime-simulation Specification

## Purpose
Runs models against a deadline, with cost per step known in advance.

## Requirements

### Requirement: Bounded steps
In fixed-cost mode each step SHALL perform no more than the configured number of iterations and allocate no memory.

#### Scenario: Impact at fixed cost
- **WHEN** a state reset occurs with impulse handling enabled
- **THEN** impulse iterations stay within their own configured limit

#### Scenario: Difficult step
- **WHEN** the iteration limit is reached before convergence
- **THEN** the step finishes with a status flag and residual size

### Requirement: Fixed-step methods
Real-time mode SHALL offer backward Euler and trapezoidal methods with a constant step.

#### Scenario: Stiff model
- **WHEN** a stiff circuit runs with a step far larger than its fastest time constant using backward Euler
- **THEN** the solution stays bounded

### Requirement: Partitioned solving
The system SHALL optionally split a model into smaller coupled systems and report the partitions.

#### Scenario: Unsuitable network
- **WHEN** a network cannot be split
- **THEN** the system says why and uses one partition

### Requirement: Settings guidance
The system SHALL recommend a step size and iteration count for a requested accuracy.

#### Scenario: Recommended settings
- **WHEN** a user applies the recommendation for 1 percent error
- **THEN** error against the variable-step result is at most 1 percent
