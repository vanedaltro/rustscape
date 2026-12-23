# Design

## Context

Depends on `add-equation-model` and `add-simulation-kernel`. Behaviour was gathered from public documentation (see `docs/references.md`). Events and mode charts parse here and execute in `add-hybrid-events`.

## Goals / Non-Goals

**Goals:**

- Error-tolerant parsing, reusable by an editor.
- Real `.ssc` custom components run unmodified when they use supported features.

**Non-Goals:**

- A MATLAB interpreter, Simulink diagrams, or `.slx` import.
- Reading MathWorks library files.

## Decisions

- **One parser, two profiles.** `.ssc` rejects Scape-only extensions so files stay portable; `.scape` permits them. Two parsers would drift.
- **Hand-written recursive descent over a lossless syntax tree.** MATLAB-style whitespace, transpose and line continuation are context-sensitive, and formatting needs comments kept. Parser generators handle this poorly.
- **Constant evaluator covers numeric, logical, string and array expressions with an allow-list of functions.** Full MATLAB is unbounded.
- **`foundation.*` names resolve to this project's own library**, which supplies compatible interfaces with independently written equations.
- **Undocumented behaviour is listed as unverified** in `docs/compatibility.md` and never guessed silently.
- **Editions, as in Rust,** allow syntax to evolve without breaking old files.

## Risks / Trade-offs

- [Compatibility claims overreach] → claims are generated from conformance results.
- [Ambiguous MATLAB syntax in arrays] → a dedicated corpus and fuzzing.
- [Trademark confusion] → documentation says "compatible with" and states non-affiliation.
