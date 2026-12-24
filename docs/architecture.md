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
| `rustscape-lang` | Scape and `.ssc`; `model::Project` turns files into models | ir, units |
| `rustscape-vams` | Verilog-A and Verilog-AMS | ir |
| `rustscape-digital` | Digital event engine | ir, solve |
| `rustscape-jit` | Native output | compile |
| `rustscape-results` | Recorded results, export, run summary, energy accounts | units, ir, compile, solve |
| `rustscape-analysis` | Operating points, sweeps, linearisation, sensitivities, fitting | units, ir, compile, solve |
| `rustscape-realtime` | Steps with a fixed cost as plain data, splitting into parts, recommended settings | ir, compile, solve |
| `rustscape-codegen-c` | C source for these steps | ir, compile, realtime |
| `rustscape-media`, `rustscape-multibody` | Fluid properties, 3-D mechanics | ir |
| `rustscape-fmi` | FMI units: export, what the library in a unit does, and import with the feature `import` | units, ir, compile, solve, analysis, lang |
| `rustscape-fmu` | The C functions of that library (not published) | fmi |
| `rustscape-spice`, `rustscape-osdi` | Exchange formats | ir, solve |
| `rustscape` | Public facade; `session` is the interface with few types that the command line and all bindings use | all engine crates |
| `rustscape-conformance` | Reference cases and compatibility report (not published) | facade |
| `rustscape-reference` | Reference pages and examples of the library (not published) | facade |
| `xtask` | Development checks (not published) | none |
| `rustscape-capi`, `-python`, `-lua`, `-cli`, `-lsp`, `-pkg` | Interfaces and tools | facade |

Front ends never depend on the solver, and the solver never depends on a language.

## Main decisions

| Decision | Choice | Reason |
|---|---|---|
| Language strategy | Native Scape is a superset of Simscape-style syntax. Verilog-AMS has its own front end. | One grammar cannot serve both: Simscape-style equations are symmetric, Verilog-A is procedural. |
| Canonical form | Fully implicit residual `F(t, y, y', z, p) = 0` | Both languages allow derivatives anywhere. |
| High-index systems | Pantelides with dummy derivatives and run-time state selection | Keeps the original constraints, so there is no drift. |
| Solver | Own BDF, trapezoidal and backward Euler, tested against closed forms and published reference solutions | Needs control over restarts, initialisation and fixed-cost steps. |
| Linear algebra | Own sparse LU behind a trait; `amd` crate for ordering | Measured against `faer` and KLU, see below. |
| Execution | Bytecode always, Cranelift JIT as an option of a run | Bytecode works everywhere, and gives the JIT a reference. |
| Foreign interfaces | C ABI for C and C++; PyO3 for Python; `mlua` for Lua | Stable where needed, idiomatic elsewhere. |
| FMI export | One finished library for all models, which reads the equations from the unit | Nobody needs a compiler, and one computer can export for all platforms. Generated C has a fixed step and cannot hold every model. |
| FMI import | A generated component that calls host functions; a companion of the run holds the state of the unit | The solver needs no special case, and units work in every study. |
| Library | Written in Scape | Users can read, copy and change it. |
| OpenVAF | Optional external program only | Its GPL-3.0 licence conflicts with permissive linking. |

Detailed reasoning and alternatives are in each change's `design.md`.

### Choice of sparse solver

A simulation factorises matrices with one pattern thousands of times, so the time to repeat a factorisation with new values matters most. Measured on 20 circuit and power-network matrices from the SuiteSparse collection (430 to 105,676 unknowns), one thread, Apple silicon, December 2026:

| Matrix | Unknowns | `faer` 0.24 | KLU repeat | Own repeat |
|---|---|---|---|---|
| `add32` | 4,960 | 0.60 ms | 0.15 ms | 0.14 ms |
| `circuit_3` | 12,127 | 590 ms | 0.43 ms | 0.42 ms |
| `memplus` | 17,758 | 2,563 ms | 1.09 ms | 1.05 ms |
| `mult_dcop_03` | 25,187 | 124,545 ms | 1.19 ms | 1.14 ms |
| `bcircuit` | 68,902 | 79 ms | 7.78 ms | 8.90 ms |
| `circuit_4` | 80,209 | over 60 s | 4.20 ms | 5.07 ms |
| `ASIC_100ks` | 99,190 | not finished | 689 ms | 666 ms |

Over all 20 the own solver repeats as fast as KLU (geometric mean within 1 percent). Its backward errors stay below 1e-12, because it corrects inaccurate solutions; KLU without such a correction reaches 4e-6 on `rajat27`. In return a solve takes about twice as long, and a first factorisation up to five times on matrices that fill in much.

`faer` has no cheaper repeat and fills in heavily on these patterns. The own solver uses the approach published for KLU (block triangular form, minimum-degree ordering of each block, left-looking factorisation, reuse of pivots), written from the literature. KLU itself is LGPL and stays out of the repository.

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
