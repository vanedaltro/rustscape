# Spec Delta

## Purpose

Helps users find why a model fails or runs slowly.

## ADDED Requirements

### Requirement: Initialisation explanation
The system SHALL explain failed initialisation by naming conflicting targets, equations and components.

#### Scenario: Contradictory targets
- **WHEN** three high-priority targets cannot all hold
- **THEN** the explanation lists those three and the equations linking them

### Requirement: Performance profile
The system SHALL attribute steps, events and iterations to components.

#### Scenario: Chattering valve
- **WHEN** a valve causes most events
- **THEN** the profile ranks it first and gives the triggering condition
