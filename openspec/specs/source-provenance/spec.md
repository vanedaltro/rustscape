# source-provenance Specification

## Purpose
Keeps the project legally independent, so that users can adopt it under a permissive licence without inherited claims.

## Requirements

### Requirement: Independent implementation
The repository SHALL NOT contain MathWorks source code, documentation text, example models or simulator output.

#### Scenario: Proprietary header detected
- **WHEN** a change adds a file bearing a MathWorks copyright notice
- **THEN** the provenance check fails and names the file

### Requirement: Standards text
The repository SHALL NOT redistribute the Verilog-AMS reference manual; only the standard definition files whose notice permits verbatim distribution may be included, unmodified and with that notice.

#### Scenario: Manual added
- **WHEN** a change adds a copy of the reference manual
- **THEN** the provenance check fails

### Requirement: Linked licence policy
Distributed binaries SHALL link only dependencies whose licences are on the project's published allow-list.

#### Scenario: Disallowed licence
- **WHEN** a dependency under a licence outside the allow-list is added
- **THEN** continuous integration fails and names the dependency and licence

### Requirement: Contributor declaration
Each contribution SHALL include a declaration that it was not derived from proprietary simulator source.

#### Scenario: Declaration missing
- **WHEN** a pull request omits the declaration
- **THEN** the pull request check reports it as incomplete
