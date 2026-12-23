# Spec Delta

## Purpose

Lets teams share model libraries with predictable versions.

## ADDED Requirements

### Requirement: Versioned dependencies
Projects SHALL declare dependencies with version ranges and record exact choices in a lock file.

#### Scenario: Second machine
- **WHEN** a project with a lock file is built elsewhere
- **THEN** the same versions are used

#### Scenario: Conflict
- **WHEN** two dependencies need incompatible versions
- **THEN** resolution fails and shows both requirement chains

### Requirement: Integrity
Package content SHALL be verified against recorded checksums before use.

#### Scenario: Altered archive
- **WHEN** downloaded content differs from its checksum
- **THEN** it is refused

### Requirement: No code at install
Installing a package SHALL NOT execute any code from it.

#### Scenario: Package with native library
- **WHEN** a package includes a native library
- **THEN** installation succeeds without loading it and the user is told
