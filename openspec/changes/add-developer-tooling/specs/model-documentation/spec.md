# Spec Delta

## Purpose

Keeps model documentation accurate by generating it from source.

## ADDED Requirements

### Requirement: Reference pages
The system SHALL generate pages listing ports, parameters, units, equations and descriptions for each public component.

#### Scenario: Changed default
- **WHEN** a default value changes and documentation is regenerated
- **THEN** the page shows the new value and unit

### Requirement: Diagrams
The system SHALL draw a component's internal network as a scalable image.

#### Scenario: Composite
- **WHEN** a composite component is documented
- **THEN** its diagram shows children and connections by domain
