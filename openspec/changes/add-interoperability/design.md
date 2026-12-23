# Design

## Context

Depends on `add-analysis-suite`, `add-verilog-a` and `add-realtime-codegen`. FMI 3.0.2 Model Exchange describes ordinary differential equations, so algebraic variables have to be solved inside the exported unit.

## Goals / Non-Goals

**Goals:**

- Exported units pass the standard's checking tools.

**Non-Goals:**

- Running foreign Verilog compilers automatically; encrypted vendor netlists; `.slx` files.

## Decisions

- **Co-Simulation export contains the full solver; Model Exchange export solves algebraic loops internally.** Co-Simulation is the recommended default.
- **FMI 2.0 is import-only** because many existing units use it, while new exports should use 3.0.
- **SPICE is translated to the equation model with ngspice-flavoured syntax as baseline,** and dialect options where syntax conflicts.
- **OSDI libraries load through a versioned adapter.** A user can compile models with OpenVAF separately; no GPL code is linked or shipped by this project.
- **Native code loads only when explicitly named,** never by directory scan.

## Risks / Trade-offs

- [Imported units crash the process] → optional out-of-process hosting.
- [SPICE dialects vary widely] → published directive table and clear errors.
