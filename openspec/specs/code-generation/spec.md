# code-generation Specification

## Purpose
Produces self-contained source that runs a model without the engine.

## Requirements

### Requirement: Standalone source
Generated C SHALL depend only on the C standard math library and use no dynamic memory.

#### Scenario: Embedded build
- **WHEN** generated files are compiled for a bare-metal Arm target
- **THEN** they link without the engine library

### Requirement: Equivalent behaviour
Generated code SHALL match the engine's fixed-step results within documented floating-point tolerance.

#### Scenario: Compare traces
- **WHEN** one model runs in the engine and as generated code with the same mathematical functions
- **THEN** outputs agree within 1e-9 relative

### Requirement: Tunable parameters
Users SHALL be able to choose parameters that remain adjustable in generated code.

#### Scenario: Change resistance
- **WHEN** a tunable resistance is changed between runs
- **THEN** results change without regenerating code

### Requirement: Traceability
Generated code SHALL refer to source components and locations.

#### Scenario: Review code
- **WHEN** a reviewer reads a generated equation
- **THEN** a comment gives the component path and source line

### Requirement: Unsupported features
Generation SHALL fail with a list of features that cannot be generated.

#### Scenario: Host callback
- **WHEN** a model depends on a Python function
- **THEN** generation fails and names it
