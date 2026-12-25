# verilog-a Specification

## Purpose
Runs analog models written in the industry-standard language, from simple behavioural blocks to published compact models.

## Requirements

### Requirement: Analog subset
The system SHALL compile modules written in the analog subset of Verilog-AMS 2023, subject to a published clause-by-clause coverage table.

#### Scenario: Behavioural resistor
- **WHEN** a module contributes current proportional to branch voltage
- **THEN** it simulates as a resistor

#### Scenario: Digital construct
- **WHEN** an analog-only compile meets a digital block
- **THEN** an error says the construct needs mixed-signal mode

### Requirement: Contributions
Multiple contributions to one branch in a single evaluation SHALL accumulate, and a branch may switch between potential and flow sources.

#### Scenario: Parallel terms
- **WHEN** a resistive and a capacitive current are contributed to one branch
- **THEN** branch current is their sum

#### Scenario: Relay
- **WHEN** a condition selects a zero-potential or zero-flow contribution
- **THEN** the branch acts as a closed or open switch

### Requirement: Analog operators
The system SHALL support differentiation, integration, delay, transition, slew, Laplace and Z-transform operators with per-instance history.

#### Scenario: Transition filter
- **WHEN** a logic-like value passes through a 1 ns transition
- **THEN** the output ramps without a discontinuity

#### Scenario: Operator in a disallowed place
- **WHEN** a stateful operator appears inside a run-time conditional where the standard forbids it
- **THEN** compilation fails with the location

### Requirement: Analog events
The system SHALL support crossing, threshold, timer and simulation-boundary events.

#### Scenario: Rising crossing
- **WHEN** a rising crossing is watched on a 1 kHz sine
- **THEN** it triggers once per cycle within the given time tolerance

### Requirement: Parameter checks
Parameter ranges and exclusions SHALL be enforced for each instance.

#### Scenario: Excluded value
- **WHEN** an instance sets an excluded value
- **THEN** the error names the instance, parameter and permitted range

### Requirement: Solution unaffected by limiting
Convergence aids SHALL NOT change a converged solution.

#### Scenario: With and without limiting
- **WHEN** a diode circuit converges both ways
- **THEN** both solutions agree within solver tolerance
