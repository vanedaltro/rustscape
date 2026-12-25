# Design

## Goals / Non-Goals

**Goals:**

- One description of a mechanism gives the same equations from every language.
- A mesh from any CAD program is enough to get mass, inertia, contact and a picture.

**Non-Goals:**

- A CAD kernel. STEP and formats of single programs are exported to meshes by the CAD program.
- Flexible bodies of any shape. Beams come first; reduced models from finite elements can follow.

## Decisions

- **The mechanism stays one block for the compiler.** Text is translated to the same description that Rust builds, so there is one set of equations to verify.
- **Contact between hulls uses one method for all pairs,** with a distance that changes smoothly enough for the implicit solver.
- **Beams are chains of sections with exact rigid motion** and elastic strains between them, which stays right for large turns.
- **The viewer is one file** with everything inside, because results are shared by mail and opened offline.

## Risks / Trade-offs

- Contact of edges and corners changes abruptly. Points of contact are therefore bounded in number and blended.
- Stiff beams have fast vibrations. The solver damps those it does not resolve; the guide says how to choose sections.
