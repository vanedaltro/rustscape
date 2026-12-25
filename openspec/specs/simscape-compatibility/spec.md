# simscape-compatibility Specification

## Purpose
Lets authors reuse their own `.ssc` components, with an honest account of what is and is not supported.

## Requirements

### Requirement: Accept documented syntax
The system SHALL accept `.ssc` files that use features listed as supported in the published compatibility matrix, without modification.

#### Scenario: Existing component
- **WHEN** a user loads an `.ssc` component using only supported features
- **THEN** it compiles and simulates

### Requirement: No silent differences
Unsupported `.ssc` constructs SHALL cause a diagnostic naming the construct; they are never ignored silently.

#### Scenario: Unsupported construct
- **WHEN** a file uses a construct outside the matrix
- **THEN** compilation reports the construct and links its matrix entry

#### Scenario: Obsolete setup section
- **WHEN** a file uses the obsolete `setup` function
- **THEN** an error suggests assertions, functions or initial targets, depending on use

#### Scenario: Fault annotation
- **WHEN** a file contains a fault annotation
- **THEN** the component's equations run and a notice says the fault interface is not available

#### Scenario: Cosmetic construct
- **WHEN** a file contains block-appearance annotations
- **THEN** they are preserved and do not affect simulation

### Requirement: Strict profile
Files with the `.ssc` extension SHALL be limited to Simscape-compatible syntax.

#### Scenario: Native extension used
- **WHEN** an `.ssc` file uses a Scape-only feature
- **THEN** an error suggests renaming the file to `.scape`

### Requirement: Foundation names
References to standard foundation domains and base components SHALL resolve to the project's independent equivalents when the matrix lists them.

#### Scenario: Inherited branch
- **WHEN** a component extends the standard electrical two-terminal base
- **THEN** it inherits voltage, current and both terminals

#### Scenario: Missing equivalent
- **WHEN** a component refers to an unimplemented foundation item
- **THEN** the error names the item and says it is not available yet

### Requirement: Published matrix
Each release SHALL publish its compatibility matrix with status backed by conformance results.

#### Scenario: Regression
- **WHEN** a supported feature's case fails
- **THEN** the release check fails
