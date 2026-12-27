# Spec Delta

## Purpose

Lets people install and use rustscape without building it.

## ADDED Requirements

### Requirement: Installation without a compiler
The project SHALL offer programs and packages for Linux, macOS and Windows that work without a compiler, except for the crates of Rust and the package for LuaRocks, beside which finished modules SHALL be offered.

#### Scenario: Clean computer
- **WHEN** a program or package is installed on a clean computer and runs the first example
- **THEN** the result agrees with the one in the documentation

### Requirement: Published files are the tested ones
A release SHALL consist of the files that the tests of the release have used, with their checksums.

#### Scenario: Checksum
- **WHEN** a published file is compared with the checksums of the release
- **THEN** they agree

#### Scenario: Private paths
- **WHEN** a file of the release names a directory of whoever built it
- **THEN** the build refuses it

### Requirement: Confirmation
Nothing SHALL be published to a registry without a confirmation of the owner for this version, in an environment `release` that asks reviewers.

#### Scenario: Only a tag
- **WHEN** a tag is set and nobody confirms
- **THEN** the files are built and tested, and no registry has them

### Requirement: Honest notes
The notes of a release SHALL name the known mistakes that can give a wrong result.

#### Scenario: Known mistake
- **WHEN** a mistake of this kind is known at the release
- **THEN** the notes say when it happens and how to avoid it
