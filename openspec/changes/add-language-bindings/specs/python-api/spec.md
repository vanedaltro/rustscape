# Spec Delta

## Purpose

Makes the engine a natural part of scientific Python work.

## ADDED Requirements

### Requirement: Simple installation
The package SHALL install from prebuilt wheels on supported platforms without a compiler.

#### Scenario: Clean environment
- **WHEN** a user installs the package on Linux, macOS or Windows
- **THEN** importing it and running the tutorial succeeds

### Requirement: Array access
Results SHALL be available as NumPy arrays without copying.

#### Scenario: Plot a signal
- **WHEN** a user indexes results by variable name
- **THEN** an array suitable for plotting is returned

### Requirement: Parallel execution
Simulations SHALL release the interpreter lock so threads can run in parallel.

#### Scenario: Threaded sweep
- **WHEN** four simulations run in four Python threads
- **THEN** total time is less than half of running them in sequence on a four-core machine

### Requirement: Python components
Users SHALL be able to build models and supply input functions from Python.

#### Scenario: Function raises
- **WHEN** a Python input function raises an exception
- **THEN** the simulation stops and the original exception reaches the caller
