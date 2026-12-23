# Spec Delta

## Purpose

Simulates analog and digital behaviour together with exact ordering at their boundary.

## ADDED Requirements

### Requirement: Synchronised time
Analog and digital parts SHALL exchange events at the correct simulated time regardless of analog step size.

#### Scenario: Comparator to flip-flop
- **WHEN** an analog crossing clocks a flip-flop
- **THEN** it samples at the crossing time within the declared tolerance

#### Scenario: Digital event inside an analog step
- **WHEN** a digital event occurs within a tentative analog step
- **THEN** the analog solution is recomputed up to that event

### Requirement: Real-valued nets
The system SHALL support nets that carry real values between digital processes.

#### Scenario: Behavioural converter
- **WHEN** a digital process drives a real-valued net
- **THEN** other processes read the value without an analog solve

### Requirement: Automatic interface insertion
When disciplines meet across the analog-digital boundary the system SHALL insert the converter chosen by the active connect rules.

#### Scenario: Logic output to resistor
- **WHEN** a logic output drives an analog resistor
- **THEN** a converter supplies the configured voltage levels and output resistance

#### Scenario: No matching rule
- **WHEN** no rule covers a connection
- **THEN** elaboration fails and names both disciplines and nets

### Requirement: Insertion report
The system SHALL list every automatically inserted converter and the rule that selected it.

#### Scenario: Inspect converters
- **WHEN** a user requests the report
- **THEN** each inserted converter appears with its nets and parameters

### Requirement: Cross-context access
Analog code SHALL be able to read digital values and digital code to read analog values, as the standard permits.

#### Scenario: Unknown value read in analog code
- **WHEN** analog code uses an unknown digital value arithmetically
- **THEN** a diagnostic reports the net and time
