# Spec Delta

## Purpose

Analyses electrical models as radio-frequency circuits, with waves at ports, lines and periodic steady states.

## ADDED Requirements

### Requirement: S-parameters
The system SHALL compute the S-parameters between the ports of a model over frequency, for the reference impedance that each port states.

#### Scenario: Matched attenuator
- **WHEN** a resistive attenuator of 10 dB for 50 ohms is analysed between ports of 50 ohms
- **THEN** its transmission is -10 dB within 0.001 dB, and its reflection is below -80 dB

### Requirement: Noise figure
The system SHALL compute the noise figure between two ports at the reference temperature of 290 K.

#### Scenario: Warm attenuator
- **WHEN** a matched attenuator of 10 dB has a temperature of 290 K
- **THEN** its noise figure is 10 dB within 0.01 dB

### Requirement: Touchstone files
The system SHALL write S-parameters as Touchstone files and SHALL read such files as parts of a model. It SHALL name the line of what it cannot read.

#### Scenario: Write and read
- **WHEN** S-parameters are written and the file is used as a part between the same ports
- **THEN** the S-parameters at the frequencies of the file are the same within the digits of the file

#### Scenario: File that no real part can have
- **WHEN** a file that is not passive is used in a run over time
- **THEN** the system refuses it and names a frequency where it gives out power

### Requirement: Transmission lines
The system SHALL provide transmission lines with and without losses for analyses over frequency and over time.

#### Scenario: Quarter of a wave
- **WHEN** a line without losses of 50 ohms and a quarter of a wave ends in 100 ohms
- **THEN** its input impedance is 25 ohms within 0.01 percent

#### Scenario: Reflection over time
- **WHEN** a step reaches the open end of a matched line
- **THEN** the reflected step arrives at the source after twice the delay of the line

### Requirement: Periodic steady state
The system SHALL find the steady state of circuits driven with one or two tones, without a run over the time that they need to settle.

#### Scenario: Diode mixer
- **WHEN** a diode mixer is driven with two tones
- **THEN** the level at the difference of both frequencies agrees with a settled run over time within 0.1 dB

### Requirement: Limits are named
The system SHALL refuse a periodic steady state for models whose equations do not permit it, and SHALL name the part and the reason.

#### Scenario: Digital part
- **WHEN** the model has a digital counter
- **THEN** no result is given, and the message names the counter

### Requirement: Optional part
The methods for periodic steady states SHALL be optional, and programs and pages that do not use them SHALL NOT contain or load them.

#### Scenario: Editor without radio circuits
- **WHEN** a user opens the model editor and runs a model over time
- **THEN** the file with these methods is not loaded
