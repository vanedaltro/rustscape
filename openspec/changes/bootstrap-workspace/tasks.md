# Tasks

## 1. Workspace

- [x] 1.1 Create the Cargo workspace with the `rustscape` facade crate and verify `cargo build --workspace` succeeds on a clean clone
- [x] 1.2 Add rustfmt, clippy and rustdoc warning policy and verify `cargo clippy --workspace -- -D warnings` passes
- [x] 1.3 Add an `xtask` command that runs every local gate and verify it exits non-zero when a deliberate lint error is added
- [x] 1.4 Add a `justfile` with build, install, run, debug and check recipes and verify each recipe that does not change global tools runs

## 2. Continuous integration

- [x] 2.1 Add CI for Linux x86-64, Linux arm64 and Windows x86-64 and verify all three jobs pass on a pull request (macOS is tested locally)
- [x] 2.2 Add MSRV and `cargo-deny` jobs and verify a test branch that adds a GPL crate fails
- [x] 2.3 Add an OpenSpec job running `openspec validate --all --strict` and verify it fails on a malformed spec

## 3. Conformance harness

- [x] 3.1 Define and document the case manifest and verify the parser rejects missing reference, tolerance or provenance fields in unit tests
- [x] 3.2 Implement absolute and relative trajectory comparison with interpolation and verify it against synthetic passing and failing traces
- [x] 3.3 Implement the compatibility report (Markdown and JSON) and verify a snapshot test over a sample case set

## 4. Provenance

- [x] 4.1 Write `CONTRIBUTING.md` with the independence rules and pull-request declaration and verify the pull-request template links to it
- [x] 4.2 Add a check that rejects PDF files and files carrying MathWorks copyright headers and verify it with fixture files
