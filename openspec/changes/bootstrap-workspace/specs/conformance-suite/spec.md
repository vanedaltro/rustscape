# Spec Delta

## Purpose

Proves numerical and language behaviour against independent references, and publishes what is and is not compatible.

## ADDED Requirements

### Requirement: Reference comparison
The conformance suite SHALL compare simulated trajectories with a reference using the absolute and relative tolerance declared by each case.

#### Scenario: Result within tolerance
- **WHEN** every compared sample is within the declared tolerance
- **THEN** the case is reported as passed with its largest observed error

#### Scenario: Result outside tolerance
- **WHEN** any compared sample exceeds the declared tolerance
- **THEN** the case fails and reports the signal, time, expected value and actual value

### Requirement: Traceable references
No normative word here.

### Requirement: Empty
Every conformance case SHALL record how its reference was obtained, including the tool and version when it was computed by software.

#### Scenario: Missing origin
- **WHEN** a case manifest omits the origin of its reference
- **THEN** the suite rejects the case before running it

### Requirement: Compatibility report
The suite SHALL produce a report listing each tracked language feature as supported, partial, unsupported or unverified, derived from case results.

#### Scenario: Feature with no case
- **WHEN** a tracked feature has no conformance case
- **THEN** the report lists it as unverified rather than supported

### Requirement: Cross-platform agreement
Conformance cases SHALL pass within their declared tolerances on every supported platform.

#### Scenario: Platform-specific failure
- **WHEN** a case passes on Linux and fails on Windows
- **THEN** continuous integration fails and names the platform and case
