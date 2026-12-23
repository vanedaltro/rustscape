# Architecture

## Flow

```mermaid
graph LR
  S[Scape and .ssc] --> E[Equation model]
  V[Verilog-A and AMS] --> E
  B[Rust builder] --> E
  P[SPICE] --> E
  E --> C[Compiler]
  C --> X[Bytecode, JIT or C]
  X --> K[Solver and event loop]
  D[Digital engine] <--> K
  K --> R[Results and analyses]
  R --> A[Rust, C, C++, Python, Lua, CLI]
```

Every language meets at the equation model. Components from different languages can therefore share one network, and a solver improvement benefits all of them.

## Crates

| Crate | Role | May depend on |
|---|---|---|
| `rustscape-units` | Dimensions and conversion | none |
| `rustscape-ir` | Equation model, networks, builder | units |
| `rustscape-compile` | Structural analysis and simplification | ir |
| `rustscape-solve` | Initialisation, integration, events | compile |
| `rustscape-lang` | Scape and `.ssc` | ir |
| `rustscape-vams` | Verilog-A and Verilog-AMS | ir |
| `rustscape-digital` | Digital event engine | ir, solve |
| `rustscape-jit`, `rustscape-codegen-c` | Native and C output | compile |
| `rustscape-analysis` | Sweeps, linearisation, sensitivities | solve |
| `rustscape-media`, `rustscape-multibody` | Fluid properties, 3-D mechanics | ir |
| `rustscape-spice`, `rustscape-osdi`, `rustscape-fmi` | Exchange formats | ir, solve |
| `rustscape` | Public facade | all engine crates |
| `rustscape-conformance` | Reference cases and compatibility report (not published) | facade |
| `xtask` | Development checks (not published) | none |
| `rustscape-capi`, `-python`, `-lua`, `-cli`, `-lsp`, `-pkg` | Interfaces and tools | facade |

Front ends never depend on the solver, and the solver never depends on a language.

## Main decisions

| Decision | Choice | Reason |
|---|---|---|
| Language strategy | Native Scape is a superset of Simscape-style syntax. Verilog-AMS has its own front end. | One grammar cannot serve both: Simscape-style equations are symmetric, Verilog-A is procedural. |
| Canonical form | Fully implicit residual `F(t, y, y', z, p) = 0` | Both languages allow derivatives anywhere. |
| High-index systems | Pantelides with dummy derivatives and run-time state selection | Keeps the original constraints, so there is no drift. |
| Solver | Own BDF, trapezoidal and backward Euler; `diffsol` and SUNDIALS as test oracles | Needs control over restarts, initialisation and fixed-cost steps. |
| Linear algebra | `faer` behind a trait, confirmed by a benchmark | Pure Rust and permissive; suitability for circuit matrices is not yet measured. |
| Execution | Bytecode first, Cranelift JIT later | Works everywhere, and gives the JIT a reference. |
| Foreign interfaces | C ABI for C and C++; PyO3 for Python; `mlua` for Lua | Stable where needed, idiomatic elsewhere. |
| Library | Written in Scape | Users can read, copy and change it. |
| OpenVAF | Optional external program only | Its GPL-3.0 licence conflicts with permissive linking. |

Detailed reasoning and alternatives are in each change's `design.md`.

## Rules that hold everywhere

- Public functions do not panic on user input.
- Diagnostics name components and source locations, never matrix rows.
- The same input gives the same result on the same platform, whatever the thread count.
- Compiled models are immutable and shareable; simulations are independent.
- No network access and no telemetry.
- Internal values are SI; units are checked at every boundary.

## Mapping Verilog disciplines to domains

| Discipline | Domain | Handling |
|---|---|---|
| `electrical` | Electrical | Direct |
| `magnetic` | Magnetic | Direct |
| `thermal` | Thermal | Direct |
| `kinematic_v` | Translational | Direct (velocity and force) |
| `rotational_omega` | Rotational | Direct (angular velocity and torque) |
| `kinematic`, `rotational` | Position- or angle-based mechanical | Position-based domain, or a converter |
