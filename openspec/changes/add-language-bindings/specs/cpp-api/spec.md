# Spec Delta

## Purpose

Lets C++ applications use the engine with automatic resource management and standard types.

## ADDED Requirements

### Requirement: Automatic resources
C++ objects SHALL release resources automatically and support moves.

#### Scenario: Exception during use
- **WHEN** application code throws while holding a simulation
- **THEN** all engine resources are released

### Requirement: Exceptions
Engine errors SHALL be reported as C++ exceptions carrying the message, code and location.

#### Scenario: Compile error
- **WHEN** a model with a syntax error is loaded
- **THEN** a catchable exception reports file and line

### Requirement: Simple integration
The C++ interface SHALL be usable from C++17 with only the shipped headers and C library.

#### Scenario: CMake project
- **WHEN** an external project uses the exported package
- **THEN** it builds without a Rust toolchain
