# Design

## Context

The search for the best design has measures of a run and limits for them, in several cases. Projects have a root with `rustscape.toml`. Diagrams are SVG with places that stand in the text. The engine's own conformance cases have a format of their own, which is not made for users.

## Goals / Non-Goals

**Goals:**

- An engineer writes a test in a few lines without learning a programming language.
- A failed test says enough to begin the search for the cause.

**Non-Goals:**

- A proof that a model is right. A test only shows that it does what somebody wrote down.
- Tests of digital programs, which have their own ways to check themselves.
- Merging of two versions of a model.

## Decisions

- **Files beside the model, not a new language.** `motor.test.toml` belongs to `motor.scape`. The Scape language stays compatible, and models of others can be tested without a change.
- **The measures of the search for a design.** A limit of a design and a limit of a test mean the same, and one can be copied to the other.
- **Three kinds of test:** a limit for a measure, a curve that must stay near a stored one, and a model that must fail with a stated error.
- **Stored curves are written only on request** with `--update`, and the tolerance is a part of the test. Curves are compared at their own times and not row by row, so another step size is no failure.
- **Tests run in parallel** and in a fixed order of the report.
- **Tests in the page share the engine for explanations,** `run/why.wasm`, since the larger engine and the one for fits had no room. They have a worker of their own, so a long test does not hold up a question.
- **The language server checks while somebody types and runs only on request.** For a mistake it builds the model without a run, so a missing stored curve is said only after a run. It writes no files and therefore stores no curves.
- **Differences of diagrams** compare models by the names of their parts and connections, not lines of text. Moved parts, changed values, and new and removed parts look different from each other.

## Risks / Trade-offs

- Curves with events that move a little differ much for a moment. The tolerance can be in time as well as in value.
- A renamed part looks like one removed and one added. The picture says so if everything else of both is equal.
- Results differ in the last digits between kinds of computers. The documentation says which tolerances are safe.
