# Proposal

## Why

Users want to write physical models as text and reuse custom components they already own. Making the native language a superset of Simscape-language syntax gives existing authors a familiar start and avoids maintaining two unrelated front ends.

## What Changes

- Add the Scape language (`.scape`) with components, domains, functions, enumerations, inheritance, arrays and conditional sections.
- Accept `.ssc` files through a strict compatibility profile of the same parser.
- Evaluate constant MATLAB-style expressions used in declarations.
- Add the `rustscape` command with check, run and fmt.

## Capabilities

### New Capabilities

- `scape-language`: syntax and meaning of the native modelling language
- `simscape-compatibility`: which existing `.ssc` source is accepted and how differences are reported
- `command-line`: checking, running and formatting models from a terminal

### Modified Capabilities

None.

## Impact

New crates `rustscape-lang` and `rustscape-cli`. Defines the public file format, so later breaking changes need an edition.
