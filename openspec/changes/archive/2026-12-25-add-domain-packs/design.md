# Design

## Context

Depends on `add-foundation-library` and `add-developer-tooling`. Each pack can ship on its own schedule.

## Goals / Non-Goals

**Goals:**

- Main parameters can be taken from public datasheets.

**Non-Goals:**

- Matching every block in commercial add-ons; vendor-specific part libraries.

## Decisions

- **Packs are ordinary packages with no engine privileges,** which proves third parties can do the same.
- **Machines use a documented, power-invariant rotor-frame transform,** stated everywhere because conventions are a frequent source of error.
- **Loss tables by default for converters, with detailed device models optional,** because system studies rarely need switching transients.
- **Batteries use equivalent circuits with lookup tables;** electrochemical models are a later option.
- **Phasor mode is a compiler transformation** of the same equations, so components are not written twice.

## Risks / Trade-offs

- [Scope without a natural limit] → each pack publishes a fixed list per release.
- [Validation data is scarce] → prefer open datasets and standard benchmark networks.
