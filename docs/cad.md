# Parts from CAD files

The crate `rustscape-step` reads solids from STEP files, which all CAD programs can write. For each solid it gives the mass, the centre of mass and the inertia, closed triangles for contact and films, and frames on holes, faces and edges for joints. It uses the types of [mechanisms](multibody.md), so a part from a drawing becomes a body in a few lines. A whole [assembly](#assemblies) becomes a mechanism in Scape, and its shapes suggest the joints. It is written in Rust alone and also builds for the browser.

The language [names parts of STEP files](#parts-in-the-language). The [command line](#on-the-command-line), Rust, C, C++, Python and Lua [list the parts, propose joints, write the mechanism and update it](#in-each-language). The [model editor](model-editor.md#parts-from-cad-files) shows the parts in space and does all of this with the mouse. Triangles and frames of single parts, as in the next sections, are for Rust alone, as the module `step` of `rustscape`.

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

## A robot to begin with

The folder [`docs/examples/robot`](examples/robot) has a robot arm from a STEP file: a base, two links and a gripper. `robot_arm.scape` is what [`rustscape cad`](#on-the-command-line) wrote from `robot_arm.step`, with the three joints that it proposed and a port for each of them. `joint_drive.scape` is a motor of 24 V with gears and a controller, and `moving_robot.scape` connects three of them with the arm:

```sh
rustscape run docs/examples/robot moving_robot --stop "8 s" --view robot.html
```

The [model editor](model-editor.md) has it under **Examples**, as *Robot arm from a CAD file, moved by motors*. It shows the diagram, the parts and the motion.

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

`part.spots(near, within)` goes the other way: of each kind it gives the nearest feature that is not farther from a place than `within`, if it is clear which one that is. Each comes with its frame, the most exact kind first. So a program can offer what is there when somebody points at a part. `part.patches()` has the triangles face by face, with their colours, to draw them.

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

Behind `#` is the name of the part. If several parts with solids have one name, `bolt#2` is the second of them, and `#7` is the seventh of all. Without `#`, the file must have a single part with solids. The path begins at the folder of the text and cannot leave it. A text that a program gives without a file, with `from_text` or `add_text`, has a path as its name, and the folder of this path counts: `/robots/arm.scape` finds `/robots/arm.step`, and `arm.scape` finds a file in the current directory. A program without files, such as a page in a browser, gives their contents with `Vocabulary::set_files`, and texts then see only these files. The [model editor](model-editor.md#parts-from-cad-files) does this; the page that runs models as text has no place for them, so such a text does not compile there. There is no `scale`, because the file says its unit.

Mass, centre and inertia come from the exact surfaces and either `density` or `mass`, whenever the text is compiled. So they are those of the file as it is now. If they cannot be computed, that is an error and never a wrong mass; `general(...)` then takes them by hand. `copy` is another body with the same mass and shape, so a part that is used many times is computed once.

A number such as `bolt#2` can mean another part after a new export. Texts that were [written from an assembly](#assemblies) have the volume, centre and moments of the shape in the mark behind each body. So compiling compares them for bodies that are named by number, and warns (`other-part`) if the shape is another one. [Update](#when-the-file-changes) the text then. It is only a warning, because the part itself may have changed too, and two parts of the same shape cannot be told apart like this. Without a mark, for example in a text of your own, nothing is noticed; give such parts names of their own in the CAD program.

## On the command line

`rustscape cad` does the four steps from a STEP file to a mechanism that [the next sections](#assemblies) explain:

```sh
rustscape cad parts arm.step --density '2700 kg/m^3'
rustscape cad write arm.step --density '2700 kg/m^3' --mass 'weight#1=5 g' -o arm.scape
rustscape cad joints arm.step
rustscape cad joints arm.step arm.scape --accept 1=shoulder --accept 2:fixed --accept 3:fixed --base stand --overwrite
```

`parts` shows volume, mass, centre and inertia of each part, and its holes, pins and flat faces. `joints` gives each proposal a number:

```text
1: revolute between stand and arm (confidence high, clear)
   a pin of `arm` with a radius of 4.95 mm is 10 mm deep in a hole of `stand` with a radius of 5 mm; faces on both sides keep it from sliding
```

`--accept NUMBER[:KIND][=NAME]` puts one of them into the text, and `--accept-clear` all that are clear. If the text names another STEP file than the one that you give, a warning says so (`other-file`). A joint is **clear** if its confidence is high, no other joint is proposed for its two bodies, and it is no pin that turns in several parts.

After a change of the file, `update` says what is different and shows the new text. It writes it only with `--overwrite`, or into another file with `--output`:

```sh
rustscape cad update arm.step arm.scape
rustscape cad update arm.step arm.scape --overwrite
```

A mass is a density such as `2700 kg/m^3`, a mass such as `0.8 kg`, or mass, centre and principal moments of inertia about the centre by hand, such as `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`. Three products of inertia can follow: Ixy, Iyz and Izx. [command-line.md](command-line.md#mechanisms-from-step-files) has the exit codes and the JSON.

## In each language

All languages have an `Assembly` with the same operations; [bindings.md](bindings.md#assemblies) lists them. Texts and masses are those of the command line. Nothing is written to a file. These programs do the same with `bindings/scenario/robot/arm.step`: they write a mechanism of aluminium, accept its first joint, and give the text to a project beside a motor.

Rust:

```rust
use rustscape::session::{Assembly, AssemblyOptions, JointChoice, Project};

let own = Assembly::open("robot/arm.step")?;
let text = own.write(&AssemblyOptions::with_density(2700.0))?.text;
let joints = [
    JointChoice::new(0).named("shoulder"),
    JointChoice::new(1).of_kind("fixed"),
    JointChoice::new(2).of_kind("fixed"),
];
let text = own.accept(&text, &joints, Some("stand"))?.text;
let mut project = Project::open("robot")?;
// The path that the text would have, so that it finds the STEP file.
project.add_text("robot/arm.scape", &text);
let model = project.model(Some("drive"), &[])?;
```

Python:

```python
import rustscape
from rustscape import JointChoice

arm = rustscape.Assembly("bindings/scenario/robot/arm.step")
for part in arm.parts(density=2700):
    print(f"{part.name}: {1e3 * part.mass:.2f} g")
for joint in arm.joints:
    print(joint.kind, *joint.bodies, joint.confidence)

text = arm.write(density=2700).text
joints = [JointChoice(0, "shoulder"), JointChoice(1, kind="fixed"), JointChoice(2, kind="fixed")]
text = arm.accept(text, joints, base="stand").text

project = rustscape.Project("bindings/scenario/robot")
project.add_text("bindings/scenario/robot/arm.scape", text)
run = project.model("drive").compile().simulate(stop=0.3)
run.run()
print(f"{run.value('arm.shoulder.w'):.2f} rad/s")

newer = rustscape.Assembly("bindings/scenario/robot/arm_new.step")
for change in newer.update(text, file="arm_new.step").changes:
    print(change.kind, *change.bodies)
```

```text
stand: 62.68 g
arm: 46.14 g
weight#1: 3.13 g
weight#2: 7.79 g
revolute stand arm high
revolute arm near high
revolute arm far high
114.78 rad/s
moved near
reshaped near
```

Lua, where joints count from 1:

```lua
local rustscape = require "rustscape"

local arm = rustscape.assembly("bindings/scenario/robot/arm.step")
print(arm:parts({ density = 2700 })[2].name, #arm:joints()) --> arm 3
local text = arm:write({ density = 2700 }).text
local joints = { { joint = 1, name = "shoulder" }, { joint = 2, kind = "fixed" }, { joint = 3, kind = "fixed" } }
text = arm:accept(text, joints, "stand").text
local project = rustscape.open("bindings/scenario/robot")
project:add_text("bindings/scenario/robot/arm.scape", text)
local run = project:model("drive"):compile():simulate { stop = 0.3 }
run:run()
print(string.format("%.2f", run:value("arm.shoulder.w"))) --> 114.78
local newer = rustscape.assembly("bindings/scenario/robot/arm_new.step")
for _, change in ipairs(newer:update(text, { file = "arm_new.step" }).changes) do
    print(change.kind, change.bodies[1])
end
--> moved near
--> reshaped near
```

C++:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  const std::string folder = "../bindings/scenario/robot";
  const auto arm = rustscape::Assembly::open(folder + "/arm.step");
  rustscape::AssemblyOptions options;
  options.density = 2700.0;
  std::string text = arm.write(options).text;
  text = arm.accept(text, {{0, "shoulder"}, {1, "", "fixed"}, {2, "", "fixed"}}, "stand").text;

  auto project = rustscape::Project::open(folder);
  project.add_text(folder + "/arm.scape", text);
  rustscape::Options running;
  running.stop = 0.3;
  auto run = project.model("drive").compile().simulate(running);
  run.run();
  std::printf("%.2f rad/s\n", run.value("arm.shoulder.w"));

  options.file = "arm_new.step";
  const auto newer = rustscape::Assembly::open(folder + "/arm_new.step");
  for (const auto &change : newer.update(text, options).changes) {
    std::printf("%s %s\n", change.kind.c_str(), change.bodies[0].c_str());
  }
}
```

```text
114.78 rad/s
moved near
reshaped near
```

C, where the lists are objects of their own:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  static const size_t places[] = {0, 1, 2};
  static const char *const kinds[] = {"", "fixed", "fixed"};
  static const char *const names[] = {"shoulder", "", ""};
  rustscape_assembly *arm = NULL;
  rustscape_assembly_options options;
  rustscape_assembly_joints *joints = NULL;
  rustscape_assembly_joint joint;
  rustscape_assembly_text *written = NULL, *accepted = NULL;
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  const char *text = NULL;
  size_t count = 0, index;

  must(rustscape_assembly_open("../bindings/scenario/robot/arm.step", &arm));
  must(rustscape_assembly_list_joints(arm, &joints, NULL));
  must(rustscape_assembly_joints_count(joints, &count));
  for (index = 0; index < count; ++index) {
    joint.size = sizeof joint;
    must(rustscape_assembly_joints_get(joints, index, &joint));
    printf("%s %s %s %s\n", joint.kind, joint.first, joint.second, joint.confidence);
  }
  must(rustscape_assembly_joints_release(joints));

  must(rustscape_assembly_options_init(&options, sizeof options));
  options.density = 2700.0;
  must(rustscape_assembly_write(arm, &options, &written));
  must(rustscape_assembly_text_get(written, &text));
  must(rustscape_assembly_accept(arm, text, places, kinds, names, 3, "stand", &accepted));
  must(rustscape_assembly_text_get(accepted, &text));

  must(rustscape_project_open("../bindings/scenario/robot", &project));
  must(rustscape_project_add_text(project, "../bindings/scenario/robot/arm.scape", text));
  must(rustscape_project_model(project, "drive", NULL, NULL, 0, &model));
  printf("the model is ready\n");

  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  must(rustscape_assembly_text_release(accepted));
  must(rustscape_assembly_text_release(written));
  must(rustscape_assembly_release(arm));
  return 0;
}
```

```text
revolute stand arm high
revolute arm near high
revolute arm far high
the model is ready
```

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

Each proposal has its reason in words, its features on both parts, their frames, a confidence, and in `others` what else the shapes permit. `clear` says whether nothing speaks against accepting it without a look. The confidence of a hinge is high if faces keep it from sliding in both directions, medium if in one, and low if in none, because it may then as well be a sleeve or a slide. It is low also for a hole much wider than its pin, or narrower. Notes name pairs that hold each other but suggest nothing, parts with no proposal at all, and pins that turn in several parts, where nobody can see in which of them they are fixed. Such pins are typical for bolts; accept one of their joints as `fixed`.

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

### Joints at places of your own

For a joint that nothing suggests, `assembly.between(kind, sides)` makes a proposal from two features that you name, each with the body it is on. `accept` then takes it like any other. The features must fit where the parts are in the file, so for a hinge both axes are in one line; otherwise an error says how far they are apart.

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

Your joints, names, comments and masses stay, also a joint that you wrote in place of `fixed` with its mark still behind it, and copies of bodies of your own. Messages say what needs a look: an accepted joint whose hole or face is gone (`no-feature`) keeps its old place, as does a joint whose place you changed (`own-place`), and a mass from the text stays though the shape is another one (`own-mass`). Masses and densities that you give with the update are for new parts only; a message says so if no new part needed them (`unused-mass`), and you change the others in the text. A joint finds its hole again near its old place, or anywhere on the part if it is the only one with its radius. If several parts with one name moved, each is taken for the nearest one, and a warning says so. Lines whose marks are gone are not compared with the file. A text with parts of several STEP files is refused, because those of the others would count as gone. If an equation still uses something that is gone, a warning shows the place (`unknown-name`), and the text does not compile until you change it.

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
- Joints are proposed from pins, holes and flat faces only, and never put into a text unasked. Only `--accept-clear` and `accept_clear` take several at once. Whether parts collide when they move is not checked.
- An assembly has at most 5000 uses of parts, 64 levels deep.
