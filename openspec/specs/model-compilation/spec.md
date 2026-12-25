# model-compilation Specification

## Purpose
Converts physical networks into well-posed solvable systems, and explains in the user's own terms when that is impossible.

## Requirements

### Requirement: Balance checking
The compiler SHALL verify that unknowns and equations balance and identify the smallest offending subset when they do not.

#### Scenario: Over-determined part
- **WHEN** two ideal voltage sources of different value are connected in parallel
- **THEN** compilation fails and names both sources and the equations in conflict

#### Scenario: Under-determined part
- **WHEN** a component leaves one variable unconstrained
- **THEN** the error names that variable and component

### Requirement: Index reduction
The compiler SHALL solve systems of differentiation index two or higher without requiring the user to rewrite the model.

#### Scenario: Rigidly coupled inertias
- **WHEN** two inertias are joined by an ideal gear
- **THEN** the model simulates as one combined inertia

### Requirement: Constraint preservation
Index reduction SHALL preserve the original algebraic constraints within solver tolerance throughout a simulation.

#### Scenario: Long pendulum run
- **WHEN** a pendulum in Cartesian coordinates swings 100 times
- **THEN** its length stays within 1e-6 relative of the initial length

### Requirement: Observability after simplification
Variables removed during simplification SHALL remain available in results under their original names.

#### Scenario: Eliminated variable
- **WHEN** a resistor current is eliminated as an alias
- **THEN** requesting it returns the correct trajectory

### Requirement: States that keep their value
Simplification SHALL NOT replace an integrated quantity by an expression that jumps while the quantity itself does not.

#### Scenario: Step into a filter
- **WHEN** a voltage steps into a coil that is followed by a capacitor
- **THEN** the voltage of the capacitor and the current of the coil are the same before and after the step

### Requirement: Indeterminate flows
When parallel lossless paths leave flows undetermined, the system SHALL choose the minimum-norm solution by default and report that it did so.

#### Scenario: Strict handling
- **WHEN** the user disables regularisation
- **THEN** the same model fails with an error listing the parallel paths

### Requirement: Model statistics
The compiler SHALL report counts of variables, equations, states, algebraic loops, event conditions and eliminated variables.

#### Scenario: Inspect a model
- **WHEN** a user requests statistics
- **THEN** each count can be traced to component names and source locations

### Requirement: Adjustable parameters
Users SHALL be able to mark parameters as adjustable after compilation; parameters that alter model structure cannot be marked.

#### Scenario: Sweep without recompiling
- **WHEN** an adjustable resistance takes 100 values
- **THEN** the model is compiled once

#### Scenario: Structural parameter
- **WHEN** an array size is marked adjustable
- **THEN** compilation fails and explains that it alters structure

### Requirement: Deterministic output
Compiling the same model with the same options SHALL produce identical compiled systems.

#### Scenario: Repeated compilation
- **WHEN** a model is compiled twice on one platform
- **THEN** both compiled systems are identical
