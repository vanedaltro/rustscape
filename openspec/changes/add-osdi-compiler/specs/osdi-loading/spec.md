# Spec Delta

## Purpose

Uses compact models that a compiler has translated into libraries.

## ADDED Requirements

### Requirement: Versions of the interface
The system SHALL load libraries in version 0.3, 0.4 and 0.5 of OSDI, and SHALL refuse others with the version that was found.

#### Scenario: Unmodified libraries
- **WHEN** a diode and PSP are compiled by OpenVAF in each version and loaded without a change
- **THEN** their results agree with those of the source text in rustscape

### Requirement: Noise from tables
The system SHALL count noise that a model gives as a table over the frequency.

#### Scenario: Table
- **WHEN** a compiled model has a source of noise from a table
- **THEN** the noise at the output agrees with that of the source text
