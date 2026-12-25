# Tasks

## 1. Fixed-cost stepping

- [x] 1.1 Implement fixed-iteration backward Euler and trapezoidal steps and verify equal operation counts on every step
- [x] 1.2 Implement per-step status and residual output and verify a stiff case reports non-convergence
- [x] 1.3 Implement a tool that suggests step size and iterations and verify suggestions meet the requested accuracy on five models

## 2. Partitioning

- [x] 2.1 Implement partition selection and its report and verify against single-partition results
- [x] 2.2 Implement cached factorisation with a memory budget and verify the budget is never exceeded

## 3. JIT

- [x] 3.1 Implement Cranelift compilation of residuals and Jacobians and verify agreement with bytecode within 4 units in the last place
- [x] 3.2 Verify at least a fivefold evaluation speed-up over bytecode on average (geometric mean) over the benchmark set and fall back cleanly where unsupported

## 4. C generation

- [x] 4.1 Implement C99 output with static memory and verify it compiles cleanly with GCC, Clang and an Arm cross-compiler
- [x] 4.2 Implement tunable parameters and traceability comments and verify a parameter change without regeneration
- [x] 4.3 Verify generated code matches the desktop fixed-step solver on every eligible conformance case
- [ ] 4.4 Measure step time on a Cortex-M7 or equivalent board and verify results are published with the method
