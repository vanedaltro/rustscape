# multibody-mechanics Specification

## Purpose
Simulates linkages, vehicles and robots made of rigid bodies in three dimensions.

## Requirements

### Requirement: Bodies and joints
The system SHALL model rigid bodies connected by joints with limits, stiffness, damping and friction.

#### Scenario: Double pendulum
- **WHEN** an undamped double pendulum runs for 100 s
- **THEN** total energy changes by less than 1e-6 relative

### Requirement: Closed mechanisms
The system SHALL support kinematic loops and report redundant constraints.

#### Scenario: Four-bar linkage
- **WHEN** a planar four-bar is assembled from three-dimensional joints
- **THEN** it moves with one degree of freedom and the redundancy is reported

### Requirement: Contact
The system SHALL model contact with friction between supported shapes.

#### Scenario: Block on slope
- **WHEN** friction exceeds the slope's requirement
- **THEN** the block creeps less than 1 mm in 10 s

#### Scenario: Order of the bodies
- **WHEN** the two bodies of a contact are named in the other order
- **THEN** the forces on both stay the same

#### Scenario: Bounces that can add energy
- **WHEN** two solids touch with so little braking that a bounce can add energy
- **THEN** a warning names the contact and the parameter

### Requirement: Assembly
The system SHALL find a valid assembled position from approximate joint targets, or report which joints cannot be satisfied.

#### Scenario: Impossible assembly
- **WHEN** link lengths cannot close the loop
- **THEN** the error names the joint and remaining gap
