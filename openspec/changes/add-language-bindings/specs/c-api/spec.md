# Spec Delta

## Purpose

Provides a small, stable binary interface that any language or tool can call.

## ADDED Requirements

### Requirement: Stable binary interface
Programs built against one release SHALL keep working with later releases of the same major version without recompilation.

#### Scenario: Library upgraded
- **WHEN** a program built against 1.0 runs with a later 1.x library
- **THEN** it behaves as before

### Requirement: Error reporting
Every fallible call SHALL return a status, and the caller can obtain a detailed message and source location.

#### Scenario: Invalid handle
- **WHEN** a null handle is passed
- **THEN** the call returns an invalid-argument status and does not crash

### Requirement: Contained failures
Internal failures SHALL NOT unwind or abort into the calling program.

#### Scenario: Internal panic
- **WHEN** an internal invariant fails during a call
- **THEN** an internal-error status is returned and other handles stay usable

### Requirement: Clear ownership
Each returned object SHALL have one documented release function, and caller-supplied buffers are never retained after return.

#### Scenario: Freeing a model early
- **WHEN** a model is released while its simulation exists
- **THEN** the simulation continues to work

### Requirement: Results without copying
The interface SHALL give read access to result arrays without copying, with a documented lifetime.

#### Scenario: Read a column
- **WHEN** a caller requests a result column
- **THEN** it receives a pointer and length valid until the results are released
