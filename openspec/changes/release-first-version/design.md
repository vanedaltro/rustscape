# Design

## Context

The conditions of releases 0.1 and 0.2 in the roadmap are met, and most of what later releases need is there as well. The names `rustscape` at crates.io and PyPI were free in December 2026.

## Goals / Non-Goals

**Goals:**

- A new user has a result within five minutes, without a compiler.
- What is published is what was tested.

**Non-Goals:**

- A promise that the interface stays as it is. That comes with 1.0.
- Signed installers and packages of Linux distributions.

## Decisions

- **One version for everything.** All crates, packages and programs have the same number, so that a report names one thing.
- **The first release has all that is built,** and not only what the roadmap planned for 0.1. The notes say for each area how well it is tested.
- **Building and publishing are apart.** The workflow makes files and tests them on clean computers. Nothing is published until the owner confirms it, because a version at crates.io or PyPI cannot be replaced.
- **Known mistakes are in the notes,** above all those that can give a wrong result.
- **Internal crates say so in their description.** They have to be published because others depend on them, but no promise covers them.

## Risks / Trade-offs

- Crates have to be published in the order of their dependencies, and a failure in the middle leaves a part. A trial without publishing runs first, and the script goes on where it stopped.
- Programs without a signature give a warning on macOS and Windows. The documentation says what to do.
