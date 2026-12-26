# Parts from CAD files

The crate `rustscape-step` reads solids from STEP files, which all CAD programs can write. For each solid it gives the mass, the centre of mass and the inertia, closed triangles for contact and films, and frames on holes, faces and edges for joints. It uses the types of [mechanisms](multibody.md), so a part from a drawing becomes a body in a few lines. It is written in Rust alone and also builds for the browser.

For now it is a crate for Rust. The language, the command line and the other languages do not read STEP files yet.

## A part as a body

```rust
use rustscape_multibody::{BodyId, Joint, Mechanism};
use rustscape_step::{Feature, Model};

let model = Model::open("lever.step")?;
let lever = &model.parts()[0].solids()[0];

let mut mechanism = Mechanism::new("bench");
// Of steel, 7850 kg/m^3.
let body = mechanism.body("lever", lever.mass_properties(7850.0)?);
// The bore of 6 mm near x = 40 mm, with z along its axis.
let bore = lever.frame("hinge", &Feature::axis([0.04, 0.0, 0.0]).radius(0.003))?;
// Triangles for contact and films, at most 0.1 mm from the surfaces.
let mesh = lever.mesh(Some(1e-4))?;
```

All results are in SI units, whatever the file uses. `Model::read` takes the content of a file instead of its name, for example in a browser.

## What is read

- Files of AP203, AP214 and AP242 as text (`.step`, `.stp`). Compressed files (`.stpZ`), files with several parts in one archive, and STEP as XML are not read.
- Solids, also hollow ones, with these surfaces: planes, cylinders, cones, spheres, tori, B-splines with and without weights, extruded and revolved curves. Lines, circles, ellipses, parabolas, hyperbolas and B-splines may bound them.
- Units of length and angle, such as mm, inch, m and degrees. A file without a unit of length is an error, because its size is unknown; `Limits::length_unit` gives one, and then counts more than what the file says.
- Names and colours of solids and faces, and names of parts.
- The tree of assemblies: `model.roots()` are the parts on top, and `part.children()` those inside them, each with its name and its frame. A part that is used many times is there once.

A solid with a surface that is not known makes the whole file an error that names the part, the surface and its record. Shapes that are no exact solids, such as sheets, wires and triangles, are left out, and `model.warnings()` names each of them. If nothing else is in the file, that is an error too. Dimensions, tolerances and notes are ignored.

## Mass, centre and inertia

`mass_properties(density)` takes a density in kg/m^3 and `with_mass(mass)` a total mass in kg. Both compute integrals over the exact surfaces, not over triangles. Blocks, cylinders, cones, balls, rings, splines and solids with holes agree with closed forms to 1 part in 1e9.

`volume()` returns the volume and how much of it may be wrong. The error is an estimate and has two parts: that of the integrals, which is tiny, and that of the file. In files, edges often lie a little beside the surfaces that they bound, by some micrometres; then nobody knows the exact solid. If the volume may be wrong by more than 0.1 percent, `mass_properties` fails and names the face that is the least exact. Export the part with a finer tolerance then, or give the values by hand:

```rust
use rustscape_multibody::{Frame, MassProperties};

// 0.8 kg, with the moments about the centre of mass in kg*m^2.
let mass = MassProperties::principal(0.8, [2.0e-4, 3.0e-4, 4.0e-4]);
let mass = mass.placed(&Frame::at([0.02, 0.0, 0.0]));
```

## Triangles

`mesh(None)` makes triangles at most about a thousandth of the size of the solid from its surfaces, and `mesh(Some(deviation))` at most about this many m. They always enclose the solid without gaps, because faces share the points along their common edges; if that is not possible, an error says so. Use the mesh for contact and films, and `mass_properties` for the mass.

## Frames on features

A frame is found by geometry, never by the numbers or the order in the file, because both change with every export:

| Feature | Place | Frame |
|---|---|---|
| `Feature::axis` | on a round face or its axis | in the middle of the face along its axis, with z along the axis |
| `Feature::face` | on a face | on a flat face at the centre of its area, on others at the point nearest to the place; z points out of the solid |
| `Feature::circle` | on a round edge or its centre | at the centre, with z along the axis |
| `Feature::edge` | on a straight edge | in its middle, with z along the edge |
| `Feature::corner` | at a corner | there, with the axes of the part |

Round faces and edges are those that the file writes as circles, cylinders, cones, balls, rings, or curves that are revolved or extruded. If a program writes them as B-splines, they are not found as an axis or a circle. Places are in m, as the part sees them. `radius` chooses among round features to 1 part in 1000. The feature must be within 2 percent of the size of the solid, or within the distance of `within`.

An axis has no direction of its own, so z is the one whose largest component is positive. Where only z is known, x is chosen from z alone and is the same after every export.

A cylinder keeps its frame if a program writes it as two halves, in other units or with another origin. If the feature is gone, the error names the frame and lists the nearest features of the same kind with their distances. If several are equally near, that is an error too, and no guess is made.

## Limits and errors

Files may come from anywhere, so reading ends with an answer or an error:

- `Limits::bytes` is the largest size of a file, usually 100 MiB. A file of this size with 50 000 solids takes about 2 s and 700 MB of memory to read on a laptop.
- `Limits::work` bounds the computation for each result of a solid. It counts steps and no time, so all computers decide the same. On a laptop, the worst damaged file that was found needed half a minute for the usual 200 million. All public parts below need far less.
- Lists inside each other, parts in assemblies and the triangles of one face have fixed limits.

[Messages](language/diagnostics.md#parts-from-cad-files) lists all codes.

## Compared with another program

These public files were read here and with the geometry kernel Open CASCADE 8.0.1, which rustscape does not contain:

| Files | Written by | Solids | Largest difference of a volume |
|---|---|---|---|
| 32 test models of NIST, AP203 and AP242 | programs that the files do not name | 32 | 0.007 % |
| 11 samples of STEPcode, AP214 | CATIA V5, I-DEAS, CoCreate Modeling, Open CASCADE | 17 | 0.006 % |
| 10 samples of truck, AP203 and AP214 | Onshape, FreeCAD, Open CASCADE | 16 | 0.001 % |
| 25 parts of the library of FreeCAD, AP214 | FreeCAD, and SolidWorks for one | 105 | 0.001 % |

`crates/rustscape-step/tests/files/fetch.sh` fetches 20 of these files, and the test `public_parts` compares them again. In assemblies, the number of solids and the centre of all of them agree as well.

Four files need a remark:

- For `HEAD_BACK.stp`, the other program finds only half the volume. The file has an inner half ball whose outside it takes for its inside. The areas of this symmetric part are right only here, so the table and the test leave it out.
- The centres of two parts differ by up to 2 percent of their size. One is symmetric and the other round. Only the results here are so too, and finer and finer triangles lead to them.
- `nist_ftc_08_asme1_ap242-e1-tg.stp` has only triangles and is refused.

## What it does not do

- Parts are read only. Nothing is written and no shape is changed.
- Very uneven solids, for example with a face whose border touches itself in one point, may have a mass but no triangles. The error names the face.
- Faces that touch without sharing an edge in the file are not sewn together; such a solid is an error that names the open edge.
- Joints are not guessed from an assembly, and a changed assembly is not compared with an old one.
