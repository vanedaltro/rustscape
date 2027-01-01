# Design

## Goals / Non-Goals

**Goals:**

- Each part can be used with the numbers of a data sheet and says what it neglects.

**Non-Goals:**

- A catalogue of products. Names and data of manufacturers stay out unless their terms permit storing them.

## Decisions

- **One package for each field,** so that a project installs only what it needs.
- **Parts state their energy,** so that every package passes the audit of the accounts.
- **Equations come from textbooks and papers** that `docs/references.md` names, and never from the help pages of other products.
- **Data-sheet functions are ordinary functions of the language,** evaluated when a model is built.
- **Large converters belong to `electrical`,** beside its bridges, and small ones for circuit boards to `electronics`. The package `electrical` depends on no other package.
- **Converters have complete parts first.** Each one works with ideal switches whose edges are located exactly, so that closed forms can be tested. An averaged model with the same ports is added where a closed form for it exists, as for the dual active bridge and the arms of the multilevel converter.
- **The angle of a thyristor bridge is an input.** The part follows the mains by itself, and the angle counts from the moment at which a diode would take over.

## Risks / Trade-offs

- Many parts mean many tests. Each package has one program of tests with closed forms, and one system that uses most of its parts.
