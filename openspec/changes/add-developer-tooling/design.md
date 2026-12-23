# Design

## Context

Depends on `add-scape-language` and `add-verilog-a`. The lossless syntax tree already supports error recovery.

## Goals / Non-Goals

**Goals:**

- Feedback appears while typing on projects of 1,000 files.

**Non-Goals:**

- A graphical schematic editor, a hosted package registry, or breakpoints inside Newton iterations.

## Decisions

- **Incremental, query-based analysis** so an edit recomputes only what depends on it.
- **Packages resolve from Git, archives or local paths.** A central registry has running costs and moderation duties and can come later.
- **Packages contain models and data only.** Native code needs separate, explicit trust.
- **Diagrams use automatic layout from the network graph** in SVG, with stored hints where present.

## Risks / Trade-offs

- [Automatic layouts look poor on large models] → collapse hierarchy by default.
- [Malicious packages] → no install-time code, checksums in the lock file, resource limits on constant evaluation.
