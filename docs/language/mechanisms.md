# Mechanisms in text

A `.scape` file can describe a mechanism: rigid bodies in space, the joints between them, and what else ties them together. The [guide](../multibody.md) explains what mechanisms can do; this page lists every word.

```scape
mechanism pendulum
% A rod on a hinge
  parameters
    length = {0.5, 'm'};
    m = {3, 'kg'};                       % Mass of the rod
  end
  nodes
    motor = foundation.mechanical.rotational.rotational;
  end
  bodies
    rod = block(m, [length, {[0.04 0.04], 'm'}], at = length/2 * [1 0 0]);
  end
  joints
    hinge = revolute(ground, rod, [0 -1 0], start = {-60, 'deg'}, damping = {0.05, 'N*m*s/rad'});
  end
  ports
    motor = joint(hinge);
  end
  sensors
    tip = point(rod, length * [1 0 0]);
  end
end
```

## What it is

`mechanism` stands in place of `component`, and the definition is used like one: it can be run alone, be a part in `components`, extend another mechanism with `<`, and be in a package. It can also have all sections of a component except `components`. The additional sections are

| Section | Lists |
|---|---|
| `bodies` | Rigid bodies |
| `joints` | One joint for each body, which carries it |
| `constraints` | What closes loops or ties motions together |
| `contacts` | Pairs of bodies that can touch, and what water does to bodies |
| `ports` | Where nodes act. Each item has the name of a node from `nodes` |
| `sensors` | What is recorded in addition |

Each item is `name = kind(settings)`. Settings can be given in the order of the tables below or by name, as in a call. The bodies and joints may be named before they are listed. `ground` is the body that does not move; it exists by itself, and `ground = world(gravity = ...)` changes the gravity.

A section can stand under `if`, so that a parameter decides whether a body is there. `for` and names with an index do not exist here yet. Simscape files, `.ssc`, cannot have mechanisms.

**Units.** Every value has a unit, which must fit the one in the table: `{40, 'mm'}` is a length, and `{2, 'lbm'}` a mass. Pure numbers are accepted for directions and ratios only, and for angles, as `{1, 'rad'}` is a number.

**Parameters.** Masses, lengths, directions and the other settings decide the form of the equations, so a parameter in them has to be known when the model is built; `--set` and the parts of a parent still set it, but not a running model. The value of `follow` may depend on `time` and on parameters. If the mechanism has no constraints, these parameters stay adjustable.

**Points and turns.** Points are given in the axes of the body on which they are. A turn is `[roll pitch yaw]`: about the fixed axis x, then y, then z.

## Results

The results of an item have its name, a point and the name in the table, such as `hinge.q`, `hinge.w`, `tip.x` or `bearing.fz`. Equations, outputs and events of the mechanism can use them. A parent uses an output, or records them with the name of the part, such as `robot.hinge.q`.

A port has the results `t` and `w` if it turns, or `f` and `v`: what enters there, and the speed. A result `effort` exists for a motion with `follow`: the torque or force that the drive needs. For a joint or constraint with several motions, a number follows the name: `sleeve.q1`, `sleeve.effort2`.

A constraint exerts a force and has it as a result; its table says which.

<!-- The rest is written by a test: UPDATE_GUIDE=1 cargo test -p rustscape --test mechanisms -->

## Bodies

### `point`

A mass at one point.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |

### `sphere`

A solid ball.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `radius`, needed | A number in `m` | Its radius. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `block`

A solid block.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `size`, needed | 3 numbers in `m` | Its edges along x, y and z. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `cylinder`

A solid cylinder along z.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `radius`, needed | A number in `m` | Its radius. |
| `height`, needed | A number in `m` | Its length along z. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `capsule`

A solid cylinder along z with half balls on its ends.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `radius`, needed | A number in `m` | Its radius. |
| `height`, needed | A number in `m` | Its length along z without the round ends. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `tube`

A tube along z.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `inner`, needed | A number in `m` | Its inner radius. |
| `outer`, needed | A number in `m` | Its outer radius. |
| `height`, needed | A number in `m` | Its length along z. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `mesh`

A solid with the closed surface that a file has, which gives its centre of mass and its inertia.

| Setting | Takes | Meaning |
|---|---|---|
| `file`, needed | A path, `'part.stl'` | A file with triangles, STL, OBJ or glTF, or a part of a STEP file, as in `'gearbox.step#lever'`. Its path begins where this text is, and does not leave that folder. |
| `scale` | A number in `m` | The length that a unit in the file has, such as `{1, 'mm'}`; 1 m if left out. A STEP file says it itself. |
| `density` | A number in `kg/m^3` | What a volume of it weighs. This or `mass` is needed. |
| `mass` | A number in `kg` | Its mass, spread evenly over its volume. |
| `at` | 3 numbers in `m` | Where the origin of the file is on the body. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `beam`

A beam from the origin along x that stretches, bends and twists. What is fixed to it moves with the nearest end of a section. The section `k` of a beam `arm` records the force `arm_k.fx`, `fy`, `fz` and the torque `tx`, `ty`, `tz` in its middle, from 1 at the start.

| Setting | Takes | Meaning |
|---|---|---|
| `length`, needed | A number in `m` | Its length. |
| `radius` | A number in `m` | The radius of a round cross section. |
| `inner` | A number in `m` | The inner radius, if it is a tube. |
| `size` | 2 numbers in `m` | The edges of a rectangular cross section along y and z. |
| `area` | A number in `m^2` | The area of another cross section. |
| `bending` | 2 numbers in `m^4` | The second moments of that area about the axes y and z through its centre. |
| `torsion` | A number in `m^4` | Its constant of torsion: what the shear modulus is multiplied with. |
| `shear` | 2 numbers in `m^2` | The areas that carry shear along y and z; without them it does not shear. |
| `young`, needed | A number in `Pa` | Young's modulus of its material. |
| `poisson` | A number | Poisson's ratio of its material; 0.3 if left out. |
| `density`, needed | A number in `kg/m^3` | The density of its material. |
| `damping` | A number in `s` | A vibration with the angular frequency w gets the damping ratio `damping * w / 2`. If left out, only waves as short as two sections are suppressed. The first vibrations with 10 sections then get 0.004 in bending and 0.05 in twist and stretch. |
| `sections` | A number | How many elastic sections it has; 10 if left out. |
| `color` | Numbers | Red, green, blue and perhaps opacity from 0 to 1, for pictures. |

### `general`

A body with given inertia.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `inertia`, needed | 3 numbers in `kg*m^2` | Moments of inertia about the axes x, y and z through its centre of mass. |
| `center` | 3 numbers in `m` | Its centre of mass; the origin if left out. |
| `products` | 3 numbers in `kg*m^2` | The entries xy, yz and zx of the matrix of inertia; zero if left out. |

### `copy`

A body with the mass and the shape of another one, for parts that are used several times.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body that it is like, which is no copy itself. |

### `massless`

A body without mass, for a joint made of several.

### `knot`

A place where mooring lines meet, a weight or a float: a body that moves freely without turning. It needs no joint, and lies on the seabed of the first line that ends at it; its place is recorded as the positions `q1`, `q2` and `q3` of `<name>_joint`.

| Setting | Takes | Meaning |
|---|---|---|
| `mass`, needed | A number in `kg` | Its mass. |
| `volume` | A number in `m^3` | The water that it displaces, which lifts it. |
| `area` | A number in `m^2` | Its area times its coefficient of drag. |
| `density` | A number in `kg/m^3` | The density of the water; 1025 kg/m^3 if left out. |
| `start` | 3 numbers in `m` | Where it starts. If left out, where all lines are at rest while the other bodies are held. |

### `world`

What does not move. Only `ground` is of this kind, and it exists by itself.

| Setting | Takes | Meaning |
|---|---|---|
| `gravity` | 3 numbers in `m/s^2` | The acceleration of free fall; 9.80665 m/s^2 against z if left out. |

## Joints

### `fixed`

No motion at all.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

### `revolute`

A hinge.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start` | A number in `rad` | Where it starts, as near as loops permit. |
| `speed` | A number in `rad/s` | The speed at the start. |
| `stiffness` | A number in `N*m/rad` | The stiffness of a spring. |
| `rest` | A number in `rad` | Where the spring is relaxed. |
| `damping` | A number in `N*m*s/rad` | Viscous damping. |
| `friction` | A number in `N*m` | Dry friction. |
| `lower` | A number in `rad` | The lower end of its range. |
| `upper` | A number in `rad` | The upper end of its range. |
| `stop_stiffness` | A number in `N*m/rad` | The stiffness of the stops at the ends. |
| `stop_braking` | A number in `s/rad` | How much the stops brake. |
| `follow` | A value in `rad` | The motion that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q` | Angle |
| `w` | Angular velocity |
| `effort` | What a given motion takes |

### `prismatic`

A slide.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start` | A number in `m` | Where it starts, as near as loops permit. |
| `speed` | A number in `m/s` | The speed at the start. |
| `stiffness` | A number in `N/m` | The stiffness of a spring. |
| `rest` | A number in `m` | Where the spring is relaxed. |
| `damping` | A number in `N*s/m` | Viscous damping. |
| `friction` | A number in `N` | Dry friction. |
| `lower` | A number in `m` | The lower end of its range. |
| `upper` | A number in `m` | The upper end of its range. |
| `stop_stiffness` | A number in `N/m` | The stiffness of the stops at the ends. |
| `stop_braking` | A number in `s/m` | How much the stops brake. |
| `follow` | A value in `m` | The motion that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q` | Position |
| `v` | Velocity |
| `effort` | What a given motion takes |

### `cylindrical`

A sleeve that slides along an axis, motion 1, and turns about it, motion 2.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start1` | A number in `m` | Where it starts, as near as loops permit of motion 1. |
| `speed1` | A number in `m/s` | The speed at the start of motion 1. |
| `stiffness1` | A number in `N/m` | The stiffness of a spring of motion 1. |
| `rest1` | A number in `m` | Where the spring is relaxed of motion 1. |
| `damping1` | A number in `N*s/m` | Viscous damping of motion 1. |
| `friction1` | A number in `N` | Dry friction of motion 1. |
| `lower1` | A number in `m` | The lower end of its range of motion 1. |
| `upper1` | A number in `m` | The upper end of its range of motion 1. |
| `stop_stiffness1` | A number in `N/m` | The stiffness of the stops at the ends of motion 1. |
| `stop_braking1` | A number in `s/m` | How much the stops brake of motion 1. |
| `follow1` | A value in `m` | The motion of motion 1 that a drive enforces, which may depend on time. |
| `start2` | A number in `rad` | Where it starts, as near as loops permit of motion 2. |
| `speed2` | A number in `rad/s` | The speed at the start of motion 2. |
| `stiffness2` | A number in `N*m/rad` | The stiffness of a spring of motion 2. |
| `rest2` | A number in `rad` | Where the spring is relaxed of motion 2. |
| `damping2` | A number in `N*m*s/rad` | Viscous damping of motion 2. |
| `friction2` | A number in `N*m` | Dry friction of motion 2. |
| `lower2` | A number in `rad` | The lower end of its range of motion 2. |
| `upper2` | A number in `rad` | The upper end of its range of motion 2. |
| `stop_stiffness2` | A number in `N*m/rad` | The stiffness of the stops at the ends of motion 2. |
| `stop_braking2` | A number in `s/rad` | How much the stops brake of motion 2. |
| `follow2` | A value in `rad` | The motion of motion 2 that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q1` | Position |
| `v1` | Velocity |
| `effort1` | What a given motion takes |
| `q2` | Angle |
| `w2` | Angular velocity |
| `effort2` | What a given motion takes |

### `universal`

Two hinges in one point, as in a cardan shaft.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of the axis that is fixed in the parent. |
| `second`, needed | 3 numbers | The direction of the axis that is fixed in the child. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start1` | A number in `rad` | Where it starts, as near as loops permit of motion 1. |
| `speed1` | A number in `rad/s` | The speed at the start of motion 1. |
| `stiffness1` | A number in `N*m/rad` | The stiffness of a spring of motion 1. |
| `rest1` | A number in `rad` | Where the spring is relaxed of motion 1. |
| `damping1` | A number in `N*m*s/rad` | Viscous damping of motion 1. |
| `friction1` | A number in `N*m` | Dry friction of motion 1. |
| `lower1` | A number in `rad` | The lower end of its range of motion 1. |
| `upper1` | A number in `rad` | The upper end of its range of motion 1. |
| `stop_stiffness1` | A number in `N*m/rad` | The stiffness of the stops at the ends of motion 1. |
| `stop_braking1` | A number in `s/rad` | How much the stops brake of motion 1. |
| `follow1` | A value in `rad` | The motion of motion 1 that a drive enforces, which may depend on time. |
| `start2` | A number in `rad` | Where it starts, as near as loops permit of motion 2. |
| `speed2` | A number in `rad/s` | The speed at the start of motion 2. |
| `stiffness2` | A number in `N*m/rad` | The stiffness of a spring of motion 2. |
| `rest2` | A number in `rad` | Where the spring is relaxed of motion 2. |
| `damping2` | A number in `N*m*s/rad` | Viscous damping of motion 2. |
| `friction2` | A number in `N*m` | Dry friction of motion 2. |
| `lower2` | A number in `rad` | The lower end of its range of motion 2. |
| `upper2` | A number in `rad` | The upper end of its range of motion 2. |
| `stop_stiffness2` | A number in `N*m/rad` | The stiffness of the stops at the ends of motion 2. |
| `stop_braking2` | A number in `s/rad` | How much the stops brake of motion 2. |
| `follow2` | A value in `rad` | The motion of motion 2 that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q1` | Angle |
| `w1` | Angular velocity |
| `effort1` | What a given motion takes |
| `q2` | Angle |
| `w2` | Angular velocity |
| `effort2` | What a given motion takes |

### `planar`

Slides on a plane, motions 1 and 2, and turns about its normal, motion 3.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `normal`, needed | 3 numbers | The direction at right angles to the plane. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start1` | A number in `m` | Where it starts, as near as loops permit of motion 1. |
| `speed1` | A number in `m/s` | The speed at the start of motion 1. |
| `stiffness1` | A number in `N/m` | The stiffness of a spring of motion 1. |
| `rest1` | A number in `m` | Where the spring is relaxed of motion 1. |
| `damping1` | A number in `N*s/m` | Viscous damping of motion 1. |
| `friction1` | A number in `N` | Dry friction of motion 1. |
| `lower1` | A number in `m` | The lower end of its range of motion 1. |
| `upper1` | A number in `m` | The upper end of its range of motion 1. |
| `stop_stiffness1` | A number in `N/m` | The stiffness of the stops at the ends of motion 1. |
| `stop_braking1` | A number in `s/m` | How much the stops brake of motion 1. |
| `follow1` | A value in `m` | The motion of motion 1 that a drive enforces, which may depend on time. |
| `start2` | A number in `m` | Where it starts, as near as loops permit of motion 2. |
| `speed2` | A number in `m/s` | The speed at the start of motion 2. |
| `stiffness2` | A number in `N/m` | The stiffness of a spring of motion 2. |
| `rest2` | A number in `m` | Where the spring is relaxed of motion 2. |
| `damping2` | A number in `N*s/m` | Viscous damping of motion 2. |
| `friction2` | A number in `N` | Dry friction of motion 2. |
| `lower2` | A number in `m` | The lower end of its range of motion 2. |
| `upper2` | A number in `m` | The upper end of its range of motion 2. |
| `stop_stiffness2` | A number in `N/m` | The stiffness of the stops at the ends of motion 2. |
| `stop_braking2` | A number in `s/m` | How much the stops brake of motion 2. |
| `follow2` | A value in `m` | The motion of motion 2 that a drive enforces, which may depend on time. |
| `start3` | A number in `rad` | Where it starts, as near as loops permit of motion 3. |
| `speed3` | A number in `rad/s` | The speed at the start of motion 3. |
| `stiffness3` | A number in `N*m/rad` | The stiffness of a spring of motion 3. |
| `rest3` | A number in `rad` | Where the spring is relaxed of motion 3. |
| `damping3` | A number in `N*m*s/rad` | Viscous damping of motion 3. |
| `friction3` | A number in `N*m` | Dry friction of motion 3. |
| `lower3` | A number in `rad` | The lower end of its range of motion 3. |
| `upper3` | A number in `rad` | The upper end of its range of motion 3. |
| `stop_stiffness3` | A number in `N*m/rad` | The stiffness of the stops at the ends of motion 3. |
| `stop_braking3` | A number in `s/rad` | How much the stops brake of motion 3. |
| `follow3` | A value in `rad` | The motion of motion 3 that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q1` | Position |
| `v1` | Velocity |
| `effort1` | What a given motion takes |
| `q2` | Position |
| `v2` | Velocity |
| `effort2` | What a given motion takes |
| `q3` | Angle |
| `w3` | Angular velocity |
| `effort3` | What a given motion takes |

### `spherical`

A ball in a socket.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start` | 3 numbers in `rad` | Turns of the child at the start about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `speed` | 3 numbers in `rad/s` | The angular velocity at the start. |
| `stiffness` | A number in `N*m/rad` | The stiffness of a spring. |
| `damping` | A number in `N*m*s/rad` | Viscous damping. |
| `friction` | A number in `N*m` | Dry friction. |
| `upper` | A number in `rad` | The largest angle between the axes z of both sides. |
| `stop_stiffness` | A number in `N*m/rad` | The stiffness of the stop. |
| `stop_braking` | A number in `s/rad` | How much the stop brakes. |

| Result | Meaning |
|---|---|
| `Q0` | A part of the quaternion, the scalar first |
| `Q1` | A part of the quaternion, the scalar first |
| `Q2` | A part of the quaternion, the scalar first |
| `Q3` | A part of the quaternion, the scalar first |
| `wx` | Angular velocity, as the child sees it, about x |
| `wy` | Angular velocity, as the child sees it, about y |
| `wz` | Angular velocity, as the child sees it, about z |

### `free`

No connection: the child moves freely.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start` | 3 numbers in `m` | The place of the child at the start. |
| `start_turn` | 3 numbers in `rad` | Turns of the child at the start about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `speed` | 3 numbers in `m/s` | The velocity at the start. |
| `spin` | 3 numbers in `rad/s` | The angular velocity at the start. |

| Result | Meaning |
|---|---|
| `q1` | Place along x |
| `v1` | Velocity along x |
| `q2` | Place along y |
| `v2` | Velocity along y |
| `q3` | Place along z |
| `v3` | Velocity along z |
| `Q0` | A part of the quaternion, the scalar first |
| `Q1` | A part of the quaternion, the scalar first |
| `Q2` | A part of the quaternion, the scalar first |
| `Q3` | A part of the quaternion, the scalar first |
| `wx` | Angular velocity, as the child sees it, about x |
| `wy` | Angular velocity, as the child sees it, about y |
| `wz` | Angular velocity, as the child sees it, about z |

### `screw`

A thread: the child turns about an axis, motion 2, and moves along it, motion 1.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `lead`, needed | A number in `m` | How far the child moves in one turn; above zero for a right-handed thread. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start1` | A number in `m` | Where it starts, as near as loops permit of motion 1. |
| `speed1` | A number in `m/s` | The speed at the start of motion 1. |
| `stiffness1` | A number in `N/m` | The stiffness of a spring of motion 1. |
| `rest1` | A number in `m` | Where the spring is relaxed of motion 1. |
| `damping1` | A number in `N*s/m` | Viscous damping of motion 1. |
| `friction1` | A number in `N` | Dry friction of motion 1. |
| `lower1` | A number in `m` | The lower end of its range of motion 1. |
| `upper1` | A number in `m` | The upper end of its range of motion 1. |
| `stop_stiffness1` | A number in `N/m` | The stiffness of the stops at the ends of motion 1. |
| `stop_braking1` | A number in `s/m` | How much the stops brake of motion 1. |
| `follow1` | A value in `m` | The motion of motion 1 that a drive enforces, which may depend on time. |
| `start2` | A number in `rad` | Where it starts, as near as loops permit of motion 2. |
| `speed2` | A number in `rad/s` | The speed at the start of motion 2. |
| `stiffness2` | A number in `N*m/rad` | The stiffness of a spring of motion 2. |
| `rest2` | A number in `rad` | Where the spring is relaxed of motion 2. |
| `damping2` | A number in `N*m*s/rad` | Viscous damping of motion 2. |
| `friction2` | A number in `N*m` | Dry friction of motion 2. |
| `lower2` | A number in `rad` | The lower end of its range of motion 2. |
| `upper2` | A number in `rad` | The upper end of its range of motion 2. |
| `stop_stiffness2` | A number in `N*m/rad` | The stiffness of the stops at the ends of motion 2. |
| `stop_braking2` | A number in `s/rad` | How much the stops brake of motion 2. |
| `follow2` | A value in `rad` | The motion of motion 2 that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q1` | Position |
| `v1` | Velocity |
| `effort1` | What a given motion takes |
| `q2` | Angle |
| `w2` | Angular velocity |
| `effort2` | What a given motion takes |

### `curve`

A bead on a wire: the child follows a smooth curve on the parent without turning.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `points`, needed | Rows of 3 numbers in `m` | Points through which the curve goes, one in each row. |
| `closed` | `true` or `false` | Whether the curve returns to its first point. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `exact` | `true` or `false` | Whether loops must close with exactly this start, which is zero if left out. |
| `start` | A number in `m` | Where it starts, as near as loops permit. |
| `speed` | A number in `m/s` | The speed at the start. |
| `stiffness` | A number in `N/m` | The stiffness of a spring. |
| `rest` | A number in `m` | Where the spring is relaxed. |
| `damping` | A number in `N*s/m` | Viscous damping. |
| `friction` | A number in `N` | Dry friction. |
| `lower` | A number in `m` | The lower end of its range. |
| `upper` | A number in `m` | The upper end of its range. |
| `stop_stiffness` | A number in `N/m` | The stiffness of the stops at the ends. |
| `stop_braking` | A number in `s/m` | How much the stops brake. |
| `follow` | A value in `m` | The motion that a drive enforces, which may depend on time. |

| Result | Meaning |
|---|---|
| `q` | Position |
| `v` | Velocity |
| `effort` | What a given motion takes |

## Constraints

### `fixed`

No motion at all. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `revolute`

A hinge. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `prismatic`

A slide. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `cylindrical`

A sleeve that slides along an axis, motion 1, and turns about it, motion 2. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of its axis. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `universal`

Two hinges in one point, as in a cardan shaft. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `axis`, needed | 3 numbers | The direction of the axis that is fixed in the parent. |
| `second`, needed | 3 numbers | The direction of the axis that is fixed in the child. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `planar`

Slides on a plane, motions 1 and 2, and turns about its normal, motion 3. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `normal`, needed | 3 numbers | The direction at right angles to the plane. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `spherical`

A ball in a socket. It closes a loop.

| Setting | Takes | Meaning |
|---|---|---|
| `parent`, needed | A body | The body that is nearer to the ground. |
| `child`, needed | A body | The body that it carries. |
| `on_parent` | 3 numbers in `m` | Where the joint is on the parent. |
| `on_child` | 3 numbers in `m` | Where the joint is on the child. |
| `turn_parent` | 3 numbers in `rad` | Turns of the joint on the parent about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `turn_child` | 3 numbers in `rad` | Turns of the joint on the child about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |

### `rod`

Keeps the distance of two points, like a light rod with a ball at each end.

| Setting | Takes | Meaning |
|---|---|---|
| `first`, needed | A body | A body. |
| `second`, needed | A body | Another body. |
| `length`, needed | A number in `m` | Its length. |
| `on_first` | 3 numbers in `m` | The point on the first body. |
| `on_second` | 3 numbers in `m` | The point on the second body. |

| Result | Meaning |
|---|---|
| `fx` | Force in the rod |

### `gear`

Makes a joint follow another one of the same kind, like gears.

| Setting | Takes | Meaning |
|---|---|---|
| `joint`, needed | A joint | The joint that follows. |
| `by`, needed | A joint | The joint that it follows. |
| `ratio`, needed | A number | How far the first one moves for each unit of the second. |
| `offset` | A number in `rad` or `m` | The position of the first one when the second is zero. |

| Result | Meaning |
|---|---|
| `load` | Effort on the first joint |

### `rack`

A rack that a pinion moves.

| Setting | Takes | Meaning |
|---|---|---|
| `slide`, needed | A joint | The prismatic joint of the rack. |
| `pinion`, needed | A joint | The revolute joint of the pinion. |
| `radius`, needed | A number in `m` | The radius of the pinion; below zero on the other side. |
| `offset` | A number in `m` | The position of the rack when the angle is zero. |

| Result | Meaning |
|---|---|
| `load` | Effort on the first joint |

### `belt`

A belt around two pulleys whose axes keep their distance.

| Setting | Takes | Meaning |
|---|---|---|
| `driven`, needed | A joint | The joint of the driven pulley. |
| `driver`, needed | A joint | The joint of the pulley that drives it. |
| `driven_radius`, needed | A number in `m` | The radius of the driven pulley. |
| `driver_radius`, needed | A number in `m` | The radius of the pulley that drives it. |
| `crossed` | `true` or `false` | Whether it is crossed, so that they turn in opposite ways. |

| Result | Meaning |
|---|---|
| `load` | Effort on the first joint |

### `cable`

A taut cable that runs over pulleys.

| Setting | Takes | Meaning |
|---|---|---|
| `bodies`, needed | Bodies, `[a b]` | The bodies that it touches, from one end to the other. |
| `points`, needed | Rows of 3 numbers in `m` | For each of them one row: an end, a ring or the centre of a pulley. |
| `radii` | Numbers in `m` | The radii of the pulleys, above zero where it runs anticlockwise about the normal, and zero for ends and rings. |
| `normal` | 3 numbers | The direction at right angles to the pulleys. |
| `length` | A number in `m` | Its length; as long as the start needs it if left out. |
| `wound_on` | Joints, `[a b]` | Joints of drums on which its ends are wound. |
| `drum_radii` | Numbers in `m` | The radii of the drums, above zero if turning them forwards shortens it. |

| Result | Meaning |
|---|---|
| `tension` | Tension of the cable |

### `on_curve`

Keeps a point of a body on a smooth curve, while the body turns freely.

| Setting | Takes | Meaning |
|---|---|---|
| `track`, needed | A body | The body that has the curve. |
| `body`, needed | A body | The body with the point. |
| `points`, needed | Rows of 3 numbers in `m` | Points through which the curve goes, one in each row. |
| `closed` | `true` or `false` | Whether the curve returns to its first point. |
| `at` | 3 numbers in `m` | The point on the body. |
| `start` | A number in `m` | The distance along the curve at which it starts, as near as loops permit. |

| Result | Meaning |
|---|---|
| `q` | Position on the curve |
| `v` | Speed on the curve |

## Contacts

### `touch`

Two bodies that can touch each other.

| Setting | Takes | Meaning |
|---|---|---|
| `first`, needed | A body | A body. |
| `second`, needed | A body | Another body. |
| `first_shape` | A shape | Its shape; that of the body itself if left out, and a plane for the ground. |
| `second_shape` | A shape | Its shape; that of the body itself if left out, and a plane for the ground. |
| `stiffness` | A number in `N/m` | How stiff the bodies are; 1e6 N/m if left out. |
| `braking` | A number in `s/m` | How much an impact is braked; 100 s/m if left out. |
| `friction` | A number | The coefficient of friction; 0.8 if left out. |
| `static_friction` | A number | The coefficient for bodies that stick. |
| `creep` | A number in `m/s` | The speed that separates sticking from sliding. |

| Result | Meaning |
|---|---|
| `gap` | Distance, below zero where the shapes overlap |
| `push` | Normal force |
| `rub_x` | Friction along x |
| `rub_y` | Friction along y |
| `rub_z` | Friction along z |

### `added_mass`

The water that bodies have to accelerate, as three rows of three numbers. For several bodies there are three rows for each pair, first the force on the first body by the motions of the first, the second and so on, then that on the second. The matrices turn with the bodies, and what is left out is zero.

| Setting | Takes | Meaning |
|---|---|---|
| `bodies`, needed | Bodies, `[a b]` | A body, or several as in `[float spar]`. |
| `mass` | Rows of 3 numbers in `kg` | The force for an acceleration. |
| `coupling` | Rows of 3 numbers in `kg*m` | The force for an angular acceleration. The moment for an acceleration follows from it. |
| `inertia` | Rows of 3 numbers in `kg*m^2` | The moment for an angular acceleration. |
| `at` | Rows of 3 numbers in `m` | For each body a row: the point about which moments are taken; its origin if left out. |
| `turn` | Rows of 3 numbers in `rad` | For each body a row: turns of the axes of the matrices on it about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `symmetric` | `true` or `false` | Whether to take the mean of both sides of the diagonal; if not, a matrix that is not symmetric is a mistake. |

### `buoyancy`

The forces on a floating body near its position of rest, against its motion from there. Shifts are along the axes of rest, and tilts are those that the body sees. What is left out is zero.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `stiffness` | Rows of 3 numbers in `N/m` | The force for a shift. |
| `coupling` | Rows of 3 numbers in `N/rad` | The force for a turn. The moment for a shift follows from it. |
| `turning` | Rows of 3 numbers in `N*m/rad` | The moment for a turn. |
| `lift` | A number in `N` | The force upwards at rest; zero if left out. |
| `at` | 3 numbers in `m` | The point on the body for which this holds; its origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of the axes of the matrices on the body about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `rest` | 3 numbers in `m` | Where that point is at rest, seen from the ground. |
| `rest_turn` | 3 numbers in `rad` | Turns of these axes at rest about the fixed axes x, y and z, one after the other: roll, pitch, yaw. Axis z points upwards. |
| `size` | A number in `m` | How large the body is. A run warns when it moves by more than a fifth of this. The smallest extent of its shape if left out. |
| `symmetric` | `true` or `false` | Whether to take the mean of both sides of the diagonal; if not, a matrix that is not symmetric is a mistake. |

| Result | Meaning |
|---|---|
| `energy` | What it stores, zero at rest |

### `memory`

The forces of water that earlier motions still move, against the motion. With states `x` in N and the velocities `v` and `w` of each body, `x` changes by `rates*x + from_v*v + from_w*w`, the force is `force*x + force_v*v + force_w*w` and the moment `moment*x + moment_v*v + moment_w*w`. The axes stay level when the body tilts. They turn with its heading, but keep that of rest if `waves` push one of the bodies. The four last matrices have three rows for each pair of bodies, as those of `added_mass`.

| Setting | Takes | Meaning |
|---|---|---|
| `bodies`, needed | Bodies, `[a b]` | A body, or several as in `[float spar]`. |
| `rates` | Numbers in `1/s` | How the states change each other: the rows of a square matrix, one after the other in a single row. Without states only the last four matrices act. |
| `from_v` | Rows of 3 numbers in `N/m` | How velocities change the states: for each body one row for each state. |
| `from_w` | Rows of 3 numbers in `N/rad` | How angular velocities change them, in the same order. |
| `force` | Rows of 3 numbers | The force for each state, in the same order. |
| `moment` | Rows of 3 numbers in `m` | The moment for each state, in the same order. |
| `force_v` | Rows of 3 numbers in `N*s/m` | The force for a velocity at the same moment. |
| `force_w` | Rows of 3 numbers in `N*s/rad` | The force for an angular velocity. |
| `moment_v` | Rows of 3 numbers in `N*s` | The moment for a velocity. |
| `moment_w` | Rows of 3 numbers in `N*m*s/rad` | The moment for an angular velocity. |
| `at` | Rows of 3 numbers in `m` | For each body a row: the point about which moments are taken; its origin if left out. |
| `turn` | Rows of 3 numbers in `rad` | For each body a row: turns of the axes of the matrices on it about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `x1` | Its first state; the others follow as `x2` and so on |
| `power` | What it takes from the bodies |

### `waves`

The sea of a mechanism, a sum of waves, with the forces that it has on floating bodies and with a current. The surface at rest is at z = 0. Forces and moments are along x, y and z of the ground and are recorded as `fx` to `tz` behind the name of each body.

| Setting | Takes | Meaning |
|---|---|---|
| `bodies` | Bodies, `[a b]` | The bodies that the waves push, as in `[float spar]`. |
| `frequencies` | Numbers in `rad/s` | The angular frequency of each wave. |
| `amplitudes` | Numbers in `m` | Half the height of each wave from trough to crest. |
| `phases` | Numbers in `rad` | The angle of each wave at the origin at the time zero. |
| `directions` | Numbers in `rad` | Where each wave goes, from x towards y, or one number for all; along x if left out. |
| `depth` | A number in `m` | How deep the water is; very deep if left out. |
| `soft_start` | A number in `s` | The time in which the waves grow from nothing. |
| `force` | Rows of 3 numbers in `N` | The largest force: for each body one row for each wave. |
| `force_phase` | Rows of 3 numbers in `rad` | Its angles at the time zero, in the same order. |
| `moment` | Rows of 3 numbers in `N*m` | The largest moment, in the same order. |
| `moment_phase` | Rows of 3 numbers in `rad` | Its angles, in the same order. |
| `at` | Rows of 3 numbers in `m` | For each body a row: the point at which the forces act; its origin if left out. |
| `current` | 3 numbers in `m/s` | The velocity of a steady current at the surface. |
| `current_depth` | A number in `m` | Below this depth there is no current. |
| `current_power` | A number | At the height z, the current has the part `(1 + z/current_depth)^current_power`; 1 if left out. |

| Result | Meaning |
|---|---|
| `surface` | Height of the waves at the origin |
| `power` | What the waves give to the bodies |

### `drag`

The force against the speed of a body in the water, less that of the current: `force_v*v + force_w*w + force_vv*(v.*abs(v)) + force_ww*(w.*abs(w))`, and the moment in the same way. Each matrix has three rows, along axes on the body, and is zero if left out.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `force_v` | Rows of 3 numbers in `N*s/m` | The force for a velocity. |
| `force_w` | Rows of 3 numbers in `N*s/rad` | The force for an angular velocity. |
| `moment_v` | Rows of 3 numbers in `N*s` | The moment for a velocity. |
| `moment_w` | Rows of 3 numbers in `N*m*s/rad` | The moment for an angular velocity. |
| `force_vv` | Rows of 3 numbers in `N*s^2/m^2` | The force for the square of a velocity. |
| `force_ww` | Rows of 3 numbers in `N*s^2/rad^2` | The force for the square of an angular velocity. |
| `moment_vv` | Rows of 3 numbers in `N*s^2/m` | The moment for the square of a velocity. |
| `moment_ww` | Rows of 3 numbers in `N*m*s^2/rad^2` | The moment for that of an angular velocity. |
| `at` | 3 numbers in `m` | The point on the body about which this holds; its origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of the axes of the matrices on the body about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

| Result | Meaning |
|---|---|
| `power` | What it takes from the body |

### `morison`

The force on a short piece of a slender body, from the speed and the acceleration that the waves and the current have where it rests.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `axis`, needed | 3 numbers | The direction of the piece on the body. |
| `drag` | 2 numbers in `kg/m` | Along the axis and across it: half the density times the coefficient of drag times the area. |
| `displaced` | A number in `kg` | The mass of the water that the piece displaces. It counts for the waves only; the lift of water at rest belongs into `buoyancy`. |
| `added` | 2 numbers in `kg` | Along the axis and across it: the mass of water that the piece takes along, which is the coefficient of added mass times `displaced`. |
| `at` | 3 numbers in `m` | The point on the body about which this holds; its origin if left out. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `power` | What it takes from the body |

### `pressure`

The pressure of the undisturbed sea on the real surface of a body, up to the surface of the waves: its buoyancy and the force of Froude and Krylov, also for large motions. The surface at rest is at z = 0. A `buoyancy` of the same body may then only say where the body rests, and how large it is.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `density`, needed | A number in `kg/m^3` | The density of the water. |
| `shape` | A shape | Its closed surface. That of the body itself if left out. A `mesh` counts as it is, with its hollows. |
| `panels` | A number | The largest number of flat triangles that stand for the surface; 200 if left out. More are more exact and take more time. |
| `scattered` | `true` or `false` | Whether the forces of `waves` on this body are those of the scattered waves alone. If not, the part of the undisturbed waves is taken off them. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `power` | What it takes from the body |

### `mooring`

Holds a body near a position of rest, by matrices with three rows each. All forces are along the axes of rest and against the motion, and come on top of `force` and `moment`. A turn counts as the sine of its angle times its axis. What is left out is zero.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `stiffness` | Rows of 3 numbers in `N/m` | The force for a shift. |
| `coupling` | Rows of 3 numbers in `N/rad` | The force for a turn. The moment for a shift follows from it. |
| `turning` | Rows of 3 numbers in `N*m/rad` | The moment for a turn. |
| `force` | 3 numbers in `N` | The force on the body at rest. |
| `moment` | 3 numbers in `N*m` | The moment on the body at rest. |
| `force_v` | Rows of 3 numbers in `N*s/m` | The force for a velocity. |
| `force_w` | Rows of 3 numbers in `N*s/rad` | The force for an angular velocity. |
| `moment_v` | Rows of 3 numbers in `N*s` | The moment for a velocity. |
| `moment_w` | Rows of 3 numbers in `N*m*s/rad` | The moment for an angular velocity. |
| `at` | 3 numbers in `m` | The point on the body for which this holds. |
| `turn` | 3 numbers in `rad` | Turns of the axes of rest on the body about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |
| `rest` | 3 numbers in `m` | Where that point is at rest, seen from the ground. |
| `rest_turn` | 3 numbers in `rad` | Turns of these axes at rest about the fixed axes x, y and z, one after the other: roll, pitch, yaw. All numbers are along them. |
| `symmetric` | `true` or `false` | Whether to take the mean of both sides of the diagonal of the stiffness; if not, one that is not symmetric is a mistake. |

| Result | Meaning |
|---|---|
| `energy` | What it stores |
| `power` | What its damping takes from the body |

### `mooring_table`

Holds a body with a line whose force follows from the distance to its anchor. Between the points of the table the force is smooth and gives back all that it takes. The line has no mass and no drag.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `anchor`, needed | 3 numbers in `m` | Where the anchor is on the ground. |
| `distances`, needed | Numbers in `m` | Level distances from the anchor, rising. |
| `level`, needed | Numbers in `N` | The force towards the anchor at each distance. With `heights`, the values for the first height, then those for the second one, and so on, in a single row. |
| `heights` | Numbers in `m` | Heights above the anchor, rising. |
| `down` | Numbers in `N` | The force downwards, in the same order. It needs `heights`. |
| `at` | 3 numbers in `m` | Where the line is on the body; its origin if left out. |

| Result | Meaning |
|---|---|
| `energy` | What it stores |
| `power` | What its damping takes from the body |

### `mooring_line`

A chain, a rope or a wire that moves by itself in the water: masses joined by elastic pieces, with weight, lift, drag, the water that they take along, and the seabed. It starts at rest. The surface of the water is at z = 0.

| Setting | Takes | Meaning |
|---|---|---|
| `first`, needed | A body | Where it begins: a body, a `knot`, or `ground` for an anchor. |
| `second`, needed | A body | Where it ends. |
| `length`, needed | Numbers in `m` | Its length without tension, or that of each section. |
| `mass`, needed | Numbers in `kg/m` | The mass of a metre outside of the water. One number for the whole line, or one for each section. |
| `diameter`, needed | Numbers in `m` | The diameter of a round rope with the same volume. One number for the whole line, or one for each section. |
| `stiffness`, needed | Numbers in `N` | The tension that would double its length: Young's modulus times area. One number for the whole line, or one for each section. |
| `on_first` | 3 numbers in `m` | The point on the first body. |
| `on_second` | 3 numbers in `m` | The point on the second body. |
| `damping` | Numbers in `N*s` | The tension for a stretching of one per second. If left out, 80 % of that at which a piece just does not swing by itself. One number for the whole line, or one for each section. |
| `drag` | Rows of 2 numbers | The coefficients of drag along the line, for its skin, and across it, for its diameter: one row, or one for each section; `[0.01 1.2]` if left out. |
| `added` | Rows of 2 numbers | The coefficients of added mass along the line and across it, in the same way; `[0 1]` if left out. |
| `pieces` | Numbers | Into how many pieces it is divided, or each of its sections; 20 for all if left out. |
| `weights` | Numbers in `kg` | The masses that hang where a section ends and the next one begins. |
| `volumes` | Numbers in `m^3` | Their volumes. With much volume they are floats. |
| `areas` | Numbers in `m^2` | Their areas times their coefficients of drag. |
| `density` | A number in `kg/m^3` | The density of the water; 1025 kg/m^3 if left out. |
| `depth` | A number in `m` | How deep the seabed is; that of `waves` if left out. |
| `ground_stiffness` | A number in `N/m^3` | The pressure of the seabed for each metre that the line sinks in; 3e5 N/m^3 if left out. |
| `ground_braking` | A number in `s/m` | How much the seabed brakes; 10 s/m if left out. |
| `friction` | A number | The coefficient of friction on the seabed; zero if left out. |
| `calm` | `true` or `false` | Whether to leave out the motion of the water in the waves, which saves much time in a sea of many waves. The current stays. |
| `energy` | `true` or `false` | Whether to record `energy` and `power`, which can double the time of a run. The account of energy of the mechanism has both in any case. |

| Result | Meaning |
|---|---|
| `x1` | Place of its first point behind the first end along x; the others follow as `x2` and so on |
| `y1` | Place of its first point behind the first end along y; the others follow as `y2` and so on |
| `z1` | Place of its first point behind the first end along z; the others follow as `z2` and so on |
| `tension1` | Size of the force at its first end |
| `tension2` | Size of the force at its second end |
| `energy` | What it stores in its motion, its stretching and its height, with `energy = true` |
| `power` | What it loses, less what the water gives to it, with `energy = true` |

## Shapes of contacts

### `plane`

Everything below the plane through a point whose normal is z.

| Setting | Takes | Meaning |
|---|---|---|
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

### `sphere`

A ball.

| Setting | Takes | Meaning |
|---|---|---|
| `radius`, needed | A number in `m` | Its radius. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |

### `block`

A block.

| Setting | Takes | Meaning |
|---|---|---|
| `size`, needed | 3 numbers in `m` | Its edges along x, y and z. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

### `cylinder`

A cylinder along z.

| Setting | Takes | Meaning |
|---|---|---|
| `radius`, needed | A number in `m` | Its radius. |
| `height`, needed | A number in `m` | Its length along z. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

### `capsule`

A cylinder along z with half balls on its ends.

| Setting | Takes | Meaning |
|---|---|---|
| `radius`, needed | A number in `m` | Its radius. |
| `height`, needed | A number in `m` | Its length along z without the round ends. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

### `hull`

The convex hull of points.

| Setting | Takes | Meaning |
|---|---|---|
| `points`, needed | Rows of 3 numbers in `m` | Points that include all corners, one in each row. |

### `mesh`

The convex hull of the triangles in a file, with at most 32 corners.

| Setting | Takes | Meaning |
|---|---|---|
| `file`, needed | A path, `'part.stl'` | A file with triangles, STL, OBJ or glTF, or a part of a STEP file, as in `'gearbox.step#lever'`. Its path begins where this text is, and does not leave that folder. |
| `scale` | A number in `m` | The length that a unit in the file has, such as `{1, 'mm'}`; 1 m if left out. A STEP file says it itself. |
| `at` | 3 numbers in `m` | Its centre on the body; the origin if left out. |
| `turn` | 3 numbers in `rad` | Turns of its axes about the fixed axes x, y and z, one after the other: roll, pitch, yaw. |

## Ports

### `joint`

Acts on the child of a joint and in the opposite way on its parent.

| Setting | Takes | Meaning |
|---|---|---|
| `joint`, needed | A joint | The joint. |
| `motion` | A number | The number of its motion, if it has several. |

### `spin`

A torque from the ground on a body, about an axis of the body.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `axis`, needed | 3 numbers | The axis, which turns with the body. |
| `at` | 3 numbers in `m` | Where it acts on a beam; elsewhere this is the same. |

### `push`

A force from the ground on a point of a body.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `direction`, needed | 3 numbers | Its direction, which does not turn. |
| `at` | 3 numbers in `m` | The point on the body. |

### `line`

Acts between two points, like a hydraulic cylinder.

| Setting | Takes | Meaning |
|---|---|---|
| `first`, needed | A body | A body. |
| `second`, needed | A body | Another body. |
| `on_first` | 3 numbers in `m` | The point on the first body. |
| `on_second` | 3 numbers in `m` | The point on the second body. |

## Sensors

### `point`

Records the place `x`, `y`, `z` and the velocity `vx`, `vy`, `vz` of a point.

| Setting | Takes | Meaning |
|---|---|---|
| `body`, needed | A body | The body. |
| `at` | 3 numbers in `m` | The point on the body. |
| `acceleration` | `true` or `false` | Whether to record `ax`, `ay` and `az` too. |

| Result | Meaning |
|---|---|
| `x` | Place along x |
| `y` | Place along y |
| `z` | Place along z |
| `vx` | Velocity along x |
| `vy` | Velocity along y |
| `vz` | Velocity along z |
| `ax` | Acceleration along x |
| `ay` | Acceleration along y |
| `az` | Acceleration along z |

### `force`

Records the force `fx`, `fy`, `fz` and the torque `tx`, `ty`, `tz` that the parent of a joint exerts on the child.

| Setting | Takes | Meaning |
|---|---|---|
| `joint`, needed | A joint | The joint. |

| Result | Meaning |
|---|---|
| `fx` | Force along x |
| `fy` | Force along y |
| `fz` | Force along z |
| `tx` | Torque about x |
| `ty` | Torque about y |
| `tz` | Torque about z |
