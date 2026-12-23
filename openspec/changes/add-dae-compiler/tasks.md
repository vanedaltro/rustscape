# Tasks

## 1. Structure

- [ ] 1.1 Implement the incidence graph and matching and verify against brute force on random small systems
- [ ] 1.2 Implement over/under-determined decomposition and verify diagnostics name the components in ten deliberately broken models
- [ ] 1.3 Implement block ordering and verify lower-triangular structure as a property test

## 2. Simplification

- [ ] 2.1 Implement alias and constant elimination with a reconstruction map and verify eliminated variables are recoverable to round-off
- [ ] 2.2 Implement tearing for linear and nonlinear loops and verify solutions match the untorn system

## 3. Index reduction

- [ ] 3.1 Implement Pantelides and dummy derivatives and verify parallel capacitors, series inductors and geared inertias
- [ ] 3.2 Implement run-time state selection and verify a Cartesian pendulum holds its length to 1e-6 over 100 swings
- [ ] 3.3 Implement projection fallback and verify a case where dummy derivatives fail
- [ ] 3.4 Implement regularisation of indeterminate flows and verify two parallel ideal switches share current equally

## 4. Modes and reporting

- [ ] 4.1 Implement per-mode structure caching and verify switched circuits compile only the modes reached
- [ ] 4.2 Implement adjustable parameters and verify a 100-value sweep compiles once and structural parameters are refused
- [ ] 4.3 Implement model statistics and verify snapshot output for the example set
- [ ] 4.4 Benchmark ladder networks from 1,000 to 100,000 equations and verify growth is no worse than n^1.2
