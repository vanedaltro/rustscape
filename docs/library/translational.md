<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Translational parts with positions

Motion along a line where every connection has a position as well as a velocity. Use these parts if it matters where something is, and [mechanical parts](mechanical.md) if only the motion does. `interface` connects both.

- A part lies between a base `B` and a follower `F`. Its length is the position of `F` minus that of `B`, and its force is positive if it pushes `F` in the positive direction.
- `world` is at the position zero. Sources act relative to it.
- `properties` sets gravity and the incline of the rail for its whole network.

## `foundation.translational`

### `damper`

**Translational damper with positions.** Resists relative motion in proportion to its speed.

**Assumptions:** the flow of the damping fluid is laminar, and nothing has mass.

**Equations:** f = -D \* v, where v is the velocity of F relative to B. Energy: dissipates D \* v^2.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `D` | `100` | `N*s/m` | Damping coefficient |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `leaking` | | | The fluid is lost |
| `leaking.share` | `0.1` |  | Damping that is left, as a share |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

### `friction`

**Position-based translational friction.** Dry and viscous friction between two surfaces.

**Assumptions:** the surfaces do not heat up or wear, and the friction depends only on the relative velocity. With the model \`modechart\`, the friction must act on something with inertia.

**Equations:** the force opposes the motion. It is the sum of a viscous part, visc\_coef \* v, and a dry part between brkwy\_frc at low speed and Col\_frc at high speed (Stribeck curve). Two models differ near rest: smooth     The dry part is a smooth function of speed that passes through zero and is largest at brkwy\_vel. A loaded contact at rest creeps; smaller values of brkwy\_vel make this slower. modechart  The surfaces stick together, without any motion, until the force between them exceeds brkwy\_frc. They stick again as soon as the motion would change its direction, unless an impact turned it. Energy: dissipates force times relative velocity.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `brkwy_frc` | `25` | `N` | Breakaway friction force |
| `brkwy_vel` | `0.1` | `m/s` | Breakaway friction velocity |
| `Col_frc` | `20` | `N` | Coulomb friction force |
| `visc_coef` | `100` | `N*s/m` | Viscous friction coefficient |
| `model` | `foundation.enum.friction_model.smooth` |  | Behaviour at rest |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `worn` | | | The surfaces are rough or dry, so all friction grows |
| `worn.factor` | `3` |  | Friction relative to that before |
| `seized` | | | The surfaces jam and brake with a large friction until they rest. The deformation of the parts is neglected. |
| `seized.force` | `1000` | `N` | Friction besides that before |

Example: [A block that sticks, one that slides, and one that falls on a stop](#a-block-that-sticks-one-that-slides-and-one-that-falls-on-a-stop)

### `hard_stop`

**Position-based translational hard stop.** Keeps the follower F on the positive side of the base B.

**Assumptions:** the stop has no mass, and nothing sticks to it.

**Equations:** as long as length, the gap between B and F, is positive, there is no force. Two models describe the contact: smooth     The stop is a spring with a damper. They are blended in over the depth transition, so a force F at rest enters the stop by F / stiffness beyond at most that depth. With much damping the stop can hold back for a moment what leaves it. modechart  The stop is rigid. What arrives faster than contact\_vel rebounds at once with the share rest of its speed. What arrives more slowly stays in contact until it is pulled off with more than rel\_frc. Bounces that become smaller and smaller therefore end after a finite number. If both sides can move, the solver needs its setting conserve\_impulses to keep their common momentum. Energy: smooth stores the energy of its spring and dissipates that of its damper. modechart dissipates the kinetic energy that an impact takes away.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `model` | `simscape.enum.hardstop.smooth` |  | Hard stop model |
| `stiffness` | `1e6` | `N/m` | Contact stiffness (smooth) |
| `D` | `150` | `N*s/m` | Contact damping (smooth) |
| `transition` | `0.1` | `mm` | Depth over which the force is blended in (smooth) |
| `rest` | `0.7` |  | Coefficient of restitution (modechart) |
| `contact_vel` | `1` | `mm/s` | Speed below which contact lasts (modechart) |
| `rel_frc` | `0` | `N` | Force that ends a contact (modechart) |

Example: [A block that sticks, one that slides, and one that falls on a stop](#a-block-that-sticks-one-that-slides-and-one-that-falls-on-a-stop)

### `initial_length`

**Initial length.** Says how far apart two points are at the start. It is no part of the machine and does nothing afterwards.

**Assumptions:** none.

**Equations:** length has the given value at the start; the force is zero. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

Example: [A block that sticks, one that slides, and one that falls on a stop](#a-block-that-sticks-one-that-slides-and-one-that-falls-on-a-stop)

### `interface`

**Interface between translational domains.** Connects a network that knows positions with one that knows only speeds.

**Assumptions:** the joint is rigid and has no mass.

**Equations:** both ports have the same velocity, and the force passes from one to the other. The position at P follows from its start and the speed. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `P` | node | `foundation.translational.translational` |
| `R` | node | `foundation.mechanical.translational.translational` |

Example: [Two wagons that are pulled at a given velocity](#two-wagons-that-are-pulled-at-a-given-velocity)

### `mass`

**Mass with a position.** A small body on a rail that may be inclined.

**Assumptions:** the body is rigid and has no length; use spacers for its size. Gravity acts only along the rail.

**Equations:** f\_acc = mass \* acceleration = f - mass \* gravity \* sin(beta). f is the force that the parts at the port exert on the body. gravity and beta belong to the network and are set by a properties component. Energy: stores mass \* v^2 / 2 + mass \* gravity \* sin(beta) \* x.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mass` | `1` | `kg` | Mass |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

### `properties`

**Translational properties.** Sets gravity and the incline of the rail for everything in the network.

**Assumptions:** gravity is the same everywhere, and the rail is straight.

**Equations:** none. Masses in the network use both values. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |
| `beta` | `0` | `deg` | Angle of the rail above the horizontal |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

### `spacer`

**Translational spacer.** A rigid part that keeps two points at a fixed distance.

**Assumptions:** the part is rigid and has no mass.

**Equations:** length keeps its value from the start, so both ends move together. Energy: exchanges none, because the ends do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

Example: [Two wagons that are pulled at a given velocity](#two-wagons-that-are-pulled-at-a-given-velocity)

### `spring`

**Translational spring with positions.** An elastic element between two points.

**Assumptions:** the spring has no mass and no losses.

**Equations:** f = spr\_rate \* (free\_length - length). The force is positive if the spring is pressed together. Energy: stores spr\_rate \* (length - free\_length)^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `1000` | `N/m` | Spring rate |
| `free_length` | `0` | `m` | Length without force |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | It passes on almost nothing any more. What was stored counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |
| `weakened` | | | It is softer, and a part of what was stored counts as lost |
| `weakened.share` | `0.7` |  | Spring rate that is left, as a share |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

### `translational`

**Mechanical translation with positions.** Connected points share one place and one velocity, and the forces on them add up to zero. At every connection, the velocity is the rate of the position. All positions are measured along one rail from the same origin.

| Variable | Kind | Unit |
|---|---|---|
| `x` | potential | `m` |
| `v` | potential | `m/s` |
| `f` | flow | `N` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |
| `beta` | `0` | `deg` | Angle of the rail above the horizontal |

### `world`

**Translational world.** The fixed frame and the origin of all positions.

**Assumptions:** the frame is rigid and infinitely heavy.

**Equations:** the position and the velocity of the port are zero. Energy: exchanges none, because nothing moves.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

## `foundation.translational.sensors`

### `sensors.force`

**Force sensor with positions.** Shows the force with which B acts on F.

**Assumptions:** the sensor is rigid and has no mass or length.

**Equations:** S = f, and both ports are at the same position. Energy: exchanges none, because B and F do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |
| `S` | output | `N` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `N` | Added to it |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

### `sensors.motion`

**Translational motion sensor with positions.** Shows how F moves relative to B.

**Assumptions:** the sensor has no mass and no friction.

**Equations:** V is the velocity and P the position of F relative to B. Energy: exchanges none, because the force is zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.translational.translational` |
| `F` | node | `foundation.translational.translational` |
| `V` | output | `m/s` |
| `P` | output | `m` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | V has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `m/s` | Added to it |

Example: [A mass that stands on a spring](#a-mass-that-stands-on-a-spring)

## `foundation.translational.sources`

### `sources.constant_force`

**Constant external force source.** Applies a fixed force, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the force on what is connected to R is f0. f is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `f0` | `1` | `N` | Force |

Example: [A block that sticks, one that slides, and one that falls on a stop](#a-block-that-sticks-one-that-slides-and-one-that-falls-on-a-stop)

### `sources.constant_velocity`

**Constant external velocity source.** Applies a fixed velocity, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the velocity of R is v0. f is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `v0` | `1` | `m/s` | Velocity |

Example: [Two wagons that are pulled at a given velocity](#two-wagons-that-are-pulled-at-a-given-velocity)

### `sources.force`

**External force source.** Applies a force that follows a signal, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the force on what is connected to R is S. f is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |
| `S` | input | `N` |

Example: [A block that sticks, one that slides, and one that falls on a stop](#a-block-that-sticks-one-that-slides-and-one-that-falls-on-a-stop)

### `sources.velocity`

**External velocity source.** Applies a velocity that follows a signal, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the velocity of R is S. f is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.translational.translational` |
| `S` | input | `m/s` |

Example: [Two wagons that are pulled at a given velocity](#two-wagons-that-are-pulled-at-a-given-velocity)

## Examples

### A block that sticks, one that slides, and one that falls on a stop

```scape
import foundation.translational.*;

component blocks_on_the_floor
% A block that sticks, one that slides, and one that falls on a stop
% The third block starts at a height of 0.1 m and comes to rest where the stop
% carries its weight.
  components
    floor = world;
    ground = world;
    upright = properties(beta = {90, 'deg'});
    weak = foundation.signal.sources.constant(c = {10, 'N'});
    push1 = sources.force;
    push2 = sources.constant_force(f0 = {50, 'N'});
    stuck = mass(mass = {2, 'kg'});
    sliding = mass(mass = {2, 'kg'});
    falling = mass;
    rub1 = friction(model = foundation.enum.friction_model.modechart);
    rub2 = friction(visc_coef = {10, 'N*s/m'});
    height = initial_length(length = {0.1, 'm'});
    stop = hard_stop(stiffness = {1e4, 'N/m'});
  end
  connections
    connect(weak.y, push1.S);
    connect(push1.R, stuck.R, rub1.F);
    connect(push2.R, sliding.R, rub2.F);
    connect(floor.R, rub1.B, rub2.B);
    connect(ground.R, upright.R, height.B, stop.B);
    connect(height.F, stop.F, falling.R);
  end
end
```

After 5 s, `stuck.v` is 0.0000 m/s and `sliding.v` is 3.00 m/s and `stop.length` is -0.981 mm.

### A mass that stands on a spring

```scape
import foundation.translational.*;

component mass_on_a_spring
% A mass that stands on a spring
% The rail is vertical. The spring is shorter than without the load by the weight
% divided by its rate.
  components
    ground = world;
    upright = properties(beta = {90, 'deg'});
    support = spring(spr_rate = {1000, 'N/m'}, free_length = {0.2, 'm'});
    slow = damper(D = {20, 'N*s/m'});
    scales = sensors.force;
    body = mass;
    position = sensors.motion;
  end
  connections
    connect(ground.R, upright.R, support.B, slow.B, position.B);
    connect(support.F, scales.B);
    connect(scales.F, body.R, slow.F, position.F);
  end
end
```

After 5 s, `position.P` is 0.19019 m and `scales.S` is 9.810 N.

### Two wagons that are pulled at a given velocity

```scape
import foundation.translational.*;

component pulled_train
% Two wagons that are pulled at a given velocity
% A bar keeps the wagons 0.3 m apart. The brake of the train belongs to a network
% that knows only velocities. A second rod follows a signal.
  components
    ground = world;
    engine = sources.constant_velocity(v0 = {0.5, 'm/s'});
    start = initial_length(length = {0, 'm'});
    bar = spacer(length = {0.3, 'm'});
    first = sensors.motion;
    border = interface;
    brake = foundation.mechanical.translational.damper(D = {100, 'N*s/m'});
    frame = foundation.mechanical.translational.reference;
    command = foundation.signal.sources.constant(c = {0.2, 'm/s'});
    rod = sources.velocity;
    slide = damper(D = {100, 'N*s/m'});
    rest = initial_length(length = {0, 'm'});
  end
  connections
    connect(engine.R, start.F, bar.B, border.P);
    connect(bar.F, first.F);
    connect(border.R, brake.R);
    connect(brake.C, frame.V);
    connect(command.y, rod.S);
    connect(rod.R, slide.F, rest.F);
    connect(ground.R, start.B, first.B, slide.B, rest.B);
  end
end
```

After 2 s, `first.P` is 1.300 m and `first.V` is 0.500 m/s and `engine.f` is 50.0 N and `rod.f` is 20.0 N.
