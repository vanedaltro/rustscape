# Design

## Context

Depends on `bootstrap-workspace`. The model must hold two styles: symmetric equations (Scape) and procedural contributions (Verilog-A), including operators with hidden state such as filtered transitions.

## Goals / Non-Goals

**Goals:**

- One model expressive enough for every planned front end, so later changes extend it instead of replacing it.
- Every equation can be traced to a source span or builder call for diagnostics.

**Non-Goals:**

- Solving anything. Structural analysis starts in `add-dae-compiler`.

## Decisions

- **Residual form `F(t, y, y', z, p) = 0` as canonical.** Both source languages allow derivatives anywhere, and an explicit or mass-matrix form would force early, lossy manipulation. A mass-matrix form can be derived later where useful.
- **Hash-consed expression DAG in an arena with integer ids.** Cheap equality and common-subexpression sharing; boxed trees were rejected for memory use and traversal cost on large networks.
- **Lazy `select` node for conditionals.** The untaken side may be undefined (for example `sqrt` of a negative), so eager evaluation is wrong.
- **Procedural code lowers to SSA with accumulated branch contributions,** which reduces Verilog-A blocks to the same residual form.
- **SI base units internally, with a nominal value per variable.** Scaling belongs in the solver, not in the choice of units.
- **Symbolic differentiation on the DAG** gives exact Jacobians with known sparsity; finite differences are used only to test it.

## Risks / Trade-offs

- [Verilog-A needs expose a gap in the model] → task 3.4 prototypes a diode with charge and a switch branch before the format is frozen.
- [Expression growth under differentiation] → sharing plus a size limit that produces a diagnostic.
