# scape-language Specification

## Purpose
Lets engineers describe multi-domain physical behaviour as text, using equations instead of assignments.

## Requirements

### Requirement: Model kinds
The language SHALL support component, domain, function and enumeration definitions organised in directory-based namespaces.

#### Scenario: Qualified use
- **WHEN** a file in a nested namespace defines a component
- **THEN** other files can refer to it by qualified name or import

#### Scenario: Renamed import
- **WHEN** a `.scape` file contains `import a.b.motor as drive`
- **THEN** `drive` refers to that item in this file, and the same line in a `.ssc` file is an error

#### Scenario: Ambiguous import
- **WHEN** two imports supply the same name
- **THEN** an error occurs only if that name is used, and lists both sources

### Requirement: Symmetric equations
Equations SHALL state equality between expressions without implying direction or order of evaluation.

#### Scenario: Rearranged equation
- **WHEN** `v == i*R` is rewritten as `i == v/R` for non-zero R
- **THEN** simulation results agree within tolerance

### Requirement: Conditional equations
Every branch of a conditional equation SHALL contribute the same number of scalar equations and an alternative branch is required.

#### Scenario: Unequal branches
- **WHEN** one branch has two equations and another has one
- **THEN** compilation fails and reports the count for each branch

### Requirement: Component composition
Components SHALL be able to contain other components, connect their ports, extend a base component, and declare arrays with parametric size.

#### Scenario: Parametric ladder
- **WHEN** an array of N sections is connected in a loop with N set to 100
- **THEN** 100 connected instances are created

### Requirement: Conditional structure
Components SHALL be able to select members, equations and connections at compile time from parameter values.

#### Scenario: Optional thermal port
- **WHEN** a parameter enables a thermal port
- **THEN** the port and its equations exist only when it is enabled

### Requirement: Overriding inherited members
A derived component SHALL be able to override inherited parameter defaults, variable targets and intermediates, but not private members or access levels.

#### Scenario: Override a default
- **WHEN** a derived component changes an inherited resistance default
- **THEN** instances of it use the new default

#### Scenario: Loosen access
- **WHEN** a derived component declares an inherited protected member public
- **THEN** compilation fails and names the member

### Requirement: Arrays of ports
Components SHALL be able to declare arrays of ports and connect equal-sized arrays element by element.

#### Scenario: Size mismatch
- **WHEN** port arrays of 10 and 12 are connected directly
- **THEN** an error reports both sizes

### Requirement: Element-wise conditionals
The language SHALL provide a conditional that selects separately for each element of an array.

#### Scenario: Vector limit
- **WHEN** a vector is limited element by element
- **THEN** only the elements over the limit are changed

### Requirement: Pure functions
User-defined functions SHALL be free of time-dependent behaviour such as derivatives, integrals, delays and events.

#### Scenario: Derivative in a function
- **WHEN** a function body contains a time derivative
- **THEN** compilation fails at that expression

### Requirement: Run-time checks
Assertions SHALL be able to stop the run, warn, or be ignored, and report time, component and source location.

#### Scenario: Failed check
- **WHEN** a tank level drops below its allowed minimum during a run
- **THEN** the run stops and reports the time, component path and source line

### Requirement: Member visibility
The language SHALL enforce declared access for reading and modifying members from outside a component.

#### Scenario: Private parameter
- **WHEN** a parent sets a private parameter of a child
- **THEN** compilation fails and names the member

### Requirement: Lookup tables
The language SHALL interpolate tables of one to four dimensions with linear or smooth interpolation and linear, nearest or error extrapolation.

#### Scenario: Scattered data
- **WHEN** values are given at irregular points in two or three dimensions
- **THEN** interpolation uses a triangulation of those points

#### Scenario: Query outside range
- **WHEN** a query lies beyond the data with error extrapolation selected
- **THEN** simulation stops and reports the query value and table range

### Requirement: Helpful diagnostics
Errors SHALL include file, line, column, the offending source text and, where one is known, a suggested correction.

#### Scenario: Several errors
- **WHEN** a file contains three independent errors
- **THEN** all three are reported in one run
