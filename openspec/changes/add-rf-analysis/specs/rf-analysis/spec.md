# Spec Delta

## Purpose

Analyses electrical models as radio-frequency circuits, with waves at ports, lines and periodic steady states.

## ADDED Requirements

### Requirement: S-parameters
The system SHALL compute the S-parameters between the ports of a model over frequency, for the reference impedance that each port states. They are ratios of Kurokawa power waves.

#### Scenario: Matched attenuator
- **WHEN** a resistive attenuator of 10 dB for 50 ohms is analysed between ports of 50 ohms
- **THEN** its transmission is -10 dB within 0.001 dB, and its reflection is below -80 dB

### Requirement: Noise figure
The system SHALL compute the noise figure between two ports at the reference temperature of 290 K. It SHALL name each part that amplifies or has losses but states no noise.

#### Scenario: Warm attenuator
- **WHEN** a matched attenuator of 10 dB has a temperature of 290 K
- **THEN** its noise figure is 10 dB within 0.01 dB

### Requirement: Touchstone files
The system SHALL write S-parameters as Touchstone files and SHALL read such files as parts of a model. It SHALL name the line of what it cannot read.

#### Scenario: Write and read
- **WHEN** S-parameters are written and the file is used as a part between the same ports
- **THEN** the S-parameters at the frequencies of the file are the same within the digits of the file

#### Scenario: File that no real part can have
- **WHEN** a model for runs over time is made from a file that is not passive
- **THEN** the system refuses it and names a frequency where it gives out power

### Requirement: Files beyond their frequencies
The system SHALL warn when it computes a value between the frequencies of a file, and SHALL refuse frequencies beyond them unless the user asks for the value at the end.

#### Scenario: Above the last frequency
- **WHEN** a model with a file up to 6 GHz is analysed at 7 GHz without further options
- **THEN** the system refuses it and names the frequency

### Requirement: Transmission lines
The system SHALL provide transmission lines with and without losses for analyses over frequency and over time.

#### Scenario: Quarter of a wave
- **WHEN** a line without losses of 50 ohms and a quarter of a wave ends in 100 ohms
- **THEN** its input impedance is 25 ohms within 0.01 percent

#### Scenario: Reflection over time
- **WHEN** a step reaches the open end of a matched line
- **THEN** the reflected step arrives at the source after twice the delay of the line

### Requirement: Lines with losses over time
A line with losses in a run over time SHALL be causal and passive, and its S-parameters SHALL be within a stated error of the exact ones up to a stated frequency. A line for which this is not possible SHALL be refused with the reason.

#### Scenario: Pulse through a line with skin effect
- **WHEN** a pulse passes a line with skin effect
- **THEN** the voltage at its end agrees with the one computed from the exact S-parameters within the stated error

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

#### Scenario: Model that can end its run
- **WHEN** a model can end its own run
- **THEN** the state has a warning that names this

### Requirement: Optional part
The methods for periodic steady states SHALL be a feature that can be left out. It is on by default in the command line and the bindings, and off in the Rust crate. The engines of the pages and the crate for real time SHALL NOT contain it unless a page asks for it.

#### Scenario: Program without the methods
- **WHEN** a program that was built without them is asked for a periodic steady state
- **THEN** it refuses with the code `not-in-this-build`

#### Scenario: Editor without radio circuits
- **WHEN** a user opens the model editor and runs a model over time
- **THEN** the file with these methods is not loaded

### Requirement: Radio circuits in the model editor
The model editor SHALL show S-parameters as curves and on a Smith chart, and the spectra of periodic steady states, with the same numbers as the command line.

#### Scenario: Marker on the Smith chart
- **WHEN** a user moves the marker to a frequency
- **THEN** the reflection, the impedance and the standing wave ratio at this frequency are shown

#### Scenario: Noise figure without two ports
- **WHEN** a noise figure is asked for a circuit that does not have two ports
- **THEN** the view says that it needs two ports
