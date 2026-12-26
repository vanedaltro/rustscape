# time-integration Specification

## Purpose
Advances compiled models in time accurately and robustly, including stiff systems and systems with discontinuities.

## Requirements

### Requirement: Implicit integration
The simulator SHALL integrate stiff differential-algebraic systems with an adaptive implicit method controlled by relative and absolute tolerances.

#### Scenario: RC charging
- **WHEN** an RC circuit with a 1 s time constant is simulated for 5 s at relative tolerance 1e-6
- **THEN** the voltage stays within 1e-5 relative of the closed-form solution

### Requirement: Selectable methods
The user SHALL be able to select variable-order BDF, trapezoidal or backward Euler integration.

#### Scenario: Undamped oscillator
- **WHEN** an ideal LC circuit is run with the trapezoidal method at a fixed 1/1000 period step for 100 periods
- **THEN** amplitude changes by less than 0.1 percent

### Requirement: Event location
The simulator SHALL locate zero crossings within a configurable time tolerance and restart from a consistent state. A step of a fixed length with an event in it SHALL end at the event.

#### Scenario: Bouncing ball
- **WHEN** a ball is dropped from a known height
- **THEN** the first impact time is within 1e-9 s of the closed form

#### Scenario: Suppressed crossing
- **WHEN** a condition is marked as not generating crossings
- **THEN** the simulator does not stop at it

#### Scenario: Edge shorter than a fixed step
- **WHEN** a source has an edge that is much shorter than the fixed step
- **THEN** the result after the edge agrees with the closed form within the error of the method

### Requirement: Interactive control
The simulator SHALL support advancing to a given time, changing inputs between advances, and cancelling a run.

#### Scenario: Cancelled run
- **WHEN** a host cancels a long simulation from another thread
- **THEN** the run stops within one solver step and results so far remain readable

### Requirement: Variable scaling
The solver SHALL scale each variable by a nominal value taken from the variable itself, else a model-wide table by unit, else one derived from base dimensions.

#### Scenario: Microvolt and megawatt
- **WHEN** a model mixes signals near 1e-6 and 1e6 with suitable nominal values
- **THEN** both meet the relative tolerance

#### Scenario: Inspect the source
- **WHEN** a user asks for the scaling of a variable
- **THEN** its nominal value and where it came from are shown

### Requirement: Input derivatives
When a model needs the derivative of an input, the user SHALL be able to supply it, request filtering, or declare the input piecewise constant.

#### Scenario: Derivative not provided
- **WHEN** the derivative of an input is needed and no option is chosen
- **THEN** compilation names the input and lists the options

### Requirement: State snapshots
The simulator SHALL save and restore its complete state.

#### Scenario: Resume
- **WHEN** a run is saved halfway, restored and completed
- **THEN** its results match an uninterrupted run within solver tolerance

### Requirement: Explainable failure
On failure to converge the simulator SHALL report the time and the variables and components contributing most to the failure.

#### Scenario: Step size underflow
- **WHEN** the step size reaches its minimum
- **THEN** the error names the worst variables by hierarchical name

### Requirement: Independent simulations
Multiple simulations of one compiled model SHALL be able to run concurrently without affecting each other.

#### Scenario: Parallel sweep
- **WHEN** eight simulations with different parameters run on eight threads
- **THEN** each matches its single-threaded result exactly
