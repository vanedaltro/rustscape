# Spec Delta

## Purpose

Speeds up studies of networks operating near a single frequency.

## ADDED Requirements

### Requirement: Nominal-frequency mode
The system SHALL simulate compatible networks as varying amplitudes and phases around a chosen frequency.

#### Scenario: Grid transient
- **WHEN** a balanced load step is run in both modes
- **THEN** amplitudes agree within 1 percent and the phasor run takes fewer steps

### Requirement: Compatibility check
The system SHALL refuse networks unsuited to this mode and explain why.

#### Scenario: Two frequencies
- **WHEN** a network has sources at 50 Hz and 60 Hz
- **THEN** the error lists both sources and their frequencies

#### Scenario: Switching converter
- **WHEN** a network contains a switching converter model
- **THEN** the error names it and suggests an averaged one
