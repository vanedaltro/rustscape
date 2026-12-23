# Tasks

## 1. Numerical base

- [x] 1.1 Benchmark `faer` sparse LU against KLU on 20 circuit and network matrices and verify the choice is recorded in `docs/architecture.md`
- [x] 1.2 Implement the linear-solver trait with sparse and dense backends and verify residuals on random and near-singular matrices
- [x] 1.3 Implement the bytecode evaluator for residuals and Jacobians and verify against direct expression evaluation

## 2. Initialisation

- [x] 2.1 Implement damped Newton with scaling and bounds and verify on published nonlinear test problems
- [x] 2.2 Implement target priorities and relaxation and verify each priority scenario in the spec
- [x] 2.3 Implement homotopy and pseudo-transient fallbacks and verify a bistable circuit that plain Newton fails on
- [x] 2.4 Implement steady-state start and operating-point save and restore and verify a restored run matches an uninterrupted one

## 3. Integration

- [x] 3.1 Implement variable-order BDF with error control and verify observed orders 1 to 5 on smooth problems
- [x] 3.2 Implement backward Euler and trapezoidal methods and verify observed orders 1 and 2
- [x] 3.3 Implement dense output and verify interpolation error stays below ten times the step tolerance
- [x] 3.4 Verify Robertson, HIRES, transistor-amplifier and ring-modulator problems against published reference solutions

## 4. Events and control

- [x] 4.1 Implement event location and consistent restart and verify bouncing-ball impact times against the closed form
- [x] 4.2 Implement nominal-value resolution and input derivative options and verify each source and option in the spec
- [x] 4.3 Implement stepping, pause, inputs, snapshot and cancellation and verify a cancelled run leaves a usable simulator
- [x] 4.4 Implement failure diagnostics naming variables and components and verify them on five failing models

## 5. First light

- [ ] 5.1 Verify the RC, RLC and mass-spring-damper conformance cases pass on all platforms through the Rust API
