# Spec Delta

## Purpose

Provides parts for drives beyond vehicles.

## ADDED Requirements

### Requirement: Gears and couplings
The pack SHALL provide worm gears, lead screws, harmonic drives, cone clutches, torque converters and universal joints.

#### Scenario: Self-locking
- **WHEN** a worm gear with more friction than its lead is driven from the wheel
- **THEN** it does not turn

### Requirement: Loads
The pack SHALL provide propellers, fans, winches and conveyors.

#### Scenario: Propeller
- **WHEN** a propeller turns twice as fast at the same advance ratio
- **THEN** thrust is four times and torque is four times as large
