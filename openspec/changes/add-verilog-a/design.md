# Design

## Context

Depends on `add-equation-model` and `add-analysis-suite`. The target is Verilog-AMS 2023, Annex C. OpenVAF is a strong existing compiler but is GPL-3.0, so its code cannot be used here.

## Goals / Non-Goals

**Goals:**

- Public industry models such as BSIM and PSP families compile and match reference simulators.

**Non-Goals:**

- Digital constructs (`add-verilog-ams`); VPI; transistor-level performance equal to dedicated SPICE engines.

## Decisions

- **A separate front end that meets Scape at the equation model.** The languages differ too much to share a parser: one is procedural, the other symmetric.
- **Shared parser for the full Verilog-AMS grammar from the start,** with digital constructs rejected semantically. This avoids a rewrite later.
- **Analog blocks become SSA, with one accumulator per branch.** Conditional contributions of potential or flow become switch branches.
- **Discipline-to-domain map:** electrical, magnetic, thermal, `kinematic_v` and `rotational_omega` map directly. `kinematic` and `rotational` use position and angle, so they map to position- and angle-based domains or need an explicit converter.
- **Limiting functions are solver hints:** they alter iteration and never the converged answer.
- **Ship the standard discipline and constant files unmodified,** as their notice allows.

## Risks / Trade-offs

- [Compact models are huge] → size budgets, sharing, and compile time tracked in CI.
- [Subtle differences in noise and limiting] → compare with ngspice using models compiled by OpenVAF run as an external tool.
- [Public model licences vary] → fetch at test time and do not vendor them.
