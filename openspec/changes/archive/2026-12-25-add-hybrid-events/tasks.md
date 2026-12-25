# Tasks

Sections 1 to 3 were built and verified in the engine through the Rust API. Section 4 makes them available in Scape.

## 1. Events

- [x] 1.1 Implement event variables, edge detection, the start event, branch priority and simultaneous updates and verify a two-variable swap
- [x] 1.2 Implement the micro-step loop and its limit and verify a deliberate cycle is reported with its conditions
- [x] 1.3 Verify declaration-order independence with property tests that shuffle event clauses
- [x] 1.4 Document event semantics in `docs/language/events.md` and verify its examples run in CI

## 2. Mode charts

- [x] 2.1 Implement modes, initial selection, transitions and entry actions and verify a stick-slip friction case against its closed form
- [x] 2.2 Implement pass-through modes and state resets and verify a bouncing ball and a deliberately self-triggering reset
- [x] 2.3 Implement impulse handling on mode change and verify momentum conservation when two spinning inertias lock
- [x] 2.4 Verify a six-pulse rectifier runs 100 cycles without exceeding the micro-step limit

## 3. Delays

- [x] 3.1 Implement constant and variable delays and verify a delayed oscillator against a published solution
- [x] 3.2 Implement running integrals with optional trailing window and verify a moving average against its closed form
- [x] 3.3 Implement delay history limits and verify the error when a delay exceeds its declared maximum

## 4. Language

- [x] 4.1 Lower event clauses, mode charts, delays and running integrals from Scape and verify each scenario of both specs from source text
