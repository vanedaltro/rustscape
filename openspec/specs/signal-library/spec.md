# signal-library Specification

## Purpose
Provides directed calculations for control and measurement, with units checked end to end.

## Requirements

### Requirement: Directed signals
Signals SHALL flow from one output to one or more inputs, and only one output may drive an input.

#### Scenario: Two drivers
- **WHEN** two outputs are connected to one input
- **THEN** compilation fails and names both outputs

### Requirement: Unit propagation
Signal blocks SHALL carry and check units.

#### Scenario: Gain with units
- **WHEN** a voltage passes through a gain in `A/V`
- **THEN** the output has units of current

### Requirement: Block coverage
The library SHALL provide arithmetic, nonlinear, logic, lookup, linear dynamic, discrete-time, delay and source blocks.

#### Scenario: Closed-loop control
- **WHEN** a PI controller is assembled from library blocks
- **THEN** it regulates a plant model without custom code

### Requirement: Sampled behaviour
Discrete blocks SHALL update only at their sample instants.

#### Scenario: Two rates
- **WHEN** blocks sample at 1 ms and 10 ms
- **THEN** each updates at its own rate and coincident instants resolve deterministically
