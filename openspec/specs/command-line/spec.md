# command-line Specification

## Purpose
Gives users and scripts a direct way to check, run and format models without writing host code.

## Requirements

### Requirement: Check models
The command SHALL check models without simulating them and exit non-zero on errors.

#### Scenario: Machine-readable output
- **WHEN** checking runs with JSON output selected
- **THEN** each diagnostic has severity, code, message and location

### Requirement: Run models
The command SHALL simulate a model with parameter overrides, stop time and tolerances and write selected results to CSV or Parquet.

#### Scenario: Override with unit
- **WHEN** a run sets a resistance to `4.7 kOhm`
- **THEN** the simulation uses 4700 ohms

### Requirement: Format source
The command SHALL format source consistently without changing its meaning or losing comments.

#### Scenario: Repeated formatting
- **WHEN** a formatted file is formatted again
- **THEN** it is unchanged

### Requirement: Work offline
The command SHALL NOT contact the network except when the user invokes a package operation.

#### Scenario: Run without network
- **WHEN** a model is run with networking disabled
- **THEN** it completes normally
