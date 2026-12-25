# Spec Delta

## Purpose

Covers what a small robot or an electronic device is built from.

## ADDED Requirements

### Requirement: Small motors
The pack SHALL provide brushless motors with position sensors, stepper motors and position servos.

#### Scenario: Lost steps
- **WHEN** a stepper motor is loaded above its pull-out torque
- **THEN** it loses steps, and its angle shows this

### Requirement: Drivers and protection
The pack SHALL provide bridges for motors, relays, fuses and protection against surges.

#### Scenario: Fuse
- **WHEN** a current above the rating flows for longer than the melting curve permits
- **THEN** the fuse opens and stays open

### Requirement: Sensors
The pack SHALL provide sensors for position, speed, current, temperature, light and acceleration with their limits in resolution and time.

#### Scenario: Encoder
- **WHEN** a shaft turns once
- **THEN** an encoder with 100 lines gives 400 edges, and the direction is right
