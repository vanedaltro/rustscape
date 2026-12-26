# Proposal

## Why

The mass, inertia and joints of a machine are in its CAD files. Today a user must export each part as a mesh, find out where its axes are, and write the joints by hand. Simscape reads STEP files and assemblies directly.

## What Changes

- Read parts from STEP files, with exact surfaces, names, colours and units.
- Compute mass, centre and inertia from a density, and place frames on faces, edges and points.
- Read assemblies as mechanisms, with bodies in their places, and let the user state the joints between them.
- Read a changed file again without losing joints and settings.
- Show parts and choose faces in the model editor.

## Capabilities

### New Capabilities

- `cad-geometry`: parts from STEP files with their mass and frames
- `cad-assemblies`: mechanisms from assemblies

### Modified Capabilities

None.

## Impact

A new crate for STEP and its surfaces, used by `rustscape-multibody`; a new kind of body in the language of mechanisms; commands and calls in every language; a view in the model editor.
