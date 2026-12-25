# initialization Specification

## Purpose
Finds a consistent starting point that honours what the user asked for, and says clearly when it cannot.

## Requirements

### Requirement: Consistent start
Initialisation SHALL produce values that satisfy all model equations within the consistency tolerance before time advances.

#### Scenario: Inconsistent guesses
- **WHEN** starting guesses violate Kirchhoff's laws
- **THEN** the first reported sample satisfies all equations

### Requirement: Target priorities
Variables SHALL accept a target with priority high, low or none; high targets are met exactly when possible and low targets approximately.

#### Scenario: Feasible high target
- **WHEN** a capacitor voltage has a high-priority target of 5 V
- **THEN** the voltage starts at 5 V

#### Scenario: Conflicting high targets
- **WHEN** two parallel capacitors have different high-priority targets
- **THEN** a warning lists the unmet targets and all targets are approximated

### Requirement: Initialisation bounds
Variables SHALL accept lower and upper bounds that initialisation must respect regardless of priority.

#### Scenario: Two solutions
- **WHEN** an equation has one positive and one negative root and the variable is bounded above zero
- **THEN** the positive root is found

### Requirement: Steady-state start
The user SHALL be able to start from a steady state with constant inputs.

#### Scenario: Settled circuit
- **WHEN** a DC-driven RLC circuit starts in steady state
- **THEN** no transient appears in its results

### Requirement: Operating points
The user SHALL be able to save variable values as an operating point and use it to initialise a compatible model.

#### Scenario: Changed model
- **WHEN** an operating point names variables absent from the model
- **THEN** matching variables are used and the others are reported

### Requirement: Initial equations
The system SHALL support equations that apply only during initialisation.

#### Scenario: Zero initial rate
- **WHEN** an initial equation sets a derivative to zero
- **THEN** that derivative is zero at the start and free afterwards
