# Design

## Context

A trial with the crate `monstertruck-io` 0.4.3 (Apache-2.0, only Rust, builds for WebAssembly) read ten public files. It read the records, names, placements and assemblies of eight. Its triangles were closed for simple solids, but had gaps for most parts from a real CAD program, and a sphere and a torus ended in a crash or used more than 2 GB.

## Goals / Non-Goals

**Goals:**

- Parts from common CAD programs give the right mass without repair by hand.
- What a file does not say, such as a joint, is asked for and not guessed silently.

**Non-Goals:**

- Drawing or changing parts. The project is not a CAD program.
- The own formats of CAD programs, which need their licensed libraries. All of them write STEP.
- Reading the files that other products use to describe assemblies for simulation.
- Joints from the constraints of a CAD program. STEP files from common programs do not have them.

## Decisions

- **STEP first,** with the parts of AP203, AP214 and AP242 that describe solids, assemblies, names, colours and units.
- **Our own code reads the records and makes the triangles.** The parser below `monstertruck-io` ends the whole program on about 10,000 nested lists, so it cannot read files of strangers. Neighbouring faces share the points of their common edge, so a closed solid gives a closed mesh. Only the triangulation in the plane uses a library.
- **Mass comes from the surfaces,** by integrals over the faces, with an estimate of the error. A solid whose estimate is above 0.1 percent of its volume gives an error that names the face; mass and inertia can then be given by hand.
- **Frames name a feature by its geometry,** such as the axis of a hole near a point, and not by its number in the file, which changes with every export.
- **Joints can be proposed.** Two parts that share the axis of a pin and a hole get a proposal of a hinge, which the user accepts or not. Nothing moves until a joint is stated.
- **An assembly becomes a text** in the language of mechanisms, which the user keeps and changes. The geometry stays in the STEP file.

## Risks / Trade-offs

- STEP is large, and programs write it differently. A set of public files from several programs is read in the tests, with the volume that another program computes.
- Files come from strangers. Reading has limits of size, time and memory, and never ends in a crash.
- Contact uses the convex hull of a part, as for meshes.
