# Design

## Context

Depends on `add-dae-compiler` and `add-hybrid-events`. The bytecode evaluator remains the reference implementation.

## Goals / Non-Goals

**Goals:**

- Worst-case work per step is known at compile time.
- Generated code is readable and traceable to the model.

**Non-Goals:**

- Certification to safety standards; FPGA generation (backlog); hard real-time guarantees on desktop systems.

## Decisions

- **Backward Euler by default, trapezoidal optional,** with a user-set number of Newton and mode iterations. The step continues with a quality flag if not converged, because missing a deadline is worse.
- **Fixed sparse elimination order chosen offline,** emitted as straight-line code for small systems and loops for large ones.
- **Partitioning cuts the network at weak couplings** and precomputes linear parts, reverting to a single partition with an explanation when unsuitable.
- **Cranelift for the JIT.** It is pure Rust and compiles quickly; LLVM generates faster code but is a heavy dependency.
- **C99 as output,** with static memory only. Generated Rust is a possible later addition.

## Risks / Trade-offs

- [Fixed iterations hide divergence] → per-step residual and status output, and a desktop comparison tool.
- [Per-mode factorisation tables grow quickly] → memory budget with on-demand factorisation.
