# Design

## Context

Greenfield. Crate layout and layering rules are in `docs/architecture.md`. A numerical engine can be wrong while every unit test passes, so reference comparison has to exist before the solver does.

## Goals / Non-Goals

**Goals:**

- One command runs format, lint, tests and conformance locally and in CI.
- A conformance case is data (model, stimulus, reference, tolerance), not code.

**Non-Goals:**

- Performance benchmarking gates; they arrive with the solver.

## Decisions

- **Case format: TOML manifest plus CSV or closed-form expression reference.** Reviewable in a diff; binary formats were rejected for that reason.
- **References come from closed forms, manufactured solutions, or open simulators** (ngspice, OpenModelica, SUNDIALS), with the generating tool and version recorded. Commercial-simulator output is not committed.
- **`cargo-deny` enforces an allow-list of permissive licences** for linked crates. GPL tools such as OpenVAF may be run as separate programs only.
- **`just` recipes only call `cargo` and `xtask`.** Checks stay defined in one place, and `just` stays optional.
- **MSRV is latest stable minus two**, checked in CI.

## Risks / Trade-offs

- [Reference is itself wrong] → prefer closed forms, and require two independent tools where none exists.
- [Contributor pastes proprietary source] → pull-request declaration plus reviewer checklist; automation cannot detect every case.
