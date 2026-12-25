# Spec Delta

## Purpose

Lets every user describe a mechanism, not only those who write Rust.

## ADDED Requirements

### Requirement: Mechanisms in text
The system SHALL read bodies, joints, constraints, ports and sensors from text in a documented language.

#### Scenario: Same arm
- **WHEN** an arm is written in text and built in Rust
- **THEN** both give the same results

#### Scenario: Mistake
- **WHEN** a joint names a body that does not exist
- **THEN** the error shows the place in the file and the known names

### Requirement: Every language
Mechanisms in text SHALL be usable from the command line, C, C++, Python and Lua.

#### Scenario: Python
- **WHEN** a Python program loads a mechanism with a motor from the library
- **THEN** it runs without any Rust code

### Requirement: Constraints between joints
The system SHALL offer screws, racks, belts or cables, and points that follow a curve.

#### Scenario: Lead screw
- **WHEN** a nut is driven by a screw without friction
- **THEN** the work at the screw equals that at the nut

### Requirement: Driven joints
A joint SHALL be able to follow a given motion and report the effort that this needs.

#### Scenario: Inverse dynamics
- **WHEN** an arm follows a known motion
- **THEN** the efforts agree with inverse dynamics

### Requirement: Tyres in space
The system SHALL model tyres whose forces come from measured coefficients.

#### Scenario: Steady cornering
- **WHEN** a car drives a circle at constant speed
- **THEN** the side forces of its tyres sum to its mass times its acceleration towards the centre
