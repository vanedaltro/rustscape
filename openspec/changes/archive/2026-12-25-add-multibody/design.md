# Design

## Context

Depends on `add-dae-compiler`, `add-foundation-library` and `add-developer-tooling`. Writing three-dimensional joints as plain equations produces large high-index systems.

## Goals / Non-Goals

**Goals:**

- Tree mechanisms scale linearly with body count.

**Non-Goals:**

- Flexible bodies, a CAD kernel, photorealistic rendering, or game-physics speed at the cost of accuracy.

## Decisions

- **Joint coordinates; loops closed by constraints.** Maximal coordinates are simpler but need constant drift correction. The recursive articulated-body algorithm gives accelerations for single moments. The compiled model instead has Newton-Euler equations for each body, because the sparse solver eliminates them as well and forces stay visible.
- **Quaternions for free rotation,** avoiding singular angles. A term in their equation pulls the length back to one, so that no step has to be changed after it was made; rotations use the normalised value.
- **The mechanism appears to the compiler as a block with exact derivatives,** so it couples implicitly with motors and hydraulics.
- **Compliant contact first.** It fits the implicit solver; rigid impact can reuse impulse handling later.

## Risks / Trade-offs

- [Redundant constraints in closed loops] → rank detection and minimum-norm reactions, reported to the user.
- [Contact geometry is a deep field] → limit to simple shapes and convex hulls.
