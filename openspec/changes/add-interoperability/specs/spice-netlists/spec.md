# Spec Delta

## Purpose

Reuses existing circuits and vendor models written as SPICE netlists.

## ADDED Requirements

### Requirement: Netlist reading
The system SHALL read netlists using the elements and directives listed in its published table.

#### Scenario: Subcircuit
- **WHEN** a vendor op-amp subcircuit is referenced from a model
- **THEN** it appears as a component with its pins as ports

#### Scenario: Unknown directive
- **WHEN** a netlist contains an unsupported directive
- **THEN** a warning or error names the directive and line

### Requirement: Matching results
Supported devices SHALL match reference simulator results within published tolerance.

#### Scenario: Common-emitter amplifier
- **WHEN** operating point and gain are computed
- **THEN** both are within 0.1 percent of ngspice
