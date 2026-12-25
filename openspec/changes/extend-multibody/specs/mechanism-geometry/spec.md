# Spec Delta

## Purpose

Uses the shapes of real parts for mass, contact and pictures.

## ADDED Requirements

### Requirement: Meshes
The system SHALL read meshes in STL, OBJ and glTF, also those that a URDF names, and compute mass properties from a density.

#### Scenario: Known solid
- **WHEN** a mesh of a block with a density is read
- **THEN** mass, centre and inertia agree with the closed form

#### Scenario: Open mesh
- **WHEN** a mesh is not closed
- **THEN** an error says so and where

### Requirement: Contact of convex shapes
All pairs of blocks, cylinders, spheres, capsules and convex hulls SHALL be able to touch with friction.

#### Scenario: Stack
- **WHEN** a block lies on another one on a slope that friction can hold
- **THEN** neither slides and the forces balance the weight

### Requirement: Viewer
The system SHALL write a run as one page that shows the motion in a browser without a network.

#### Scenario: Offline
- **WHEN** the page is opened without a network
- **THEN** the mechanism moves, can be turned, and time can be chosen
