# physical-network Specification

## Purpose
Models systems as networks of conserving connections, so equations follow from topology instead of signal direction.

## Requirements

### Requirement: Domains
The system SHALL allow domains with any number of across variables, through variables and shared parameters, including domains with more across than through variables.

#### Scenario: Two-pair domain
- **WHEN** a domain declares two across and two through variables
- **THEN** each node of that domain exposes both pairs

#### Scenario: Domain relations
- **WHEN** a domain has more across than through variables
- **THEN** it must supply enough domain equations to make up the difference, or compilation fails

### Requirement: Conservation
For each connection set the system SHALL equate all across variables and make the signed sum of each through variable zero.

#### Scenario: Three-way junction
- **WHEN** three component ports are connected
- **THEN** their across variables are equal and their inward flows sum to zero

### Requirement: Connection compatibility
The system SHALL reject conserving connections between nodes of different domains.

#### Scenario: Cross-domain connection
- **WHEN** an electrical node is connected directly to a thermal node
- **THEN** an error names both nodes and both domains

### Requirement: Reference nodes
The system SHALL detect networks with no path to a reference and report which nodes are floating.

#### Scenario: Fluid circuit without volume
- **WHEN** a domain takes its reference from components that hold a volume and a network has none
- **THEN** compilation reports the network and explains what is needed

#### Scenario: Ungrounded circuit
- **WHEN** an electrical network has no reference
- **THEN** compilation reports the network's nodes and suggests adding a reference

### Requirement: Bundled domains
The system SHALL allow a domain to bundle several other domains so that one connection joins each matching member.

#### Scenario: Mixed bundle
- **WHEN** two bundled ports holding a mechanical and an electrical member are connected
- **THEN** each member is connected to its counterpart

### Requirement: Domain parameters
Domain parameters SHALL propagate through a connected network from a single source, except across components declared to block them.

#### Scenario: Value that decided how the domain was built
- **WHEN** a network sets a parameter whose default already decided a size, an index or a range of its domain
- **THEN** an error names the parameter, the place that sets it and the place that used the default

#### Scenario: Two sources
- **WHEN** two components set the same domain parameter on one network
- **THEN** an error identifies both components
