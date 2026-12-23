# Tasks

## 1. Units

- [ ] 1.1 Implement dimension vectors and a unit-expression parser and verify property tests for associativity and round-trip printing
- [ ] 1.2 Implement the unit registry, including user-defined units, and verify conversion tests against published SI factors
- [ ] 1.3 Implement affine and difference temperature conversion and verify tests cover degC and degF absolute and relative cases

## 2. Expressions

- [ ] 2.1 Implement the expression arena with sharing and lazy conditionals and verify identical expressions share one node
- [ ] 2.2 Implement symbolic differentiation and verify derivatives match complex-step results for every supported function
- [ ] 2.3 Implement shape and dimension checking and verify error tests show both operand units and their locations

## 3. Components and networks

- [ ] 3.1 Implement domains, components, branches, parameters and hierarchy and verify a two-level composite flattens to the expected equations
- [ ] 3.2 Implement bundled domains and domain-specific reference rules and verify a mixed bundle and a fluid circuit without volume
- [ ] 3.3 Implement connection sets and conservation equations and verify sums for 2, 3 and 50 connected nodes
- [ ] 3.4 Implement discrete variables, event conditions and hidden-state operators as data and verify serialisation round-trips
- [ ] 3.5 Prototype a charge-storing diode and a switch branch by hand and verify both are expressible without format changes

## 4. Public builder

- [ ] 4.1 Implement the Rust builder API and verify a documentation test builds an RC circuit
- [ ] 4.2 Add a stable text dump of the equation model and verify snapshots for five small models
