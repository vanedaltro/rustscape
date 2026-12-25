# Mechanisms and robots

A mechanism has rigid bodies in space, joints between them, and contacts. Its joints have the same ports as a shaft or a slide of the [library](library/README.md), so an electric motor, a gear or a hydraulic cylinder drives an arm in one run, with one set of equations. Mechanisms are built in Rust or read from a robot description in URDF.

## An arm with a motor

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

`on_parent` and `on_child` say where a joint is on its two bodies. Each motion can have damping, friction, a spring and limits; a limit is a stiff spring with damping.

A tree of bodies has one joint for each body. What closes a loop is given with `close`, which takes a joint, or with `rod`, which keeps the distance of two points. `gear` ties one joint to another. `assemble` then looks for positions that close all loops, near the start of each joint, and names the worst loop and its gap if there are none. Loops can hold something twice, as a flat linkage of hinges does in space. This is reported as a note, and the forces that are not unique are the smallest that suffice.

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
| `tip.x`, ..., `tip.vz` | A point that `observe` names |

## Contact

`contact` lets two shapes of two bodies touch. The bodies are slightly compliant, and friction grows with the speed of sliding up to a small creep, 0.01 mm/s unless you change it. A block on a slope that friction can hold therefore moves less than 1 mm in 10 s. The end of a cylinder that tilts by less than 0.02 rad does not touch at its rim but nearer to its axis, so a standing cylinder leans a little under a load beside its centre. A plane or a sphere can touch planes, spheres, capsules, blocks and cylinders, and a plane also convex hulls. Two blocks, for example, cannot touch each other yet; an error says so.

Sticking at such a small creep is close to what numbers with 16 digits can resolve. If a run with contact is slow or stops because its steps became too small, use a relative tolerance of 1e-4 to 1e-6 rather than a smaller one, or a larger `creep`. A cylinder that rolls around on its rim can still be slow with a relative tolerance of 1e-9 or less.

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
| Meshes, transmissions, extensions for other programs | Left out, with a warning that names them |

Many published files have inertias that no body can have. They are changed as little as possible, with a warning if that matters. xacro files must be expanded first.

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
