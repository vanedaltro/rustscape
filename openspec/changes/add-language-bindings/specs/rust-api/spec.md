# Spec Delta

## Purpose

Gives Rust programs safe, documented access to the full engine.

## ADDED Requirements

### Requirement: Complete workflow
The Rust API SHALL support loading or building a model, compiling it, running it and reading results.

#### Scenario: Load and run
- **WHEN** a program loads a `.scape` file and simulates it
- **THEN** it obtains results by variable name

### Requirement: Compatibility policy
Public Rust interfaces SHALL follow semantic versioning.

#### Scenario: Breaking change
- **WHEN** a public signature changes incompatibly in a minor release
- **THEN** the release check fails

### Requirement: Safe use
Safe Rust code SHALL NOT be able to cause undefined behaviour through the public API.

#### Scenario: Shared compiled model
- **WHEN** several threads share one compiled model
- **THEN** the program compiles without unsafe code and runs correctly
