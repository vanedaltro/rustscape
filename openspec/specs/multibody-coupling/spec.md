# multibody-coupling Specification

## Purpose
Connects three-dimensional mechanisms with actuators, controls and external descriptions.

## Requirements

### Requirement: Actuated joints
Joints SHALL expose one-dimensional mechanical ports that connect to library components.

#### Scenario: Motor on a joint
- **WHEN** an electric motor drives a robot joint
- **THEN** reaction torque acts on both bodies and power balances

### Requirement: Robot import
The system SHALL import URDF descriptions with bodies, joints, limits and inertias.

#### Scenario: Unsupported element
- **WHEN** a file contains an unsupported element
- **THEN** a warning names it and the rest is imported

### Requirement: Motion export
The system SHALL export motion in an open format viewable in standard tools.

#### Scenario: View motion
- **WHEN** a simulated arm is exported
- **THEN** a glTF viewer shows its motion at the right speed
