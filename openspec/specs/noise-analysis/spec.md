# noise-analysis Specification

## Purpose
Predicts output noise and shows which devices cause it.

## Requirements

### Requirement: Noise sources
The system SHALL support white, flicker and tabulated noise sources declared in models.

#### Scenario: Resistor noise
- **WHEN** a 1 kOhm resistor at 300 K is analysed
- **THEN** its voltage noise density is 4.07 nV/sqrt(Hz) within 0.5 percent

### Requirement: Output noise
Noise analysis SHALL report total output noise density over frequency and optionally input-referred noise.

#### Scenario: Filtered noise
- **WHEN** resistor noise passes through an RC low-pass filter
- **THEN** integrated output noise equals sqrt(kT/C) within 1 percent

### Requirement: Contribution breakdown
The system SHALL rank noise contributions by source.

#### Scenario: Dominant source
- **WHEN** an amplifier has one noisy input resistor
- **THEN** the report lists that resistor first
