# Proposal

## Why

The page shows one motor, and every other link leaves it. A visitor cannot try a model without installing Rust, and the documentation has no search.

## What Changes

- Models run in the browser, on the computer of the visitor.
- A gallery shows machines of several fields with their model files and results.
- The documentation is a part of the site, with search.
- Mechanisms can be turned and played.

## Capabilities

### New Capabilities

- `website`: what the public pages offer and what they must not do

## Impact

A new crate for the browser that is not published, `site/`, the workflow of the pages, and a recipe in the `justfile`. The engine changes only where it needs something that a browser does not have.
