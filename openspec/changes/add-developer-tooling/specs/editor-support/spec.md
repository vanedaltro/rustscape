# Spec Delta

## Purpose

Gives modellers immediate feedback and navigation in their editor.

## ADDED Requirements

### Requirement: Live diagnostics
The editor service SHALL report syntax, unit and structural errors without a simulation run.

#### Scenario: Unit mistake
- **WHEN** a user types an equation with mismatched units
- **THEN** the error appears at the expression and shows both units

### Requirement: Navigation and rename
The service SHALL support go-to-definition, find references and rename across files and languages.

#### Scenario: Rename a parameter
- **WHEN** a parameter used in three files is renamed
- **THEN** every reference changes and the project still compiles

### Requirement: Responsive editing
Diagnostics SHALL update within 100 ms at the median on a 1,000-file project on the reference machine.

#### Scenario: Single edit
- **WHEN** one equation changes
- **THEN** updated diagnostics meet the target
