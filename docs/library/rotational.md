<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Rotational parts with angles

Turning where every connection has an angle as well as a speed. Use these parts if the angle of a shaft matters, and [mechanical parts](mechanical.md) if only the motion does. `interface` connects both.

- A part lies between a base `B` and a follower `F`. Its angle is that of `F` minus that of `B`, and its torque is positive if it turns `F` in the positive direction.
- `world` is at the angle zero. Sources act relative to it.
- Angles count full turns.

## `foundation.rotational`

### `damper`

**Rotational damper with angles.** Resists relative motion in proportion to its speed.

**Assumptions:** the flow of the damping fluid is laminar, and nothing has mass.

**Equations:** t = -D \* w, where w is the angular velocity of F relative to B. Energy: dissipates D \* w^2.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `D` | `0.001` | `N*m*s/rad` | Damping coefficient |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `leaking` | | | The fluid is lost |
| `leaking.share` | `0.1` |  | Damping that is left, as a share |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

### `friction`

**Angle-based rotational friction.** Dry and viscous friction between two surfaces.

**Assumptions:** the surfaces do not heat up or wear, and the friction depends only on the relative angular velocity. With the model \`modechart\`, the friction must act on something with inertia.

**Equations:** the torque opposes the motion. It is the sum of a viscous part, visc\_coef \* w, and a dry part between brkwy\_trq at low speed and Col\_trq at high speed (Stribeck curve). Two models differ near rest: smooth     The dry part is a smooth function of speed that passes through zero and is largest at brkwy\_vel. A loaded contact at rest creeps; smaller values of brkwy\_vel make this slower. modechart  The surfaces stick together, without any motion, until the torque between them exceeds brkwy\_trq. They stick again as soon as the motion would change its direction, unless an impact turned it. Energy: dissipates torque times relative angular velocity.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `brkwy_trq` | `25` | `N*m` | Breakaway friction torque |
| `brkwy_vel` | `0.1` | `rad/s` | Breakaway friction angular velocity |
| `Col_trq` | `20` | `N*m` | Coulomb friction torque |
| `visc_coef` | `0.001` | `N*m*s/rad` | Viscous friction coefficient |
| `model` | `foundation.enum.friction_model.smooth` |  | Behaviour at rest |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `worn` | | | The surfaces are rough or dry, so all friction grows |
| `worn.factor` | `3` |  | Friction relative to that before |
| `seized` | | | The surfaces jam and brake with a large friction until they rest. The deformation of the parts is neglected. |
| `seized.torque` | `1000` | `N*m` | Friction besides that before |

Example: [A brake that holds, one that slips, and a stop](#a-brake-that-holds-one-that-slips-and-a-stop)

### `hard_stop`

**Angle-based rotational hard stop.** Limits the motion of F relative to B between two bounds.

**Assumptions:** the stop has no mass, and nothing sticks to it or slides on it.

**Equations:** between the bounds there is no torque. Two models describe the contact: smooth     Each bound is a spring with a damper. They are blended in over the depth transition, so a torque F at rest enters the stop by F / stiffness beyond at most that depth. With much damping the stop can hold back for a moment what leaves it. modechart  The bounds are rigid. What arrives faster than contact\_vel rebounds at once with the share rest\_up or rest\_low of its speed. What arrives more slowly stays in contact until it is pulled off with more than rel\_trq. Bounces that become smaller and smaller therefore end after a finite number. Nothing gets past a bound, apart from the tolerance with which the time of an event is found. If both sides can move, the solver needs its setting conserve\_impulses to keep their common momentum. Energy: smooth stores the energy of its springs and dissipates that of its dampers. modechart dissipates the kinetic energy that an impact takes away.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `upper_bnd` | `0.1` | `rad` | Upper bound |
| `lower_bnd` | `-0.1` | `rad` | Lower bound |
| `model` | `simscape.enum.hardstop.smooth` |  | Hard stop model |
| `stiff_up` | `1e6` | `N*m/rad` | Stiffness at the upper bound (smooth) |
| `stiff_low` | `1e6` | `N*m/rad` | Stiffness at the lower bound (smooth) |
| `D_up` | `0.01` | `N*m*s/rad` | Damping at the upper bound (smooth) |
| `D_low` | `0.01` | `N*m*s/rad` | Damping at the lower bound (smooth) |
| `transition` | `0.1` | `mrad` | Depth over which the torque is blended in (smooth) |
| `rest_up` | `0.7` |  | Coefficient of restitution at the upper bound (modechart) |
| `rest_low` | `0.7` |  | Coefficient of restitution at the lower bound (modechart) |
| `contact_vel` | `1` | `mrad/s` | Speed below which contact lasts (modechart) |
| `rel_trq` | `0` | `N*m` | Torque that ends a contact (modechart) |

Example: [A brake that holds, one that slips, and a stop](#a-brake-that-holds-one-that-slips-and-a-stop)

### `inertia`

**Inertia with an angle.** A body that turns about a fixed axis. Both ports are the same rigid shaft.

**Assumptions:** the body is rigid and balanced, and its axis does not move.

**Equations:** torque = inertia \* angular acceleration. Energy: stores inertia \* w^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `inertia` | `0.01` | `kg*m^2` | Moment of inertia |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

### `initial_angle`

**Initial relative angle.** Says by which angle two points differ at the start. It is no part of the machine and does nothing afterwards.

**Assumptions:** none.

**Equations:** theta\_rel has the given value at the start; the torque is zero. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

Example: [A brake that holds, one that slips, and a stop](#a-brake-that-holds-one-that-slips-and-a-stop)

### `interface`

**Interface between rotational domains.** Connects a network that knows angles with one that knows only speeds.

**Assumptions:** the joint is rigid and has no mass.

**Equations:** both ports have the same angular velocity, and the torque passes from one to the other. The angle at P follows from its start and the speed. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `P` | node | `foundation.rotational.rotational` |
| `R` | node | `foundation.mechanical.rotational.rotational` |

Example: [A drum that winds up a rope](#a-drum-that-winds-up-a-rope)

### `rotational`

**Mechanical rotation with angles.** Connected shafts share one angle and one speed, and the torques on them add up to zero. At every connection, the speed is the rate of the angle. Angles count full turns, so they are not limited to one turn.

| Variable | Kind | Unit |
|---|---|---|
| `theta` | potential | `rad` |
| `w` | potential | `rad/s` |
| `t` | flow | `N*m` |

### `spacer`

**Rotational spacer.** A rigid part that keeps a fixed angle between its two ends.

**Assumptions:** the part is rigid and has no mass.

**Equations:** theta\_rel keeps its value from the start, so both ends move together. Energy: exchanges none, because the ends do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

Example: [A drum that winds up a rope](#a-drum-that-winds-up-a-rope)

### `spring`

**Rotational spring with angles.** An elastic element between two points.

**Assumptions:** the spring has no mass and no losses.

**Equations:** t = spr\_rate \* (free\_angle - theta\_rel). The torque is positive if the spring is pressed together. Energy: stores spr\_rate \* (theta\_rel - free\_angle)^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `10` | `N*m/rad` | Spring rate |
| `free_angle` | `0` | `rad` | Angle without torque |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | It passes on almost nothing any more. What was stored counts as lost. |
| `broken.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends |
| `weakened` | | | It is softer, and a part of what was stored counts as lost |
| `weakened.share` | `0.7` |  | Spring rate that is left, as a share |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

### `world`

**Rotational world.** The fixed frame and the origin of all angles.

**Assumptions:** the frame is rigid and infinitely heavy.

**Equations:** the angle and the angular velocity of the port are zero. Energy: exchanges none, because nothing moves.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.rotational.rotational` |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

## `foundation.rotational.mechanisms`

### `mechanisms.wheel_axle`

**Wheel and axle with positions.** A wheel that rolls without slipping, or that winds up a rope.

**Assumptions:** the wheel is rigid and has no inertia or losses.

**Equations:** v = radius \* w and t = -radius \* f, or with the opposite signs if reversed is true. Torque and force are positive if they act on the wheel. The angle and the position have independent starts. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.rotational.rotational` |
| `P` | node | `foundation.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `radius` | `0.05` | `m` | Radius of the wheel |
| `reversed` | `false` |  | Moves backwards if the shaft turns forwards? |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `slipping` | | | The rope or road slips on the wheel. The friction does not depend on the load, and slow slip needs almost none. |
| `slipping.grip` | `100` | `N` | Friction at the rim |
| `slipping.creep` | `0.01` | `m/s` | Slip at which it has 76 % of this |

Example: [A drum that winds up a rope](#a-drum-that-winds-up-a-rope)

## `foundation.rotational.sensors`

### `sensors.motion`

**Rotational motion sensor with angles.** Shows how F turns relative to B.

**Assumptions:** the sensor has no inertia and no friction.

**Equations:** W is the angular velocity and A the angle of F relative to B. If wrap is true, A jumps back by a full turn so that it stays within one turn from wrap\_from on. Energy: exchanges none, because the torque is zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |
| `W` | output | `rad/s` |
| `A` | output | `rad` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `wrap` | `false` |  | Limit the angle to one turn? |
| `wrap_from` | `-180` | `deg` | Lower end of that turn |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | W has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `rad/s` | Added to it |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

### `sensors.torque`

**Torque sensor with angles.** Shows the torque with which B acts on F.

**Assumptions:** the sensor is rigid and has no mass or length.

**Equations:** T = t, and both ports are at the same angle. Energy: exchanges none, because B and F do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `B` | node | `foundation.rotational.rotational` |
| `F` | node | `foundation.rotational.rotational` |
| `T` | output | `N*m` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `N*m` | Added to it |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

## `foundation.rotational.sources`

### `sources.angular_velocity`

**External angular velocity source.** Applies an angular velocity that follows a signal, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the angular velocity of R is S. t is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.rotational.rotational` |
| `S` | input | `rad/s` |

Example: [A drum that winds up a rope](#a-drum-that-winds-up-a-rope)

### `sources.constant_angular_velocity`

**Constant external angular velocity source.** Applies a fixed angular velocity, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the angular velocity of R is w0. t is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `w0` | `1` | `rad/s` | Angular velocity |

Example: [A drum that winds up a rope](#a-drum-that-winds-up-a-rope)

### `sources.constant_torque`

**Constant external torque source.** Applies a fixed torque, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the torque on what is connected to R is t0. t is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t0` | `1` | `N*m` | Torque |

Example: [A disc that twists a shaft](#a-disc-that-twists-a-shaft)

### `sources.torque`

**External torque source.** Applies a torque that follows a signal, relative to the world.

**Assumptions:** the source is strong enough for any load.

**Equations:** the torque on what is connected to R is S. t is positive if it pushes R in the positive direction. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.rotational.rotational` |
| `S` | input | `N*m` |

Example: [A brake that holds, one that slips, and a stop](#a-brake-that-holds-one-that-slips-and-a-stop)

## Examples

### A brake that holds, one that slips, and a stop

```scape
import foundation.rotational.*;

component brakes_and_stop
% A brake that holds, one that slips, and a stop
% The angles of the third disc are limited to 0.1 rad on both sides by elastic
% stops.
  components
    frame = world;
    weak = foundation.signal.sources.constant(c = {10, 'N*m'});
    push1 = sources.torque;
    push2 = sources.constant_torque(t0 = {30, 'N*m'});
    push3 = sources.constant_torque(t0 = {5, 'N*m'});
    held = inertia;
    slipping = inertia;
    stopped = inertia;
    brake1 = friction(model = foundation.enum.friction_model.modechart);
    brake2 = friction(visc_coef = {1, 'N*m*s/rad'});
    stop = hard_stop(stiff_up = {1000, 'N*m/rad'}, D_up = {5, 'N*m*s/rad'});
    start = initial_angle(theta_rel = {0, 'rad'});
  end
  connections
    connect(weak.y, push1.S);
    connect(push1.R, held.B);
    connect(held.F, brake1.F);
    connect(push2.R, slipping.B);
    connect(slipping.F, brake2.F);
    connect(push3.R, stopped.B, start.F);
    connect(stopped.F, stop.F);
    connect(frame.R, brake1.B, brake2.B, stop.B, start.B);
  end
end
```

After 5 s, `held.w` is 0.0000 rad/s and `slipping.w` is 10.00 rad/s and `stop.theta_rel` is 0.1050 rad.

### A disc that twists a shaft

```scape
import foundation.rotational.*;

component twisted_shaft
% A disc that twists a shaft
% The shaft is fixed at one end and turns until it resists with the torque on the
% disc.
  components
    frame = world;
    push = sources.constant_torque(t0 = {5, 'N*m'});
    disc = inertia;
    shaft = spring(spr_rate = {10, 'N*m/rad'});
    slow = damper(D = {0.5, 'N*m*s/rad'});
    meter = sensors.torque;
    angle = sensors.motion;
  end
  connections
    connect(frame.R, shaft.B, slow.B, angle.B);
    connect(shaft.F, meter.B);
    connect(meter.F, disc.B, slow.F);
    connect(disc.F, push.R, angle.F);
  end
end
```

After 5 s, `angle.A` is 0.5000 rad and `meter.T` is -5.00 N*m.

### A drum that winds up a rope

```scape
import foundation.rotational.*;

component winding_drum
% A drum that winds up a rope
% The motor turns at 2 rad/s. The rope pulls a slide, and a brake on the same shaft
% belongs to a network that knows only speeds. A mark on the shaft is 0.5 rad
% ahead. A second shaft follows a signal.
  components
    frame = world;
    motor = sources.constant_angular_velocity(w0 = {2, 'rad/s'});
    start = initial_angle(theta_rel = {0, 'rad'});
    ahead = spacer(theta_rel = {0.5, 'rad'});
    mark = sensors.motion;
    drum = mechanisms.wheel_axle(radius = {0.05, 'm'});
    slide = foundation.translational.damper(D = {100, 'N*s/m'});
    rope = foundation.translational.initial_length(length = {0, 'm'});
    ground = foundation.translational.world;
    border = interface;
    brake = foundation.mechanical.rotational.damper(D = {0.2, 'N*m*s/rad'});
    housing = foundation.mechanical.rotational.reference;
    command = foundation.signal.sources.constant(c = {4, 'rad/s'});
    other = sources.angular_velocity;
    drag = damper(D = {1, 'N*m*s/rad'});
    rest = initial_angle(theta_rel = {0, 'rad'});
  end
  connections
    connect(motor.R, start.F, ahead.B, drum.A, border.P);
    connect(ahead.F, mark.F);
    connect(drum.P, slide.F, rope.F);
    connect(slide.B, rope.B, ground.R);
    connect(border.R, brake.R);
    connect(brake.C, housing.W);
    connect(command.y, other.S);
    connect(other.R, drag.F, rest.F);
    connect(frame.R, start.B, mark.B, drag.B, rest.B);
  end
end
```

After 3 s, `mark.A` is 6.500 rad and `slide.f` is -10.00 N and `motor.t` is 0.900 N*m and `other.t` is 4.00 N*m.
