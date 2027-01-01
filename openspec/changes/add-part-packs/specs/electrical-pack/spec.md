# Spec Delta

## Purpose

Adds the converters that supplies, chargers, drives and direct-voltage lines are built from.

## ADDED Requirements

### Requirement: Isolated converters
The pack SHALL provide a full bridge with shifted phases and a dual active bridge, each with an isolated output.

#### Scenario: Power of a dual active bridge
- **WHEN** the two bridges of a dual active bridge are shifted by a given share of half a period
- **THEN** the mean power agrees with its closed form within 1 percent, in both directions

#### Scenario: Lost share
- **WHEN** a full bridge with shifted phases feeds a load through a transformer with leakage
- **THEN** the output voltage is lower than the ratio and the shift say, by the closed form for the lost share within 2 percent

### Requirement: Resonant converters
The pack SHALL provide a resonant converter with two coils and a capacitor (LLC) whose frequency controls its output.

#### Scenario: Resonance
- **WHEN** it runs at the frequency at which the capacitor and the smaller coil resonate
- **THEN** its voltage ratio does not depend on the load, within 1 percent without losses

#### Scenario: Away from resonance
- **WHEN** it runs near that frequency, above or below
- **THEN** the ratio agrees with the approximation by the fundamental within the deviation that the documentation states

### Requirement: Thyristor converters
The pack SHALL provide bridges with six and twelve pulses that fire at an angle to the mains.

#### Scenario: Mean voltage
- **WHEN** a six-pulse bridge with a steady direct current fires at any angle from 0 to 150 degrees
- **THEN** its mean voltage agrees with the closed form, with the drop by commutation, within 1 percent

#### Scenario: Harmonics
- **WHEN** two bridges are fed by voltages that are 30 degrees apart
- **THEN** the harmonics 5 and 7 of the mains current vanish and 11 and 13 stay

### Requirement: Converters with many levels
The pack SHALL provide a modular multilevel converter with any number of cells in each arm, whose capacitors stay balanced.

#### Scenario: Ripple of the cells
- **WHEN** the converter feeds a steady load
- **THEN** the ripple of the energy in an arm agrees with its closed form within 3 percent

#### Scenario: Balance
- **WHEN** the cells of an arm start with different voltages
- **THEN** they come together and stay within the stated band

### Requirement: Energy of converters
Every converter SHALL pass the energy audit, and SHALL state its losses or that it has none.

#### Scenario: Steady run
- **WHEN** a converter has run for some periods in its steady state
- **THEN** the energy that entered is the energy that left plus the heat, within the tolerance of the run
