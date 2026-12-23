# Design

## Context

Depends on `add-hybrid-events`. Interface names must line up with those `.ssc` files refer to. Equations come from physics textbooks and first principles, with the derivation cited.

## Goals / Non-Goals

**Goals:**

- Library parts use no private engine features, so users can copy and adapt them.

**Non-Goals:**

- Fluids (`add-fluid-library`); detailed machines and semiconductors (`add-domain-packs`).

## Decisions

- **Written in Scape, not Rust.** Users can read and modify it, and it exercises the compiler.
- **Compatible interfaces, independent bodies.** Port and variable names follow what user files need; equations and documentation are original.
- **Power is positive when flowing into a component,** consistently, so energy balance can be tested automatically.
- **Discontinuous parts offer smooth and mode-based variants** because real-time and offline users need different trade-offs.
- **Energy audit for every component:** supplied energy equals stored plus dissipated.

## Risks / Trade-offs

- [Large surface for sign errors] → the automatic energy audit and one closed-form case per component.
- [Ideal switches give singular networks] → finite on and off conductance by default.
