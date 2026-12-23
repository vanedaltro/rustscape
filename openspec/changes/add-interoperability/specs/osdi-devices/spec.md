# Spec Delta

## Purpose

Uses compact device models already compiled to the open device interface.

## ADDED Requirements

### Requirement: Load compiled models
The system SHALL load device libraries for the interface versions it lists and expose their parameters and terminals.

#### Scenario: Unsupported version
- **WHEN** a library uses an unlisted interface version
- **THEN** loading fails and reports found and supported versions

### Requirement: Explicit trust
Native libraries SHALL be loaded only when the user names them explicitly.

#### Scenario: Library in project folder
- **WHEN** a project contains a library that no configuration names
- **THEN** it is not loaded
