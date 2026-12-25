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

## Risks / Trade-offs

- Many parts mean many tests. Each package has one program of tests with closed forms, and one system that uses most of its parts.
