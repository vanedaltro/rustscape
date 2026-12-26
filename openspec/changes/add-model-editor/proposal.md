# Proposal

## Why

The site lets visitors run a model in text. Many engineers think in block diagrams, and nobody can yet build a machine from the library without knowing the names of its parts. An editor with text and diagram side by side, in a browser and without installing anything, is the shortest way to try the whole library.

## What Changes

- Add an editor in Rust with GPUI for models in Scape, as text and as a block diagram of the same model.
- Offer every part of the library and of the packages in a searchable palette, with its documentation and its parameters.
- Run models in the editor, with curves, messages, energy, faults and the motion of mechanisms.
- Publish it as a page of the site in WebAssembly, and build the same program for the desktop.

## Capabilities

### New Capabilities

- `diagram-editing`: changes of a model through its diagram, written into its text
- `model-editor`: the program with text, diagram, palette and results

### Modified Capabilities

None. The page with the text editor stays for small screens, screen readers and browsers without WebGL.

## Impact

A new crate for changes of diagrams, more requests in `rustscape-web`, a separate workspace `editor/` with the program, and a step in the build of the site. The engine and its other users get no new dependency.
