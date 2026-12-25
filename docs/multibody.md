# Mechanisms and robots

A mechanism has rigid bodies in space, joints between them, and contacts. Its joints have the same ports as a shaft or a slide of the [library](library/README.md), so an electric motor, a gear or a hydraulic cylinder drives an arm in one run, with one set of equations. A mechanism is a text like any other model, or is built in Rust, or read from a robot description in URDF. All three give the same equations.

## An arm in text

```scape
mechanism arm
% An arm with one link
  parameters
    length = {0.5, 'm'};
    m = {3, 'kg'};                  % Mass of the link
    first = {-60, 'deg'};           % Angle at the start
  end
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    upper = block(m, [length, {[0.04 0.04], 'm'}], at = length/2 * [1 0 0]);
  end
  joints
    % Gravity points against z. About -y, angles grow from x to z.
    shoulder = revolute(ground, upper, [0 -1 0], start = first, damping = {0.05, 'N*m*s/rad'});
  end
  ports
    motor = joint(shoulder);
  end
  sensors
    tip = point(upper, length * [1 0 0]);
  end
end
```

In a file `arm.scape`, this runs, is checked, formatted, drawn and documented as every component:

```text
rustscape run arm.scape --set length=0.6 --stop "2 s"
rustscape check arm.scape
rustscape diagram arm.scape
```

A component of the same directory uses it as `robot = arm(length = {0.6, 'm'})` and connects `robot.motor` to a motor. C, C++, Python and Lua open the directory as any project and need no function for mechanisms. [Mechanisms in text](language/mechanisms.md) lists all words, and `docs/examples/mechanisms` has an arm with a motor, an arm that follows a motion, a hoist, a lift with a lead screw and a cart on a track.

A mistake is shown where it is in the file. If a joint names a body that does not exist, the message lists those that do.

## An arm with a motor in Rust

```rust
use rustscape::multibody::{BodyId, Frame, Joint, MassProperties, Mechanism};
use rustscape::session::{CompileOptions, Options, Project};

let mut arm = Mechanism::new("arm");
// A rod of 3 kg along x whose end is at the origin of the body.
let rod = MassProperties::block(3.0, [0.5, 0.04, 0.04]).placed(&Frame::at([0.25, 0.0, 0.0]));
let upper = arm.body("upper", rod);
// Gravity points against z. About -y, angles grow from x to z.
let hinge = Joint::revolute([0.0, -1.0, 0.0]).damped(0.05);
let shoulder = arm.joint("shoulder", BodyId::GROUND, upper, hinge);
arm.port(shoulder);

let mut project = Project::from_text("bench.scape", "
component bench
    components
        robot = arm(shoulder_start = {-1, 'rad'});
        battery = foundation.electrical.sources.dc_voltage(v0 = {24, 'V'});
        winding = foundation.electrical.elements.resistor(R = {0.5, 'Ohm'});
        machine = foundation.electrical.elements.rotational_converter(K = {0.8, 'V*s/rad'});
        ground = foundation.electrical.elements.reference;
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(battery.p, winding.p);
        connect(winding.n, machine.p);
        connect(machine.n, battery.n, ground.V);
        connect(machine.R, robot.shoulder);
        connect(machine.C, frame.W);
    end
end");
project.add_mechanism(arm);

let model = project.model(None, &[])?.compile(&CompileOptions::default())?;
let mut run = model.simulate(&Options::until(0.5))?;
run.run()?;
assert!(run.value("robot.shoulder.q", Some("deg"))? > 0.0);
# Ok::<(), rustscape::session::Error>(())
```

The mechanism is a component with its name. Each port is a node of `foundation.mechanical.rotational` or `foundation.mechanical.translational`, and a joint with one motion has a parameter for its position at the start, such as `shoulder_start` in rad or m. Other values are fixed when the mechanism is built.

`crates/rustscape/examples/robots.rs` has two robots on wheels with motors: one keeps its balance on two wheels, the other drives and turns on four. `cargo run --example robots DIRECTORY` writes films of them.

## Bodies and joints

Everything is in SI units, and gravity is 9.80665 m/s^2 against z unless `set_gravity` changes it. The mass properties of a body come from numbers, from a sphere, block, cylinder, tube or capsule, or from the corners and triangles of a solid with a density.

| Joint | Motions | Positions |
|---|---|---|
| `fixed` | 0 | |
| `revolute` | 1 | Angle in rad |
| `prismatic` | 1 | Distance in m |
| `cylindrical` | 2 | Angle, distance |
| `universal` | 2 | Two angles |
| `planar` | 3 | Two distances, angle |
| `spherical` | 3 | Quaternion with the scalar first |
| `free` | 6 | Place, then a quaternion |
| `curve` | 1 | Way along a smooth curve in m |

In Rust, `screw` adds a `cylindrical` joint whose motions a thread ties together. In text it is a joint of its own.

`on_parent` and `on_child` say where a joint is on its two bodies. Each motion can have damping, friction, a spring and limits; a limit is a stiff spring with damping.

A tree of bodies has one joint for each body. What closes a loop is given with `close`, which takes a joint, or with `rod`, which keeps the distance of two points. `gear` ties one joint to another. `assemble` then looks for positions that close all loops, near the start of each joint, and names the worst loop and its gap if there are none. Loops can hold something twice, as a flat linkage of hinges does in space. This is reported as a note, and the forces that are not unique are the smallest that suffice.

## Screws, racks, belts, cables and curves

| Rust | Text | Is |
|---|---|---|
| `screw` | `screw` in `joints` | A thread. `lead` is the way for one turn |
| `rack` | `rack` | A pinion moves a slide |
| `belt` | `belt` | A belt around two pulleys whose axes keep their distance, open or crossed |
| `cable` | `cable` | A taut cable from an end over rings and pulleys to another end, whose ends can be wound on drums |
| `Joint::curve` | `curve` in `joints` | A bead on a wire: the body moves along a curve and does not turn |
| `follow` | `on_curve` | A point of a body stays on a curve while the body turns freely |

None of them has friction or slips by itself, so what goes in at one side comes out at the other; damping and friction belong to the joints. Each reports its effort: `load` of a screw, a rack, a belt or a gear is what acts on the joint that is named first, and `tension` is that of a cable. The `load` of a screw is in the constraint `<name>_thread`.

A cable is always taut and keeps its length: it can also push, which its `tension` shows with a value below zero. A real cable would hang loose there, so look at the sign. Its pulleys lie in one plane, whose normal is given. A pulley whose own inertia matters needs a cable on each side, both wound on it.

A curve goes smoothly through the given points; its first and second derivatives have no jumps. `q` of the joint is the sum of the straight distances between the points up to the place, not exactly the length of the curve, and its velocity is that of `q`. A sensor gives the true speed. A position beyond an end of an open curve is on the straight line that continues it.

## Given motions

A joint can follow a motion that is known, and reports what this takes. In Rust it is `drive(joint, motion, value)` with an expression of time, in text a setting:

```scape
mechanism wiper
  parameters
    swing = {40, 'deg'};
    rate = {3, 'rad/s'};
  end
  bodies
    blade = block({0.4, 'kg'}, {[0.6 0.02 0.01], 'm'}, at = {[0.3 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, blade, [0 -1 0], follow = swing * sin(rate * time));
  end
end
```

`hinge.effort` is the torque that the drive needs, also against damping and friction in the joint. The value has to be smooth: its speed and acceleration are taken from it. A joint that follows a motion cannot start elsewhere. If loops or other drives already decide how the joint moves, the error `over-driven` names a drive to leave out.

## Ports

| Function | Port |
|---|---|
| `port`, `port_on` | A motion of a joint. The effort acts on the child and in the opposite sense on the parent |
| `spin_port` | Rotation of a body about an axis that is fixed to it; also a gyroscope |
| `push_port` | Motion of a point of a body in a direction of the ground |
| `line_port` | Distance of two points, for a cylinder or a cable |

## Results

| Name | Is |
|---|---|
| `shoulder.q`, `shoulder.w` or `.v` | Position and velocity of a joint with one motion |
| `free.q1`, `free.v1`, ... | The same for a joint with several |
| `free.Q0` to `.Q3`, `.wx`, `.wy`, `.wz` | Quaternion, and turning as the child sees it |
| `shoulder.t`, `slide.f` | Effort at a port |
| `grip.gap`, `grip.push` | Distance at a contact, negative where the shapes overlap, and the normal force; with a number if there are several points, such as `grip.gap1` |
| `tip.x`, ..., `tip.vz` | Place and velocity of a point that `observe` names, or a sensor `point` in text |
| `tip.ax`, `tip.ay`, `tip.az` | Its acceleration, with `sense` in Rust or `acceleration = true` in text |
| `bearing.fx`, ..., `bearing.tz` | Force and torque that the parent of a joint exerts on the child at the joint, along the axes that the joint has on the parent. `sense_force` in Rust, a sensor `force` in text |
| `shoulder.effort` | What a given motion takes; with a number if the joint has several motions |
| `rope.tension`, `gears.load` | Effort of a cable, or of a gear, rack, belt or screw |

## Contact

`contact` lets two shapes of two bodies touch. The bodies are slightly compliant, and friction grows with the speed of sliding up to a small creep, 0.01 mm/s unless you change it. A block on a slope that friction can hold therefore moves less than 1 mm in 10 s. The end of a cylinder that tilts by less than 0.02 rad does not touch at its rim but nearer to its axis, so a standing cylinder leans a little under a load beside its centre.

All shapes can touch each other, except two planes. Two solids of which none is a plane or a sphere touch over an area, along a line or in a point, and one method finds this for all of them:

1. The direction of the contact is the one in which the solids overlap least. It is the normal of a side, or at right angles to an edge or a rim of each solid. Two blocks try all 15 such directions; for hulls and round solids, those near the best one are tried several times. For blocks and hulls, the distance along the direction was that of the true best one within rounding in tests with random solids. Solids with a rim can touch a little early: among 2500 random pairs with a cylinder, 0.2 to 2 m large, 5 did so by more than 1 mm, and the worst by 4.4 mm.
2. Seen along this direction, the side of one solid covers a part of a side of the other. The ends of the pieces of edges that surround this part share the force, each by its depth and by the length of its piece. At a side that tilts by less than 0.01 rad, the direction follows the side.

The force is `stiffness` times the largest overlap, so a side that lies level carries the same load with the same overlap as a corner. Such a contact has one `gap`, one `push` and the sum of friction, whatever the number of places. It costs far more computing than one with a plane, and two hulls take the longest: a block and a ball that fall on another block needed 9 s of computing for one simulated second. If a floor is large and level, use a plane.

This force does not come from a potential, unlike that of a block on a plane. With `braking` at zero or close to it, a body can therefore gain or lose energy when it bounces on another solid: up to 15% in 32 drops from 0.25 m that were followed for 1.5 s. With a braking of 0.1 s/m, these drops gained nothing; the usual value is 100 s/m.

A hull that touches anything but a plane or a sphere keeps 32 corners, with a warning `simplified-hull` that says how far the others stood out, and its corners must not lie in one plane.

Sticking at such a small creep is close to what numbers with 16 digits can resolve. If a run with contact is slow or stops because its steps became too small, use a relative tolerance of 1e-4 to 1e-6 rather than a smaller one, or a larger `creep`. A cylinder that rolls around on its rim is still slow with a relative tolerance of 1e-8 or less.

A closed loop whose bars all lie in one line, such as a flat parallelogram, can lock or go on in more than one way, and the equations do not say in which. A run that comes to such a position ends with an error that says so. Stop before it, or add what decides the way, such as an elastic bearing.

## Moments without a run

An assembled mechanism also answers questions about single moments:

| Function | Gives |
|---|---|
| `forward_dynamics` | Accelerations for efforts, with a cost that grows in proportion to the number of bodies |
| `inverse_dynamics` | Efforts for accelerations |
| `inverse_kinematics` | Positions that bring bodies to places, or the closest ones with the remaining distance |
| `reactions` | Forces and torques in all joints |
| `pose`, `velocity`, `energy`, `momentum` | What their names say |

## Robots from files

```text
rustscape run bench.scape --robot arm.urdf --stop "2 s"
```

In Rust, C, C++, Python and Lua, `add_robot` of a project does the same: the first link is fixed to the ground, and each driven joint has a port. A robot whose name is a word of Scape, such as `end`, runs alone but cannot be a part of a component; the error `reserved-name` says so. `Robot::open` has more choices, such as a robot that stands freely on the ground.

| URDF | Here |
|---|---|
| Links, inertias, all kinds of joints, `mimic` | Read |
| `limit` | Stops for the position. Effort and velocity are in `Robot::drives`, but nothing enforces them |
| `dynamics` | Damping and friction |
| Boxes, spheres, cylinders | Shown, and used for contact with the ground |
| Meshes | The same, if a folder with their files is given |
| Transmissions, extensions for other programs | Left out, with a warning that names them |

Descriptions often name files with meshes. They are read only if you say in which folder they are: `--robot arm.urdf --meshes robots` on the command line, `Import::meshes` with `add_robot_with` in Rust, and an argument of `add_robot` in the other languages. A path `package://arm/meshes/base.stl` is then `robots/arm/meshes/base.stl`, or `meshes/base.stl` if the folder itself is called `arm`. Other paths begin where the description is. Nothing outside the folder is opened, also not through links in it, and nothing is fetched from a network. A mesh that cannot be used is left out with the warning `urdf-mesh`, which says why; masses always come from `inertial`.

Many published files have inertias that no body can have. They are changed as little as possible, with a warning if that matters. xacro files must be expanded first.

## Meshes

A mesh is a surface of triangles from a file: STL as text or binary, OBJ, or glTF 2.0 as `.gltf` or `.glb`. In a mechanism in text, `mesh` is a kind of body and of shape:

```scape
mechanism lever
  bodies
    arm = mesh('parts/arm.stl', {1, 'mm'}, density = {2700, 'kg/m^3'});
  end
  joints
    hinge = revolute(ground, arm, [0 -1 0]);
  end
end
```

The path begins at the folder of the model and cannot leave it. The second setting is the length that a unit in the file has, since STL and OBJ do not say it; glTF is in metres. The axis y of glTF, which points upwards there, becomes z.

In Rust, `Mesh::open` reads a file and `mass_properties` gives mass, centre and inertia of the space inside for a density:

```rust
use rustscape::multibody::Mesh;

// The corner of a cube with edges of 1 m, cut off.
let corners = vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
let faces = vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
let mesh = Mesh::new("corner", corners, faces)?;
let own = mesh.mass_properties(600.0)?;
assert!((own.mass - 100.0).abs() < 1e-9 && (own.centre[0] - 0.25).abs() < 1e-12);
# Ok::<(), rustscape::Diagnostic>(())
```

A mass from a density needs a closed surface whose triangles face outwards. If an edge belongs to one triangle only, the error `open-mesh` names its place. Corners that differ by less than a millionth of the size are taken as one. A surface that is inside out everywhere is turned round, and holes inside a body count as holes. A part beside the others that is inside out is an error. Whether a surface cuts through itself is not checked.

Contacts use the convex hull of a mesh, so a hole or a hook does not catch anything; give such a body several simpler shapes. As for other hulls, [at most 32 corners](#contact) touch. A file has at most 100 MiB and 2 million triangles. Compressed glTF, its materials and textures, and moving parts are not read.

## A page with the motion

```text
rustscape run crane.scape --stop "5 s" --view crane.html --plot "load.*"
```

This writes one HTML file, which shows the mechanisms of the model with the plots that `--plot` chooses beside them. Everything is inside, so it needs no network, works from a folder or an attachment, and any browser with WebGL 2 opens it. Drag to turn the scene, drag with Shift or the right button to move it, and use the wheel or two fingers to zoom. The slider and the plots choose the time, and `Follow` keeps a body in the middle.

In the other languages this is `save_view(path, plots, title)` of a simulation:

```rust
use rustscape::session::{CompileOptions, Options, Project, ViewOptions};

let text = "mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end";
let model = Project::from_text("pendulum.scape", text).model(None, &[])?;
let mut run = model.compile(&CompileOptions::default())?.simulate(&Options::until(2.0))?;
run.run()?;
let path = std::env::temp_dir().join("rustscape-pendulum.html");
run.save_view(&path, &ViewOptions::plotting(&["hinge.q"]))?;
# std::fs::remove_file(path).ok();
# Ok::<(), rustscape::session::Error>(())
```

Bodies look as in films. Several mechanisms of a model are drawn in the same space, each from its own ground. The positions of the joints must be recorded, as they are by default. A page keeps up to 3000 moments, fewer with more than 200 bodies, and has up to 40 plots and a million triangles.

## Films

`record` collects moments, and `to_glb` writes them as a glTF file with the shapes that `show` gave to the bodies:

```rust
use rustscape::multibody::{BodyId, Joint, MassProperties, Mechanism, Shape};

let mut m = Mechanism::new("top");
let ball = m.body("ball", MassProperties::sphere(1.0, 0.1));
m.show(ball, Shape::Sphere { radius: 0.1 }, [0.9, 0.4, 0.1, 1.0]);
m.joint("slide", BodyId::GROUND, ball, Joint::prismatic([1.0, 0.0, 0.0]));
let top = m.assemble().map_err(rustscape::session::Error::from)?;

let mut film = top.record();
for step in 0..=25 {
    let time = 0.04 * f64::from(step);
    let mut state = top.start();
    state.positions[0] = time;
    film.add(time, &state)?;
}
assert!(film.to_glb()?.starts_with(b"glTF"));
# Ok::<(), rustscape::session::Error>(())
```

`state_with` takes the state from a run instead, as the example with the robots does. Any viewer for glTF 2.0 plays the file at the right speed.
