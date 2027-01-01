# Mechanisms and robots

A mechanism has rigid bodies and elastic beams in space, joints between them, and contacts. Its joints have the same ports as a shaft or a slide of the [library](library/README.md), so an electric motor, a gear or a hydraulic cylinder drives an arm in one run, with one set of equations. A mechanism is a text like any other model, or is built in Rust, or read from a robot description in URDF. All three give the same equations. [Parts from CAD files](cad.md) give bodies their mass and shapes, and whole assemblies become mechanisms.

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
rustscape run arm.scape --set "length=0.6 m" --stop "2 s"
rustscape check arm.scape
rustscape diagram arm.scape
```

A component of the same directory uses it as `robot = arm(length = {0.6, 'm'})` and connects `robot.motor` to a motor. C, C++, Python and Lua open the directory as any project and need no function for mechanisms. [Mechanisms in text](language/mechanisms.md) lists all words, and `docs/examples/mechanisms` has an arm with a motor, an arm that follows a motion, a hoist, a lift with a lead screw, a cart on a track and a flexible arm.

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
| `cylindrical` | 2 | Distance, angle |
| `universal` | 2 | Two angles |
| `planar` | 3 | Two distances, angle |
| `spherical` | 3 | Quaternion with the scalar first |
| `free` | 6 | Place, then a quaternion |
| `curve` | 1 | Way along a smooth curve in m |

In Rust, `screw` adds a `cylindrical` joint whose motions a thread ties together. In text it is a joint of its own.

`on_parent` and `on_child` say where a joint is on its two bodies. Each motion can have damping, friction, a spring and limits; a limit is a stiff spring with damping.

A tree of bodies has one joint for each body. What closes a loop is given with `close`, which takes a joint, or with `rod`, which keeps the distance of two points. `gear` ties one joint to another. `assemble` then looks for positions that close all loops, near the start of each joint, and names the worst loop and its gap if there are none. Loops can hold something twice, as a flat linkage of hinges does in space. This is reported as a note, and the forces that are not unique are the smallest that suffice.

## Beams

A beam stretches, shears, bends and twists. It lies along x of its own axes and begins at their origin:

```scape
mechanism springboard
% A board with a load on its end
  parameters
    length = {2, 'm'};
    m = {60, 'kg'};                 % Mass of the load
  end
  bodies
    board = beam(length, size = {[400 40], 'mm'}, young = {12, 'GPa'}, ...
        density = {600, 'kg/m^3'}, damping = {50, 'ms'}, sections = 5);
    load = sphere(m, {0.2, 'm'});
  end
  joints
    clamp = fixed(ground, board);
    seat = fixed(board, load, on_parent = length * [1 0 0]);
  end
  sensors
    tip = point(board, length * [1 0 0]);
  end
end
```

In Rust, `beam` adds one and `on_beam` finds what belongs to a place on it:

```rust
use rustscape::multibody::{Beam, BodyId, Frame, Joint, Material, Mechanism, Profile};

let mut m = Mechanism::new("mast");
let pole = m.beam("pole", Beam::new(3.0, Profile::tube(0.02, 0.025), Material::steel()));
let (foot, _) = m.on_beam(pole, [0.0; 3]);
let upright = Frame::from_angles([0.0; 3], [0.0, -90.0_f64.to_radians(), 0.0]);
m.joint("foot", BodyId::GROUND, foot, Joint::fixed().on_parent(upright));
let (top, place) = m.on_beam(pole, [3.0, 0.0, 0.0]);
m.push_port("wind", (top, place), [0.0, 1.0, 0.0]);
assert!(m.assemble().is_ok());
```

The cross section is one of these. Its axes y and z must be those about which it bends without bending about the other one too, and its centre is at the origin:

| Rust | Text |
|---|---|
| `Profile::round(radius)` | `radius` |
| `Profile::tube(inner, outer)` | `inner`, `radius` |
| `Profile::rectangle(y, z)` | `size = [y z]` |
| `Profile::general(area, bending, torsion)`, `shear` | `area`, `bending`, `torsion`, `shear`. It is drawn as a rectangle of about that size |

`bending` has the second moment of area about y, which counts for bending up and down along z, and then the one about z.

A beam is a chain of elastic sections between plates without thickness, which carry its mass. Everything that is fixed to a beam is fixed to the nearest plate: joints, loads, sensors and shapes for contacts can be at both ends and between them. With 10 sections on 2 m there is a plate every 20 cm, so choose the number such that a plate is where something is fixed. Without a load a beam is straight, and it starts like this. If it closes a loop, the loop has to fit the straight beam. A beam has no shape for contacts of its own: give `first_shape` or `second_shape` with its place `at` on the beam.

The section `k` of a beam `board` gives `board_k.fx`, `fy`, `fz` and `tx`, `ty`, `tz`: the force and the torque in its middle that the farther part exerts on the nearer one, so `fx` is above zero where the beam is pulled. `strain_energy` of an assembled mechanism is what its beams store.

### How many sections

A run takes two to four times as long with twice the sections. These numbers are enough:

| Question | Sections |
|---|---|
| Deflection and forces from small loads at the ends or at plates | 1; it is exact for any number |
| Bending by its own weight, error of the end | 4 for 0.2%, 10 for 0.02% |
| Large bending, 60 degrees at the end | 4 for 0.5% of the length, 10 for 0.1% |
| First frequency of a beam that is held at one end, within 1% | 2 |
| First two, within 1% | 4 |
| First three or four, within 1% | 10 |

In general, use at least three sections for half a wave of the fastest vibration that matters, and at least one for each 60 degrees of bending. More than half a turn within one section is not possible. If a result matters, run again with twice the number and compare. There are 10 sections if nothing is said, and at most 100.

### Damping, and long runs

`damping` is a time: a vibration with the angular frequency `w` in rad/s has the damping ratio `damping * w / 2`. From a measured ratio of the first vibration, it is twice the ratio divided by `w`. Fast vibrations are therefore damped more. If it is left out, bending, twist and stretch each get one that is just large enough to suppress waves as short as two sections, which no result needs. A beam with 10 sections that is held at one end then has 0.4% at its first bending vibration, and one with 20 sections 0.1%. Its first vibrations of twist and stretch both have 5% with 10 sections and 2.5% with 20, so give a value if you want to see these ring. If only slow bending matters, a larger value such as `{1, 'ms'}` can make a run several times faster.

With `damping = {0, 's'}` a beam keeps its energy, but its shortest waves go on for ever, and a run has to follow them: a steel rod can then need hundreds of thousands of steps for a second. Use this only for soft beams or short times. Relative tolerances of 1e-4 to 1e-6 suit beams.

What is left out: warping of thin open sections, sections that change along the beam, an axis that is curved without a load, and materials that yield.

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

A cable is always taut and keeps its length: it can also push, which its `tension` shows with a value below zero. A real cable would hang loose there, so look at the sign. Its pulleys lie in one plane, whose normal is given. If they leave it during a run by more than 0.1% of the size of the mechanism, a warning says so, because the length is wrong from there on. A pulley whose own inertia matters needs a cable on each side, both wound on it.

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
| `board_1.fx`, ..., `board_1.tz` | Force and torque in a section of a [beam](#beams) |
| `lift.energy` | What a [buoyancy](#bodies-in-water) stores, zero at rest |
| `chain.tension1`, `chain.tension2`, `chain.x3` | The forces at both ends of a [mooring line](#moorings), and the place of its third mass |
| `wake.x1`, ..., `wake.power` | States of a memory of the water, and the power that it takes from the bodies |
| `rope.tension`, `gears.load` | Effort of a cable, or of a gear, rack, belt or screw |

## Contact

`contact` lets two shapes of two bodies touch. The bodies are slightly compliant, and friction grows with the speed of sliding up to a small creep, 0.01 mm/s unless you change it. A block on a slope that friction can hold therefore moves less than 1 mm in 10 s. The end of a cylinder that tilts by less than 0.02 rad does not touch at its rim but nearer to its axis, so a standing cylinder leans a little under a load beside its centre.

All shapes can touch each other, except two planes. Two solids of which none is a plane or a sphere touch over an area, along a line or in a point, and one method finds this for all of them:

1. The direction of the contact is the one in which the solids overlap least. It is the normal of a side, or at right angles to an edge or a rim of each solid. The method begins with these directions, follows the best ones to the closest edges and rims, and solves exactly for the direction between two rims. A direction that is not the best one makes a contact start early and never late. Among 10,500 random pairs with a cylinder, a capsule or another round solid, none started more than 0.1 mm early. Hulls with many edges can still miss the best one, by up to 5 cm for solids of about 1 m: 2 of 40,000 random pairs of hulls did, 3 of 6000 pairs of a cylinder and a regular prism turned by multiples of 45 degrees, and between 2 and 8 of 20,000 pairs of a block and a hull that is thin or such a prism. The order of the two bodies does not matter.
2. Seen along this direction, the side of one solid covers a part of a side of the other. The ends of the pieces of edges that surround this part share the force, each by its depth and by the length of its piece. At a side that tilts by less than 0.01 rad, the direction follows the side.

The force is `stiffness` times the largest overlap, so a side that lies level carries the same load with the same overlap as a corner. Such a contact has one `gap`, one `push` and the sum of friction, whatever the number of places. It costs far more computing than one with a plane, and two hulls take the longest: two blocks on top of each other on a third one needed 0.7 s of computing for half a simulated second. If a floor is large and level, use a plane.

This force does not come from a potential, unlike that of a block on a plane, because it follows the largest overlap but acts at the middle of the place of contact. A body can therefore gain or lose energy when it bounces on another solid with little `braking`. Without any, soft bodies of 1 kg (1000 N/m) that dropped from 0.25 m gained up to 45% or lost up to 35% of their energy of about 3 J in 1.5 s, and shorter steps do not change that. What counts is `braking` times the speed of the impact: from 0.2 on, none gained anything. An impact at 2 m/s needs 0.1 s/m for this, and below that value a warning `little-braking` appears. The usual 100 s/m are enough down to 2 mm/s.

A hull that touches anything but a plane or a sphere keeps 32 corners, with a warning `simplified-hull` that says how far the others stood out, and its corners must not lie in one plane.

Sticking at such a small creep is close to what numbers with 16 digits can resolve. If a run with contact is slow or stops because its steps became too small, use a relative tolerance of 1e-4 to 1e-6 rather than a smaller one, or a larger `creep`. A cylinder that rolls around on its rim can still be slow with a relative tolerance of 1e-9 or less. Keep the absolute tolerance at 1e-11 or more, whose usual value is 1e-9: accelerations near zero cannot be computed much more exactly with short steps, and a run that has to try makes ever shorter ones. A ball that slides on the ground for 0.2 s needs some 800 steps at 1e-9, 1100 at 1e-11, 6000 at 1e-12 and 32,000 at 5e-13.

A closed loop whose bars all lie in one line, such as a flat parallelogram, can lock or go on in more than one way, and the equations do not say in which. A run that comes to such a position ends with an error that says so. Stop before it, or add what decides the way, such as an elastic bearing.

## Bodies in water

Linear theory describes a floating body by matrices with six rows, which programs for potential flow compute. [`rustscape waves write --mechanism`](water.md#several-bodies-in-all-motions) makes a mechanism from their files. It takes three kinds of matrices. This sphere of 10 m floats half under water, is let go 1 m above its rest and makes waves:

```scape
mechanism buoy
% A sphere that swings up and down in water
  parameters
    m = {261.8, 't'};                    % As much as the water that it displaces
  end
  bodies
    ball = sphere(m, {5, 'm'});
  end
  joints
    heave = prismatic(ground, ball, [0 0 1], start = {1, 'm'});
  end
  contacts
    water = added_mass(ball, mass = m/2 * [0 0 0; 0 0 0; 0 0 1]);
    lift = buoyancy(ball, stiffness = {[0 0 0; 0 0 0; 0 0 770], 'kN/m'}, ...
        lift = m * {9.80665, 'm/s^2'});
    wake = memory(ball, rates = {[-0.8 1 -1 -0.8], '1/s'}, ...
        from_v = {[0 0 200; 0 0 0], 'kN/m'}, force = [0 0 1; 0 0 0]);
  end
end
```

Half of the displaced mass is the exact value for a sphere at high frequencies. The numbers of the memory only show how one is written.

| Text | Rust | Is |
|---|---|---|
| `added_mass` | `added_mass`, `AddedMass` | The water that bodies have to accelerate |
| `buoyancy` | `buoyancy`, `Buoyancy` | A lift, and forces that grow with the distance from rest |
| `memory` | `memory`, `Memory` | Forces that follow from earlier motions: `x' = A x + B v`, force `-(C x + D v)` |

In Rust each matrix is one table: for each body the rows surge, sway, heave, roll, pitch and yaw, which are the forces along x, y, z and the moments, and the same columns. In text it has parts of 3 by 3, each with its own unit, and [the reference](language/mechanisms.md) gives their order. `added_mass` and `memory` take several bodies, and the parts between them are how one body feels the motion of another one through the water.

**Added mass is inertia.** It is a part of the mass in the equations of motion, not a force that waits for an acceleration. It counts in the kinetic energy, in `momentum` and in the forces in joints, but not in the weight. Loops, contacts, stops, given motions, bodies that are fixed to each other and loads on beams all work with it. The plates of a beam itself cannot have any; fix a body to the beam.

- A matrix that is not symmetric is an error that names the two motions. `symmetric = true`, or `made_symmetric`, takes the mean instead.
- Entries may be below zero, but the sum with the masses of the bodies may not be for any motion. The error `negative-mass` names the bodies. This does not look at joints, so it also refuses a sum that is below zero only for a motion that a joint prevents.

**The matrices turn with the body.** Those of the memory do so only about the vertical, and not in waves, see below. They are constant along axes on the body, which `at` and `turn` can place, and not along those of the ground. A ship that turns by 90 degrees therefore still has little added mass ahead and much to the side. For small motions both are the same. With large ones the momentum of the water turns along, and the equations have the terms with products of velocities that Kirchhoff found for a body in an ideal fluid, for a pair of bodies as well. They keep the energy and the momentum of the whole. For a pair this assumes that the bodies keep about the place and the direction to each other for which the matrix was computed.

WEC-Sim, whose files have the same matrices, multiplies the added mass by the acceleration, and its [theory](https://wec-sim.github.io/WEC-Sim/main/theory/theory.html) names no terms with products of velocities. It [adds a part of the matrix](https://wec-sim.github.io/WEC-Sim/main/developer/advanced_features.html) to the mass and the inertia of the body and applies the rest as a force from the acceleration a very short time before. The results are the same for small motions and differ for fast turns.

**Buoyancy** holds near rest. `rest` is where the point `at` of the body is at rest, and `lift` is the force there, for a body that floats by itself its weight. Tilting is measured by the upward direction as the body sees it, so a turn about the vertical does not change how heave, roll and pitch act on each other, and the forces come from the energy `lift.energy` also far from rest, where the linear law itself is no longer right. Shifts to the side and the heading are measured from the axes of rest, for a stiffness such as that of moorings; a stiffness against yaw pulls the shorter way round, so it jumps at half a turn.

**Place `at` at the centre of mass** if the stiffness comes from a program for potential flow. These programs take the moment of the weight off the stiffness against roll and pitch, while here gravity pulls at the body by itself. For any other point, add the weight times the height of the centre of mass above that point to both, or the weight counts twice.

**Memory** has level axes. They do not tilt with the body, just as the lift and the forces of the waves do not. In calm water they turn with the heading of the body. If `waves` push one of its bodies, they keep the heading of rest, because the forces of the waves are given for that. Otherwise a body that heaves and pitches at the same time, or sways and yaws, would be pushed to one side [without end](water.md#drift). A ship that turns far from its rest in waves therefore has neither the right forces of the waves nor the right memory. So the axis z of its frame, which `at` and `turn` place, has to point upwards when the body rests; this is checked where a `buoyancy` says how it rests, and otherwise at the start, where the body may have a tilt below 90 degrees. The memory begins with water at rest. Its matrices must be passive, or the water adds energy without end; nothing checks this, but `wake.power` shows it. For questions about a single moment, `remember` sets the states.

A mechanism with water and ports tells an [account of energy](language/reference.md#energy) what it stores and loses. All that contacts, stops, beams, given motions and the memory take counts as lost, and as a gain when they give it back.

**Size.** Linear theory is for motions that are small against the body. A run warns once when a body with buoyancy moves by more than a fifth of its size away from rest, and again at half and at the whole size. Tilting counts as the way of a point that is half the size away. The size is the smallest extent of the shapes of the body, unless `size`, or `of_size`, says it. A body without both gets no warning.

### Waves, currents and drag

A mechanism can have one sea. Its waves push bodies and move the water around slender parts:

```scape
mechanism pile
% A round pile in a wave and a current
  parameters
    rho = {1025, 'kg/m^3'};              % Density of the water
    d = {1, 'm'};                        % Diameter
    l = {2, 'm'};                        % Length of the piece
  end
  bodies
    pile = cylinder({3, 't'}, d/2, l);
  end
  joints
    clamp = fixed(ground, pile, on_parent = {[0 0 -5], 'm'});
  end
  contacts
    sea = waves(frequencies = {0.8, 'rad/s'}, amplitudes = {1, 'm'}, ...
        depth = {20, 'm'}, soft_start = {10, 's'}, ...
        current = {[0.5 0 0], 'm/s'}, current_depth = {20, 'm'}, current_power = 1/7);
    water = morison(pile, [0 0 1], drag = rho/2 * d * l * [0 1.2], ...
        displaced = rho * pi/4 * d^2 * l, added = rho * pi/4 * d^2 * l * [0 1]);
  end
end
```

| Text | Rust | Is |
|---|---|---|
| `waves` | `waves`, `Waves` | The sea, the forces of its waves on bodies, and a current |
| `drag` | `drag`, `Drag` | A linear and a quadratic matrix against the velocity of a body |
| `morison` | `morison`, `Morison` | The force on a piece of a slender body, from the speed and the acceleration of the water there |

**Waves** are a sum of cosines. For each body and each wave there are the size and the angle of a force and a moment, as programs for potential flow give them for the place where the body rests. They act along the axes of the ground. Each wave needs one cosine and one sine at a time, however many bodies there are. During `soft_start`, heights, forces and the motion of the water grow together.

**The current** is steady and level. It is that of the surface everywhere, or it changes with the depth as `(1 + z/current_depth)^current_power`, with nothing below. It acts on `drag` and `morison` only. It does not change the waves, and `added_mass` counts the speed against the ground also in a current: a long body with a large `added_mass` that drifts fast and at an angle feels a moment that a current would not cause.

**`drag`** counts the velocity against the current and not against the waves, because the forces of the waves have the motion of the water in them already. The quadratic matrix is multiplied by `v*abs(v)`, each velocity by itself.

**`morison`** is for parts that are thin against the length of the waves. It has the speed and the acceleration of the water against those of the part, along its axis and across it. Its added mass is inertia as well, but without the products of velocities of `added_mass`, which the formula of Morison does not have. Do not give a body both this and the matrices for the same volume, or the water counts twice. Several pieces make a long part. The lift of water at rest is not in it, also not with `displaced`; that is `buoyancy`. Three more things are left out:

- The water at rest ends at `z = 0`, and the force is that of the place where the piece rests. A piece that rests above the surface, or in the seabed, is an error if there are waves. So a pile gets no force between the surface at rest and the crest.
- Products of the speed of the water and its slope, and waves that a current stretches.
- The lift from eddies that leave the part to its sides.

A body rests where its `buoyancy` says, or where it starts if it has none.

### Pressure on the real shape

`pressure`, in Rust `Pressure`, sums the pressure of the undisturbed sea over the closed surface of a body, up to the surface of the waves. It is the buoyancy of any motion, not only of a small one:

```scape
mechanism bobber
% A ball that is dropped into water
  bodies
    ball = sphere({261.8, 't'}, {5, 'm'});
  end
  joints
    heave = prismatic(ground, ball, [0 0 1], start = {5, 'm'});
  end
  contacts
    water = pressure(ball, {1000, 'kg/m^3'});
  end
end
```

- The shape is that of the body, or `shape`. A `mesh` counts with its hollows, and its surface must be closed. Where two shapes of a body overlap, the water counts twice.
- At most `panels` flat triangles stand for the surface, 200 if nothing is said. A mesh with more is made simpler and keeps its volume and the centre of it. If a part would get lost, that is an error. Where waves are short against the triangles, these are divided as long as the number allows it. For a cylinder with the radius of 5 m and 200 triangles, the force of the undisturbed waves is wrong by 1 % in waves of 6.3 s, 5 % at 4.5 s and 14 % at 3.5 s. In small motions this does not matter, because the same force is taken off that of the table.
- Of a triangle that is partly wet, exactly the wet part counts, so the force has no jumps and an even slope.
- The surface at rest is at `z = 0`, and gravity has to be along `-z`.
- A `buoyancy` of the same body may only say where it rests and how large it is. A lift, or a stiffness against heave, roll or pitch, is an error, because it would count twice.
- The forces of `waves` on the body are taken as whole, and the part of the undisturbed waves is taken off them. What `sea.ball.fz` records is the rest. With `scattered = true` they are used as they are.
- The shortest waves, with 2 % of the energy of the sea, keep the linear force of `waves`, if that has any for the body.
- A `morison` piece with `displaced` on the same volume counts the undisturbed waves twice. Nothing checks this.
- The [account of energy](language/reference.md#energy) counts the work of this pressure as lost, and as a gain when it comes back.
- `floating_energy` does not have it.

### Moorings

What holds a floating body. The guide on [bodies in water](water.md#moorings) has a whole example and says which one to take.

| Text | Rust | Is |
|---|---|---|
| `mooring` | `mooring`, `Mooring` | Matrices for the force on a body against its shift and its turn from rest |
| `mooring_table` | `mooring_table`, `MooringTable` | A line without mass whose force is a table over the distance and the height |
| `mooring_line` | `mooring_line`, `MooringLine`, `Rope` | A line that moves, as masses with elastic pieces between them |
| `knot` | `knot`, `Knot` | A body where lines meet, or a weight or a float on a line. It is in `bodies` and needs no joint |

**`mooring`** holds the point `at` of the body where `rest` says, along the axes that `rest_turn` turns. All numbers are along these axes. A stiffness has to be symmetric, or the mooring would give out energy without end; `symmetric = true` takes the mean of both sides. The matrices of tools for catenaries often are a little uneven, because the moment at rest is a part of them.

**`mooring_table`** pulls the point `at` towards its anchor. Between the points of the table the force is smooth, and it comes from an energy, so nothing is won on a way around. With `heights`, the forces `level` and `down` have to fit each other for that: if they are apart by more than 5 %, that is an error. Beyond the table the force goes on evenly, with a warning.

**`mooring_line`** goes from a body, a `knot` or `ground` to another one. It has one or more sections, each with its length, mass, diameter and stiffness, and `weights` with `volumes` may hang where two sections meet. On it act

- tension, never a push, with a damping inside of the material;
- its weight, the lift of the water, and the mass of the water that it takes along;
- drag along the line and across it, by the speed of the water in the waves and the current against its own;
- the seabed at `depth`, with stiffness, braking and friction. It pushes up only.

The surface of the water is at `z = 0`, and gravity points down. A line can leave the water; it then has neither lift nor drag there. What moves with a body at an end of a line, half of a piece, is a part of the mass of that body, the same in all directions.

`energy = true` records what a line stores and loses. Both depend on all of its masses, and a run then takes up to twice the time. The [account of energy](language/reference.md#energy) of a mechanism with ports has them in any case.

Lines are not drawn in the pictures of a mechanism yet.

## Moments without a run

An assembled mechanism also answers questions about single moments:

| Function | Gives |
|---|---|
| `forward_dynamics` | Accelerations for efforts, with a cost that grows in proportion to the number of bodies; with its third power if water couples bodies |
| `inverse_dynamics` | Efforts for accelerations |
| `inverse_kinematics` | Positions that bring bodies to places, or the closest ones with the remaining distance |
| `reactions` | Forces and torques in all joints |
| `pose`, `velocity`, `energy`, `strain_energy`, `floating_energy`, `momentum` | What their names say |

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
| Boxes, spheres, cylinders | Shown. They touch the ground, the plane z = 0, only if `Import::ground` is set in Rust, with `add_robot_with` or `Robot::open`. With `--robot` and `add_robot`, nothing touches |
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

A `mesh` can also be [a part of a STEP file](cad.md#parts-in-the-language), as in `mesh('gearbox.step#lever', density = density)`. Its mass comes from the exact surfaces then, and whole [assemblies](cad.md#assemblies) become mechanisms.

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

In Rust, `view_within` makes a page of at most so many bytes and says what it left out. Python [shows the page in a notebook](bindings/python.md#in-a-notebook).

To see the motion while the run goes on, use [`--watch`](live-view.md) instead.

Bodies in water are shown with [the surface of the sea and their mooring lines](water.md#the-sea-in-a-picture). Bodies look as in films. Several mechanisms of a model are drawn in the same space, each from its own ground. The positions of the joints must be recorded, as they are by default. A page keeps up to 3000 moments, fewer with more than 200 bodies, and has up to 40 plots and a million triangles.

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
