# Tasks

## 1. Syntax

- [x] 1.1 Implement the lexer with MATLAB-style continuation, comments and transpose rules and verify a token corpus
- [x] 1.2 Implement the lossless parser with recovery and verify every corpus file reprints byte for byte
- [x] 1.3 Fuzz the parser for one CPU-hour in scheduled CI and verify it never panics
- [x] 1.4 Write the grammar reference in `docs/language/` and verify every example in it parses in CI

## 2. Meaning

- [x] 2.1 Implement namespaces, imports and file layout and verify resolution and conflict cases
- [x] 2.2 Implement members, attributes, access rules and branches and verify accepted and rejected declarations
- [x] 2.3 Implement the constant evaluator and verify each allowed function against hand-computed results
- [x] 2.4 Implement equations, `let`, intermediates and conditionals and verify the equation-count rule on mismatched branches
- [x] 2.5 Implement inheritance, composites, arrays, loops and conditional sections and verify a parameterised 100-section ladder
- [x] 2.6 Implement inherited-member overrides, port arrays and element-wise conditionals and verify each accepted and rejected case
- [x] 2.7 Implement functions, enumerations and assertions and verify that time-dependent functions are rejected
- [x] 2.8 Implement gridded lookup in one to four dimensions and scattered lookup in two and three and verify values at and beyond the edges

## 3. Compatibility

- [x] 3.1 Implement the `.ssc` profile and verify Scape-only syntax is rejected with a migration hint
- [x] 3.2 Write 60 original `.ssc` cases covering the matrix in `docs/compatibility.md` and verify the report marks each feature

## 4. Command line

- [x] 4.1 Implement `check`, `run` and `fmt` and verify exit codes, JSON diagnostics and formatter idempotence
- [ ] 4.2 Write a tutorial from RC circuit to custom domain and verify its commands run in CI
- [x] 4.3 Make the command line the default binary in the `justfile` and verify `just install` provides `rustscape`
