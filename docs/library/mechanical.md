<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Mechanical parts

Motion along a line and around an axis.

- A force or torque is positive if it acts from the first port, `R`, to the second, `C`. The velocity or speed is that of `R` relative to `C`. Their product is therefore the power that flows *into* the part.
- The force and torque sources are the exception: a positive value acts from `C` on `R` and pushes or turns `R` forward, and their velocity or speed is that of `C` relative to `R`. The product is still the power into the part.

## `foundation.mechanical.mechanisms`

### `mechanisms.gear_box`

**Gear box.** Two shafts whose speeds have a fixed ratio.

**Assumptions:** the gears are rigid and have no inertia, play or losses. The case is fixed, so the ports take different torques.

**Equations:** w\_S = ratio \* w\_O and t\_O = -ratio \* t\_S. A negative ratio turns the output the other way. Both torques are positive if they act on the gears. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `S` | node | `foundation.mechanical.rotational.rotational` |
| `O` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `ratio` | `5` |  | Turns of S for one turn of O |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | The teeth are gone, so the shafts turn freely |
| `broken.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends, for the slip at S |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `mechanisms.lever`

**Lever.** A bar with joints at both ends, A and B, and a third joint C between them.

**Assumptions:** the bar is rigid and has no mass, the joints have no friction, and the bar turns only a little, so that all joints move in parallel.

**Equations:** the velocity of C lies between those of the ends in proportion to the distances, v\_C = (BC\*v\_A + AC\*v\_B)/(AC + BC). The forces are in balance in the same proportion, f\_A = -f\_C\*BC/(AC + BC) and f\_B = -f\_C\*AC/(AC + BC). All forces are positive if they act on the bar. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.mechanical.translational.translational` |
| `B` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `AC` | `0.1` | `m` | Distance from A to C |
| `BC` | `0.1` | `m` | Distance from B to C |

Example: [A hand lever that presses a spring](#a-hand-lever-that-presses-a-spring)

### `mechanisms.rack_pinion`

**Rack and pinion.** Converts rotation into translation and back, with a housing for each.

**Assumptions:** the teeth are rigid and have no play or losses; use the ports for inertia, mass and friction.

**Equations:** v = radius \* w and t = -radius \* f, where w is the speed of the pinion R relative to its bearing C, and v that of the rack P relative to its guide G. Torque and force are positive if they act on R and P. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |
| `P` | node | `foundation.mechanical.translational.translational` |
| `G` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `radius` | `0.05` | `m` | Pitch radius of the pinion |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | The teeth are gone, so rack and pinion move freely |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends, for the slip of the teeth |

Example: [A winch that lifts a load, and a rack that is pushed by its pinion](#a-winch-that-lifts-a-load-and-a-rack-that-is-pushed-by-its-pinion)

### `mechanisms.wheel_axle`

**Wheel and axle.** A wheel on a shaft moves a rope or a road that does not slip.

**Assumptions:** the wheel is rigid and has no inertia or losses; its bearing is fixed.

**Equations:** v = radius \* w and t = -radius \* f, or with the opposite signs if reversed is true. Torque and force are positive if they act on the wheel. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.mechanical.rotational.rotational` |
| `P` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `radius` | `0.05` | `m` | Radius of the wheel |
| `reversed` | `false` |  | Moves backwards if the shaft turns forwards? |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `slipping` | | | The rope or road slips on the wheel. The friction does not depend on the load, and slow slip needs almost none. |
| `slipping.grip` | `100` | `N` | Friction at the rim |
| `slipping.creep` | `0.01` | `m/s` | Slip at which it has 76 % of this |

Example: [A winch that lifts a load, and a rack that is pushed by its pinion](#a-winch-that-lifts-a-load-and-a-rack-that-is-pushed-by-its-pinion)

## `foundation.mechanical.rotational`

### `rotational.damper`

**Rotational damper.** Resists relative motion in proportion to its speed.

**Assumptions:** the flow of the damping fluid is laminar, and nothing has mass.

**Equations:** torque = D \* w, where w is the relative angular velocity. Energy: dissipates D \* w^2.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `D` | `0.001` | `N*m*s/rad` | Damping coefficient |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `leaking` | | | The fluid is lost |
| `leaking.share` | `0.1` |  | Damping that is left, as a share |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `rotational.free_end`

**Rotational free end.** Closes a port on which nothing acts.

**Assumptions:** none.

**Equations:** the torque at the port is zero; it moves freely. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `W` | node | `foundation.mechanical.rotational.rotational` |

Example: [Two shafts that are turned at given speeds](#two-shafts-that-are-turned-at-given-speeds)

### `rotational.friction`

**Rotational friction.** Dry and viscous friction between two surfaces.

**Assumptions:** the surfaces do not heat up or wear, and the friction depends only on the relative angular velocity. With the model \`modechart\`, the friction must act on something with inertia.

**Equations:** the torque opposes the motion. It is the sum of a viscous part, visc\_coef \* w, and a dry part between brkwy\_trq at low speed and Col\_trq at high speed (Stribeck curve). Two models differ near rest: smooth     The dry part is a smooth function of speed that passes through zero and is largest at brkwy\_vel. A loaded contact at rest creeps; smaller values of brkwy\_vel make this slower. modechart  The surfaces stick together, without any motion, until the torque between them exceeds brkwy\_trq. They stick again as soon as the motion would change its direction, unless an impact turned it. Energy: dissipates torque times relative angular velocity.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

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

### `rotational.hard_stop`

**Rotational hard stop.** Limits the motion of R relative to C between two bounds.

**Assumptions:** the stop has no mass, and nothing sticks to it or slides on it.

**Equations:** between the bounds there is no torque. Two models describe the contact: smooth     Each bound is a spring with a damper. They are blended in over the depth transition, so a torque F at rest enters the stop by F / stiffness beyond at most that depth. With much damping the stop can hold back for a moment what leaves it. modechart  The bounds are rigid. What arrives faster than contact\_vel rebounds at once with the share rest\_up or rest\_low of its speed. What arrives more slowly stays in contact until it is pulled off with more than rel\_trq. Bounces that become smaller and smaller therefore end after a finite number. Nothing gets past a bound, apart from the tolerance with which the time of an event is found. If both sides can move, the solver needs its setting conserve\_impulses to keep their common momentum. Energy: smooth stores the energy of its springs and dissipates that of its dampers. modechart dissipates the kinetic energy that an impact takes away.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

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

### `rotational.inertia`

**Inertia.** A body that turns about a fixed axis. The two ports are the same rigid shaft, so that a chain can be drawn through the inertia.

**Assumptions:** the body is rigid and balanced, and its axis does not move.

**Equations:** torque = inertia \* angular acceleration. The torque is positive if it speeds the body up, and the angular velocity is absolute. Energy: stores inertia \* w^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `I` | node | `foundation.mechanical.rotational.rotational` |
| `J` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `inertia` | `0.01` | `kg*m^2` | Moment of inertia |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `rotational.reference`

**Rotational reference.** The fixed frame. It does not move and takes any torque.

**Assumptions:** the frame is rigid and infinitely heavy.

**Equations:** the angular velocity of the port is zero. Energy: exchanges none, because nothing moves.

| Port | Kind | Domain or unit |
|---|---|---|
| `W` | node | `foundation.mechanical.rotational.rotational` |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `rotational.rotational`

**Mechanical rotation.** Connected shafts turn together, and the torques on them add up to zero.

| Variable | Kind | Unit |
|---|---|---|
| `w` | potential | `rad/s` |
| `t` | flow | `N*m` |

### `rotational.split_spring`

**Rotational spring that splits a network.** An elastic shaft between two parts of a drive. It separates the parts of a network on its two sides: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has a small moment of inertia 4\*spr\_rate\*delay\_time^2. That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\_R\` and \`gap\_C\`, one for each port: the torque that is on its way. Without the error, what enters at one end would leave at the other at once. If one of them exceeds \`limit\`, the run stops.

**Equations:** w1 - z\*t1 = s1 and delay\_time\*der(s1) = w2(t - delay\_time) + z\*t2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = 1/(2\*spr\_rate\*delay\_time). The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro. Energy: what is under way in the waves. Energy accounts cannot tell how much of it is stored, and call it unresolved.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `10` | `N*m/rad` | Spring rate |
| `delay_time` | `1` | `us` | Time after which one side feels the other |
| `limit` | `inf` | `N*m` | Largest error that is permitted |
| `w_start` | `0` | `rad/s` | Angular velocity at the start |
| `t_start` | `0` | `N*m` | Torque from R to C at the start |

Example: [Two drives with elastic parts that split them](#two-drives-with-elastic-parts-that-split-them)

### `rotational.spring`

**Rotational spring.** An elastic element between two shafts.

**Assumptions:** the spring has no mass and no losses and does not touch itself.

**Equations:** torque = spr\_rate \* phi, where phi is the deformation, positive if R moved ahead of C, and der(phi) is the relative angular velocity. Energy: stores spr\_rate \* phi^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `10` | `N*m/rad` | Spring rate |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | It passes on almost nothing any more. What was stored counts as lost. |
| `broken.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends |
| `weakened` | | | It is softer, and a part of what was stored counts as lost |
| `weakened.share` | `0.7` |  | Spring rate that is left, as a share |

Example: [Two shafts that are turned at given speeds](#two-shafts-that-are-turned-at-given-speeds)

## `foundation.mechanical.sensors`

### `sensors.force`

**Force sensor.** Shows the force that passes from R to C.

**Assumptions:** the sensor is rigid and has no mass.

**Equations:** F = f, and R and C move together. Energy: exchanges none, because R and C do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |
| `F` | output | `N` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `N` | Added to it |

Example: [A hand lever that presses a spring](#a-hand-lever-that-presses-a-spring)

### `sensors.rotational_motion`

**Rotational motion sensor.** Shows how R moves relative to C.

**Assumptions:** the sensor has no mass and no friction.

**Equations:** W is the relative angular velocity and A the relative angle, its integral. The start of phi sets the angle at the start. Energy: exchanges none, because the torque is zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |
| `W` | output | `rad/s` |
| `A` | output | `rad` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | W has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `rad/s` | Added to it |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `sensors.torque`

**Torque sensor.** Shows the torque that passes from R to C.

**Assumptions:** the sensor is rigid and has no mass.

**Equations:** T = t, and R and C move together. Energy: exchanges none, because R and C do not move apart.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |
| `T` | output | `N*m` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `N*m` | Added to it |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `sensors.translational_motion`

**Translational motion sensor.** Shows how R moves relative to C.

**Assumptions:** the sensor has no mass and no friction.

**Equations:** V is the relative velocity and P the relative position, its integral. The start of x sets the position at the start. Energy: exchanges none, because the force is zero.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |
| `V` | output | `m/s` |
| `P` | output | `m` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signals are zero, as with a broken wire |
| `stuck` | | | The signals are as before, whatever happens |
| `biased` | | | V has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `m/s` | Added to it |

Example: [A hand lever that presses a spring](#a-hand-lever-that-presses-a-spring)

## `foundation.mechanical.sources`

### `sources.angular_velocity`

**Angular velocity source.** Applies an angular velocity that follows a signal.

**Assumptions:** the source is strong enough for any load.

**Equations:** w = S at any torque, where w is the angular velocity of R relative to C. t is the torque from R to C. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |
| `S` | input | `rad/s` |

Example: [Two shafts that are turned at given speeds](#two-shafts-that-are-turned-at-given-speeds)

### `sources.constant_angular_velocity`

**Constant angular velocity source.** Applies a fixed angular velocity.

**Assumptions:** the source is strong enough for any load.

**Equations:** w = w0 at any torque, where w is the angular velocity of R relative to C. t is the torque from R to C. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `w0` | `1` | `rad/s` | Angular velocity |

Example: [Two shafts that are turned at given speeds](#two-shafts-that-are-turned-at-given-speeds)

### `sources.constant_force`

**Constant force source.** Applies a fixed force.

**Assumptions:** the source is strong enough for any load.

**Equations:** f = f0 at any speed. The force acts from C on R: if it is positive, it pushes R in the positive direction. v is the velocity of C relative to R. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `f0` | `1` | `N` | Force |

Example: [A hand lever that presses a spring](#a-hand-lever-that-presses-a-spring)

### `sources.constant_torque`

**Constant torque source.** Applies a fixed torque.

**Assumptions:** the source is strong enough for any load.

**Equations:** t = t0 at any speed. The torque acts from C on R: if it is positive, it pushes R in the positive direction. w is the angular velocity of C relative to R. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `t0` | `1` | `N*m` | Torque |

Example: [A motor that drives a brake through a gear box](#a-motor-that-drives-a-brake-through-a-gear-box)

### `sources.constant_velocity`

**Constant velocity source.** Applies a fixed velocity.

**Assumptions:** the source is strong enough for any load.

**Equations:** v = v0 at any force, where v is the velocity of R relative to C. f is the force from R to C. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `v0` | `1` | `m/s` | Velocity |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

### `sources.force`

**Force source.** Applies a force that follows a signal.

**Assumptions:** the source is strong enough for any load.

**Equations:** f = S at any speed. The force acts from C on R: if it is positive, it pushes R in the positive direction. v is the velocity of C relative to R. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |
| `S` | input | `N` |

Example: [A block that sticks, one that slides, and one at a stop](#a-block-that-sticks-one-that-slides-and-one-at-a-stop)

### `sources.torque`

**Torque source.** Applies a torque that follows a signal.

**Assumptions:** the source is strong enough for any load.

**Equations:** t = S at any speed. The torque acts from C on R: if it is positive, it pushes R in the positive direction. w is the angular velocity of C relative to R. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.rotational.rotational` |
| `C` | node | `foundation.mechanical.rotational.rotational` |
| `S` | input | `N*m` |

Example: [A brake that holds, one that slips, and a stop](#a-brake-that-holds-one-that-slips-and-a-stop)

### `sources.velocity`

**Velocity source.** Applies a velocity that follows a signal.

**Assumptions:** the source is strong enough for any load.

**Equations:** v = S at any force, where v is the velocity of R relative to C. f is the force from R to C. Energy: supplies as much as the load takes, or takes back what it returns.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |
| `S` | input | `m/s` |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

## `foundation.mechanical.translational`

### `translational.damper`

**Translational damper.** Resists relative motion in proportion to its speed.

**Assumptions:** the flow of the damping fluid is laminar, and nothing has mass.

**Equations:** force = D \* v, where v is the relative velocity. Energy: dissipates D \* v^2.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `D` | `100` | `N*s/m` | Damping coefficient |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `leaking` | | | The fluid is lost |
| `leaking.share` | `0.1` |  | Damping that is left, as a share |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

### `translational.free_end`

**Translational free end.** Closes a port on which nothing acts.

**Assumptions:** none.

**Equations:** the force at the port is zero; it moves freely. Energy: exchanges none.

| Port | Kind | Domain or unit |
|---|---|---|
| `V` | node | `foundation.mechanical.translational.translational` |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

### `translational.friction`

**Translational friction.** Dry and viscous friction between two surfaces.

**Assumptions:** the surfaces do not heat up or wear, and the friction depends only on the relative velocity. With the model \`modechart\`, the friction must act on something with inertia.

**Equations:** the force opposes the motion. It is the sum of a viscous part, visc\_coef \* v, and a dry part between brkwy\_frc at low speed and Col\_frc at high speed (Stribeck curve). Two models differ near rest: smooth     The dry part is a smooth function of speed that passes through zero and is largest at brkwy\_vel. A loaded contact at rest creeps; smaller values of brkwy\_vel make this slower. modechart  The surfaces stick together, without any motion, until the force between them exceeds brkwy\_frc. They stick again as soon as the motion would change its direction, unless an impact turned it. Energy: dissipates force times relative velocity.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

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

Example: [A block that sticks, one that slides, and one at a stop](#a-block-that-sticks-one-that-slides-and-one-at-a-stop)

### `translational.hard_stop`

**Translational hard stop.** Limits the motion of R relative to C between two bounds.

**Assumptions:** the stop has no mass, and nothing sticks to it or slides on it.

**Equations:** between the bounds there is no force. Two models describe the contact: smooth     Each bound is a spring with a damper. They are blended in over the depth transition, so a force F at rest enters the stop by F / stiffness beyond at most that depth. With much damping the stop can hold back for a moment what leaves it. modechart  The bounds are rigid. What arrives faster than contact\_vel rebounds at once with the share rest\_up or rest\_low of its speed. What arrives more slowly stays in contact until it is pulled off with more than rel\_frc. Bounces that become smaller and smaller therefore end after a finite number. Nothing gets past a bound, apart from the tolerance with which the time of an event is found. If both sides can move, the solver needs its setting conserve\_impulses to keep their common momentum. Energy: smooth stores the energy of its springs and dissipates that of its dampers. modechart dissipates the kinetic energy that an impact takes away.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `upper_bnd` | `0.1` | `m` | Upper bound |
| `lower_bnd` | `-0.1` | `m` | Lower bound |
| `model` | `simscape.enum.hardstop.smooth` |  | Hard stop model |
| `stiff_up` | `1e6` | `N/m` | Stiffness at the upper bound (smooth) |
| `stiff_low` | `1e6` | `N/m` | Stiffness at the lower bound (smooth) |
| `D_up` | `150` | `N*s/m` | Damping at the upper bound (smooth) |
| `D_low` | `150` | `N*s/m` | Damping at the lower bound (smooth) |
| `transition` | `0.1` | `mm` | Depth over which the force is blended in (smooth) |
| `rest_up` | `0.7` |  | Coefficient of restitution at the upper bound (modechart) |
| `rest_low` | `0.7` |  | Coefficient of restitution at the lower bound (modechart) |
| `contact_vel` | `1` | `mm/s` | Speed below which contact lasts (modechart) |
| `rel_frc` | `0` | `N` | Force that ends a contact (modechart) |

Example: [A block that sticks, one that slides, and one at a stop](#a-block-that-sticks-one-that-slides-and-one-at-a-stop)

### `translational.mass`

**Mass.** A body that moves along a line. The two ports are the same rigid point, so that a chain can be drawn through the mass.

**Assumptions:** the body is rigid, moves in one direction only and has no weight; use weighted\_mass if gravity matters.

**Equations:** force = mass \* acceleration. The force is positive if it speeds the body up, and the velocity is absolute. Energy: stores mass \* v^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `M` | node | `foundation.mechanical.translational.translational` |
| `N` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mass` | `1` | `kg` | Mass |

Example: [A block that sticks, one that slides, and one at a stop](#a-block-that-sticks-one-that-slides-and-one-at-a-stop)

### `translational.reference`

**Translational reference.** The fixed frame. It does not move and takes any force.

**Assumptions:** the frame is rigid and infinitely heavy.

**Equations:** the velocity of the port is zero. Energy: exchanges none, because nothing moves.

| Port | Kind | Domain or unit |
|---|---|---|
| `V` | node | `foundation.mechanical.translational.translational` |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

### `translational.split_spring`

**Translational spring that splits a network.** An elastic rod between two parts of a machine. It separates the parts of a network on its two sides: what one side does reaches the other a time \`delay\_time\` later, so that both can be computed separately, each with its own steps.

**Assumptions:** it is a line in which waves travel, so that it also has a small mass 4\*spr\_rate\*delay\_time^2. That is the error of this coupler. It grows with the square of \`delay\_time\`, never adds energy, and shows as \`gap\_R\` and \`gap\_C\`, one for each port: the force that is on its way. Without the error, what enters at one end would leave at the other at once. If one of them exceeds \`limit\`, the run stops.

**Equations:** v1 - z\*f1 = s1 and delay\_time\*der(s1) = v2(t - delay\_time) + z\*f2(t - delay\_time) - s1, and the same with 1 and 2 exchanged, where z = 1/(2\*spr\_rate\*delay\_time). The lag of s1 is half of the way of a wave, and smooths jumps so that they do not go to and fro. Energy: what is under way in the waves. Energy accounts cannot tell how much of it is stored, and call it unresolved.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `1000` | `N/m` | Spring rate |
| `delay_time` | `1` | `us` | Time after which one side feels the other |
| `limit` | `inf` | `N` | Largest error that is permitted |
| `v_start` | `0` | `m/s` | Velocity at the start |
| `f_start` | `0` | `N` | Force from R to C at the start |

Example: [Two drives with elastic parts that split them](#two-drives-with-elastic-parts-that-split-them)

### `translational.spring`

**Translational spring.** An elastic element between two rods.

**Assumptions:** the spring has no mass and no losses and does not touch itself.

**Equations:** force = spr\_rate \* x, where x is the deformation, positive if R moved ahead of C, and der(x) is the relative velocity. Energy: stores spr\_rate \* x^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `spr_rate` | `1000` | `N/m` | Spring rate |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `broken` | | | It passes on almost nothing any more. What was stored counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |
| `weakened` | | | It is softer, and a part of what was stored counts as lost |
| `weakened.share` | `0.7` |  | Spring rate that is left, as a share |

Example: [Two rods that are pulled at given velocities](#two-rods-that-are-pulled-at-given-velocities)

### `translational.translational`

**Mechanical translation.** Connected points move together, and the forces on them add up to zero.

| Variable | Kind | Unit |
|---|---|---|
| `v` | potential | `m/s` |
| `f` | flow | `N` |

### `translational.weighted_mass`

**Mass with weight.** A body that moves along a rail and is pulled down by gravity.

**Assumptions:** as for mass. The rail is straight, and gravity does not change with height.

**Equations:** force = mass \* acceleration + mass \* gravity \* sin(incline). The position x grows along the rail in the direction of positive velocity. Energy: stores mass \* v^2 / 2 + mass \* gravity \* sin(incline) \* x.

| Port | Kind | Domain or unit |
|---|---|---|
| `M` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mass` | `1` | `kg` | Mass |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |
| `incline` | `90` | `deg` | Angle of the rail above the horizontal |

Example: [A winch that lifts a load, and a rack that is pushed by its pinion](#a-winch-that-lifts-a-load-and-a-rack-that-is-pushed-by-its-pinion)

## Examples

### A motor that drives a brake through a gear box

```scape
import foundation.mechanical.rotational.*;

component geared_shaft
% A motor that drives a brake through a gear box
% The gear box makes five times the torque and a fifth of the speed.
  components
    motor = foundation.mechanical.sources.constant_torque(t0 = {2, 'N*m'});
    rotor = inertia(inertia = {0.01, 'kg*m^2'});
    gears = foundation.mechanical.mechanisms.gear_box(ratio = 5);
    meter = foundation.mechanical.sensors.torque;
    speed = foundation.mechanical.sensors.rotational_motion;
    load = damper(D = {0.5, 'N*m*s/rad'});
    frame = reference;
  end
  connections
    connect(motor.R, rotor.I);
    connect(rotor.J, gears.S);
    connect(gears.O, meter.R);
    connect(meter.C, load.R, speed.R);
    connect(motor.C, load.C, speed.C, frame.W);
  end
end
```

After 10 s, `meter.T` is 10.00 N*m and `speed.W` is 20.00 rad/s and `rotor.w` is 100.0 rad/s.

### A brake that holds, one that slips, and a stop

```scape
import foundation.mechanical.rotational.*;

component held_and_slipping_shafts
% A brake that holds, one that slips, and a stop
% The first brake is stronger than the torque on it. The second one slips until
% its viscous part has taken up the rest of the torque. The third shaft is pushed
% against an elastic stop.
  components
    weak = foundation.signal.sources.constant(c = {10, 'N*m'});
    strong = foundation.signal.sources.constant(c = {30, 'N*m'});
    push1 = foundation.mechanical.sources.torque;
    push2 = foundation.mechanical.sources.torque;
    push3 = foundation.mechanical.sources.constant_torque(t0 = {5, 'N*m'});
    held = inertia;
    slipping = inertia;
    stopped = inertia;
    brake1 = friction(model = foundation.enum.friction_model.modechart);
    brake2 = friction(visc_coef = {1, 'N*m*s/rad'});
    stop = hard_stop(stiff_up = {1000, 'N*m/rad'}, D_up = {5, 'N*m*s/rad'});
    frame = reference;
  end
  connections
    connect(weak.y, push1.S);
    connect(strong.y, push2.S);
    connect(push1.R, held.I);
    connect(held.J, brake1.R);
    connect(push2.R, slipping.I);
    connect(slipping.J, brake2.R);
    connect(push3.R, stopped.I);
    connect(stopped.J, stop.R);
    connect(push1.C, push2.C, push3.C, brake1.C, brake2.C, stop.C, frame.W);
  end
end
```

After 5 s, `held.w` is 0.0000 rad/s and `slipping.w` is 10.00 rad/s and `stop.phi` is 0.1050 rad.

### A winch that lifts a load, and a rack that is pushed by its pinion

```scape
import foundation.mechanical.translational.*;

component hoist
% A winch that lifts a load, and a rack that is pushed by its pinion
% The torque at the winch carries the weight. The rack moves until the damper
% resists with the force of the pinion.
  components
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {2, 'rad/s'});
    meter = foundation.mechanical.sensors.torque;
    drum = foundation.mechanical.mechanisms.wheel_axle(radius = {0.05, 'm'});
    load = weighted_mass(mass = {10, 'kg'}, v = {0.1, 'm/s'});
    push = foundation.mechanical.sources.constant_torque(t0 = {2, 'N*m'});
    pinion = foundation.mechanical.mechanisms.rack_pinion(radius = {0.05, 'm'});
    slide = damper(D = {100, 'N*s/m'});
    frame = foundation.mechanical.rotational.reference;
    ground = reference;
  end
  connections
    connect(motor.R, meter.R);
    connect(meter.C, drum.A);
    connect(drum.P, load.M);
    connect(push.R, pinion.R);
    connect(pinion.P, slide.R);
    connect(pinion.G, slide.C, ground.V);
    connect(motor.C, push.C, pinion.C, frame.W);
  end
end
```

After 5 s, `load.x` is 0.500 m and `meter.T` is 4.905 N*m and `slide.v` is 0.400 m/s.

### A hand lever that presses a spring

```scape
import foundation.mechanical.translational.*;

component lever_press
% A hand lever that presses a spring
% The hand is four times as far from the joint in the wall as the spring, so the
% force on the spring is four times as large and the hand moves four times as far.
  components
    push = foundation.mechanical.sources.constant_force(f0 = {10, 'N'});
    bar = foundation.mechanical.mechanisms.lever(AC = {0.3, 'm'}, BC = {0.1, 'm'});
    hand = foundation.mechanical.sensors.translational_motion;
    meter = foundation.mechanical.sensors.force;
    press = spring(spr_rate = {1000, 'N/m'});
    slow = damper(D = {100, 'N*s/m'});
    frame = reference;
  end
  connections
    connect(push.R, bar.A, hand.R);
    connect(bar.C, meter.R);
    connect(meter.C, press.R, slow.R);
    connect(push.C, hand.C, bar.B, press.C, slow.C, frame.V);
  end
end
```

After 3 s, `meter.F` is 40.0 N and `press.x` is 0.0400 m and `hand.P` is 0.160 m.

### A motor whose speed is controlled and whose winding becomes warm

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.controlled_voltage;
import foundation.electrical.sensors.current;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.rotational.damper;
import foundation.mechanical.sensors.rotational_motion;
import foundation.signal.arithmetic.*;
import foundation.signal.continuous.pi_controller;
import foundation.signal.sources.constant;

component motor_drive
% A motor whose speed is controlled and whose winding becomes warm
% A controller compares the speed with the wanted one and sets the voltage. The
% losses in the winding heat it, and it cools towards the surroundings. At rest
% the fan needs 0.5 N*m and thus 5 A, which makes 25 W of heat in 1 Ohm.
  components
    wanted = constant(c = {100, 'rad/s'});
    error = subtract;
    controller = pi_controller(Kp = {0.2, 'V*s/rad'}, Ti = {0.1, 's'});
    amplifier = controlled_voltage;
    winding = resistor(R = {1, 'Ohm'});
    coil = inductor(l = {1, 'mH'});
    meter = current;
    machine = rotational_converter(K = {0.1, 'V*s/rad'});
    ground = reference;
    rotor = inertia(inertia = {0.01, 'kg*m^2'});
    fan = damper(D = {0.005, 'N*m*s/rad'});
    speed = rotational_motion;
    frame = foundation.mechanical.rotational.reference;
    square = multiply;
    loss = gain(K = {1, 'Ohm'});
    heat = foundation.thermal.sources.heat_flow;
    copper = foundation.thermal.elements.mass(mass = {0.02, 'kg'}, sp_heat = {385, 'J/(kg*K)'}, T = {293.15, 'K'});
    cooling = foundation.thermal.elements.resistance(resistance = {2, 'K/W'});
    air = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(wanted.y, error.u1);
    connect(speed.W, error.u2);
    connect(error.y, controller.u);
    connect(controller.y, amplifier.vT);
    connect(amplifier.p, winding.p);
    connect(winding.n, coil.p);
    connect(coil.n, meter.p);
    connect(meter.n, machine.p);
    connect(machine.n, amplifier.n, ground.V);
    connect(machine.R, rotor.I, speed.R);
    connect(rotor.J, fan.R);
    connect(machine.C, fan.C, speed.C, frame.W);
    connect(meter.I, square.u1, square.u2);
    connect(square.y, loss.u);
    connect(loss.y, heat.S);
    connect(heat.B, copper.M, cooling.A);
    connect(cooling.B, air.B);
    connect(heat.A, air.A, zero.H);
  end
end
```

After 300 s, `speed.W` is 100.0 rad/s and `meter.I` is 5.00 A and `copper.T` is 70.00 degC.

### Two rods that are pulled at given velocities

```scape
import foundation.mechanical.translational.*;

component pulled_rods
% Two rods that are pulled at given velocities
% One stretches a spring that is fixed to a wall. The other moves a damper and has
% a free end.
  components
    pull = foundation.mechanical.sources.constant_velocity(v0 = {0.2, 'm/s'});
    stretched = spring(spr_rate = {1000, 'N/m'});
    command = foundation.signal.sources.constant(c = {0.5, 'm/s'});
    follower = foundation.mechanical.sources.velocity;
    slide = damper(D = {100, 'N*s/m'});
    tip = free_end;
    frame = reference;
  end
  connections
    connect(pull.R, stretched.R);
    connect(command.y, follower.S);
    connect(follower.R, slide.R, tip.V);
    connect(pull.C, stretched.C, follower.C, slide.C, frame.V);
  end
end
```

After 1 s, `stretched.f` is 200.0 N and `slide.f` is 50.0 N.

### Two shafts that are turned at given speeds

```scape
import foundation.mechanical.rotational.*;

component shafts_at_given_speeds
% Two shafts that are turned at given speeds
% One turns a brake directly and has a free end. The other pulls a brake along
% through a soft shaft, which twists until it passes on the torque.
  components
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {10, 'rad/s'});
    direct = damper(D = {0.2, 'N*m*s/rad'});
    stub = free_end;
    command = foundation.signal.sources.constant(c = {4, 'rad/s'});
    follower = foundation.mechanical.sources.angular_velocity;
    twist = spring(spr_rate = {10, 'N*m/rad'});
    slow = damper(D = {1, 'N*m*s/rad'});
    frame = reference;
  end
  connections
    connect(motor.R, direct.R, stub.W);
    connect(command.y, follower.S);
    connect(follower.R, twist.R);
    connect(twist.C, slow.R);
    connect(motor.C, direct.C, follower.C, slow.C, frame.W);
  end
end
```

After 3 s, `direct.t` is 2.00 N*m and `twist.phi` is 0.400 rad and `slow.t` is 4.00 N*m.

### A block that sticks, one that slides, and one at a stop

```scape
import foundation.mechanical.translational.*;

component sliding_blocks
% A block that sticks, one that slides, and one at a stop
% The first force is too weak to break the block loose. The second block slides
% until friction has taken up its force. The third is pushed against an elastic
% stop.
  components
    weak = foundation.signal.sources.constant(c = {10, 'N'});
    push1 = foundation.mechanical.sources.force;
    push2 = foundation.mechanical.sources.constant_force(f0 = {50, 'N'});
    push3 = foundation.mechanical.sources.constant_force(f0 = {10, 'N'});
    stuck = mass(mass = {2, 'kg'});
    sliding = mass(mass = {2, 'kg'});
    stopped = mass;
    floor1 = friction(model = foundation.enum.friction_model.modechart);
    floor2 = friction(visc_coef = {10, 'N*s/m'});
    stop = hard_stop(stiff_up = {1e4, 'N/m'});
    frame = reference;
  end
  connections
    connect(weak.y, push1.S);
    connect(push1.R, stuck.M);
    connect(stuck.N, floor1.R);
    connect(push2.R, sliding.M);
    connect(sliding.N, floor2.R);
    connect(push3.R, stopped.M);
    connect(stopped.N, stop.R);
    connect(push1.C, push2.C, push3.C, floor1.C, floor2.C, stop.C, frame.V);
  end
end
```

After 5 s, `stuck.v` is 0.0000 m/s and `sliding.v` is 3.00 m/s and `stop.x` is 0.1010 m.

### Two drives with elastic parts that split them

```scape
import foundation.mechanical.*;

component split_drives
% Two drives with elastic parts that split them
% What is on both sides of the shaft and of the rod can also be computed apart:
% `rustscape run --split --interval 1e-3`. At the end the dampers alone hold the
% torque and the force: 2 N*m / 0.1 N*m*s/rad and 10 N / 20 N*s/m.
  components
    torque = sources.constant_torque(t0 = {2, 'N*m'});
    rotor = rotational.inertia(inertia = {0.01, 'kg*m^2'});
    shaft = rotational.split_spring(spr_rate = {100, 'N*m/rad'}, delay_time = {50, 'us'});
    wheel = rotational.inertia(inertia = {0.02, 'kg*m^2'});
    brake = rotational.damper(D = {0.1, 'N*m*s/rad'});
    housing = rotational.reference;
    force = sources.constant_force(f0 = {10, 'N'});
    cart = translational.mass(mass = {1, 'kg'});
    rod = translational.split_spring(spr_rate = {5000, 'N/m'}, delay_time = {50, 'us'});
    wagon = translational.mass(mass = {2, 'kg'});
    drag = translational.damper(D = {20, 'N*s/m'});
    floor = translational.reference;
  end
  connections
    connect(torque.R, rotor.I, shaft.R);
    connect(shaft.C, wheel.I, brake.R);
    connect(torque.C, brake.C, housing.W);
    connect(force.R, cart.M, rod.R);
    connect(rod.C, wagon.M, drag.R);
    connect(force.C, drag.C, floor.V);
  end
end
```

After 3 s, `brake.w` is 20.0 rad/s and `drag.v` is 0.500 m/s.
