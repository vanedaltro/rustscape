# Parts from CAD files

The crate `rustscape-step` reads solids from STEP files, which all CAD programs can write. For each solid it gives the mass, the centre of mass and the inertia, closed triangles for contact and films, and frames on holes, faces and edges for joints. It uses the types of [mechanisms](multibody.md), so a part from a drawing becomes a body in a few lines. A whole [assembly](#assemblies) becomes a mechanism in Scape, and its shapes suggest the joints. It is written in Rust alone and also builds for the browser.

The language [names parts of STEP files](#parts-in-the-language). All else is for Rust so far, as the module `step` of `rustscape`; the command line and the other languages cannot make mechanisms from STEP files yet.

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

Round faces and edges are those that the file writes as circles, cylinders, cones, balls, rings, or curves that are revolved or extruded. Cylinders are also found if a program writes them as B-splines; other round faces and circles written like that are not. Places are in m, as the part sees them. `radius` chooses among round features to 1 part in 1000. The feature must be within 2 percent of the size of the solid, or within the distance of `within`.

An axis has no direction of its own, so z is the one whose largest component is positive. Where only z is known, x is chosen from z alone and is the same after every export.

A cylinder keeps its frame if a program writes it as two halves, in other units or with another origin. If the feature is gone, the error names the frame and lists the nearest features of the same kind with their distances. If several are equally near, that is an error too, and no guess is made.

## Parts in the language

In a mechanism in Scape, `mesh` takes a part of a STEP file as well as a [file with triangles](multibody.md#meshes):

```scape
mechanism bench
  bodies
    lever = mesh('parts/gearbox.step#lever', density = {7850, 'kg/m^3'});
    spare = copy(lever);
  end
  joints
    hinge = revolute(ground, lever, [0 0 1]);
    stand = fixed(ground, spare, on_parent = {[200 0 0], 'mm'});
  end
end
```

Behind `#` is the name of the part. If several parts with solids have one name, `bolt#2` is the second of them, and `#7` is the seventh of all. Without `#`, the file must have a single part with solids. The path begins at the folder of the text and cannot leave it. A page in a browser has no files, so such a text does not compile there. There is no `scale`, because the file says its unit.

Mass, centre and inertia come from the exact surfaces and either `density` or `mass`, whenever the text is compiled. So they are those of the file as it is now. If they cannot be computed, that is an error and never a wrong mass; `general(...)` then takes them by hand. `copy` is another body with the same mass and shape, so a part that is used many times is computed once.

## Assemblies

A file says where its parts are, but not how they move. So a mechanism is made in steps:

```rust
use rustscape::step::{Assembly, Chosen, Model, Writing};

let assembly = Assembly::new(Model::open("door.step")?)?;
// A mechanism with the name `door`, all of steel.
let written = assembly.write(&Writing::new("door", "door.step", 7850.0))?;
for proposal in &assembly.propose().proposals {
    println!("{} ({}): {}", proposal.kind.word(), proposal.confidence, proposal.reason);
}
```

`Writing::file` is the path of the STEP file as the text shall name it, relative to the folder of the text. `Writing::mass` gives a single part another density, a total mass, or mass, centre and inertia by hand. The text looks like this:

```scape
mechanism door
  parameters
    density = {7850, 'kg/m^3'};  % Of all parts with nothing else @(density)
  end
  bodies
    frame = mesh('door.step#frame', density = density);  % @(in 'frame' at [0 0 0 0 0 0] is [...])
    wing = mesh('door.step#wing', density = density);  % @(in 'wing' at [20 20 -5 0 0 30] is [...])
  end
  joints
    frame_place = fixed(ground, frame);  % @(place 128823159)
    wing_place = fixed(ground, wing, on_parent = {[20 20 -5], 'mm'}, turn_parent = {[0 0 30], 'deg'});  % @(place 2871100214)
  end
end
```

- Each use of a part is a body of its own, held by `fixed` at its place in the file, so nothing moves. A note names the bodies that still wait for a joint.
- Names come from the file. They are made valid and unique: `table top (oak)` becomes `table_top_oak`, and a second `bolt` becomes `bolt_2`.
- The marks `@(...)` in the comments say where in the file a body comes from and what its shape was. They are needed to [read a changed file](#when-the-file-changes). All else in the text is yours to change, also the names and the rest of the comments.

A use of a part that is scaled or mirrored is refused, since the file then means another solid.

### Proposed joints

`propose` compares the shapes at their places in the file and changes nothing. It finds:

| Shapes | Joint |
|---|---|
| A pin in a hole around one axis | `revolute` |
| The same with a second pin beside it, or with a flat face that keeps it from turning | `prismatic` |
| Flat faces in two or more directions that leave one way open | `prismatic` |

Each proposal has its reason in words, its features on both parts, their frames, a confidence, and in `others` what else the shapes permit. The confidence of a hinge is high if faces keep it from sliding in both directions, medium if in one, and low if in none, because it may then as well be a sleeve or a slide. It is low also for a hole much wider than its pin, or narrower. Notes name pairs that hold each other but suggest nothing, parts with no proposal at all, and pins that turn in several parts, where nobody can see in which of them they are fixed. Such pins are typical for bolts; accept one of their joints as `fixed`.

A gap of up to 12 percent of the radius of a hole, or of up to 1 percent of the size of the smaller part between flat faces, still counts as contact. Balls in sockets, threads and gears are not found.

### Accepted joints

```rust
use rustscape::step::{Chosen, JointKind};

let found = assembly.propose().proposals;
let hinge = Chosen::new(&found[0]).named("hinge");
let bolt = Chosen::new(&found[1]).of_kind(JointKind::Fixed);
let text = assembly.accept(&written.text, &[hinge, bolt], Some("frame"))?.text;
```

The joint takes the place of `fixed`, and both bodies stay where the file has them while its motion is zero. The last argument is the body from which the others are reached; it keeps its place. Without it, a joint can only be added to bodies that hang on something already, and otherwise an error asks for it. If two bodies are connected already, the joint closes a loop and goes to `constraints`. For a loop of hinges in a plane, compiling then notes that some of its conditions follow from the others (`redundant-constraint`); the motion is right.

### When the file changes

`assembly.update(text, &Updating::default())` brings a text up to date with a newer file. The result has the text, a list of changes, and messages:

| In the file | In the text |
|---|---|
| A part has another shape | Its mass follows by itself; the change names the volumes before and now |
| A part is at another place | Its place and the joints on it follow |
| A new part | A new body at its place, with the density of the text |
| A part is used once more | A copy of the body that has this part already, with its mass |
| A part is gone | Its body goes, and a copy of it takes over its declaration with the mass that you gave. What names it, such as joints and sensors, becomes a comment, and what hung on it falls back to its place in the file |
| A part has another name, but the same shape and place | The body keeps its name, and all that names the part, such as shapes for contact, follows |

Your joints, names, comments and masses stay, also a joint that you wrote in place of `fixed` with its mark still behind it, and copies of bodies of your own. Messages say what needs a look: an accepted joint whose hole or face is gone (`no-feature`) keeps its old place, as does a joint whose place you changed (`own-place`), and a mass from the text stays though the shape is another one (`own-mass`). A joint finds its hole again near its old place, or anywhere on the part if it is the only one with its radius. If several parts with one name moved, each is taken for the nearest one, and a warning says so. Lines whose marks are gone are not compared with the file. A text with parts of several STEP files is refused, because those of the others would count as gone. If an equation still uses something that is gone, a warning shows the place (`unknown-name`), and the text does not compile until you change it.

Nothing is guessed about masses: if a new part needs a density and the text has no parameter with the mark `@(density)`, the update is an error until `Updating::density` gives one. An update with a file that did not change gives the same text.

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

`crates/rustscape-step/tests/files/fetch.sh` fetches 20 of these files, and the test `public_parts` compares them again. In assemblies, the number of solids and the centre of all of them agree as well, and so do those of the mechanisms that are written from these files.

Four files need a remark:

- For `HEAD_BACK.stp`, the other program finds only half the volume. The file has an inner half ball whose outside it takes for its inside. The areas of this symmetric part are right only here, so the table and the test leave it out.
- The centres of two parts differ by up to 2 percent of their size. One is symmetric and the other round. Only the results here are so too, and finer and finer triangles lead to them.
- `nist_ftc_08_asme1_ap242-e1-tg.stp` has only triangles and is refused.

## What it does not do

- Parts are read only. Nothing is written and no shape is changed.
- Very uneven solids, for example with a face whose border touches itself in one point, may have a mass but no triangles. The error names the face.
- Faces that touch without sharing an edge in the file are not sewn together; such a solid is an error that names the open edge.
- Joints are proposed from pins, holes and flat faces only, and never put into a text unasked. Whether parts collide when they move is not checked.
- An assembly has at most 5000 uses of parts, 64 levels deep.
