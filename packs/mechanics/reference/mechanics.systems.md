<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.systems

## `press`

Press with a feeding table
A flywheel on a crankshaft drives a ram against an elastic tool. A Geneva drive on the same shaft turns a table
to the next workpiece while the ram is up, and a cam pushes the finished one out. Everything stands on rubber
mounts.

**Assumptions:** the motor pulls in proportion to its slip. Everything that belongs to the ram moves up and down
only, and so does the frame on its mounts; the crankshaft turns in it without friction of its own. Table and
ejector move across and do not shake the frame.

**Equations:** those of its parts, and the torque slip\_torque \* (speed - w) of the motor.
Energy: the motor gives work\_in. It leaves as heat of the slip, the tool, the guide, the gas spring, the cam,
the mounts and the tuned damper.
Limits: there is no clutch, so it presses in each turn. crank\_angle is 0 where the ram is lowest. The motor is
described by one straight line, and its slip heat is that of an induction motor.
The default values are typical of a bench press for 10 kN.

![Parts and connections of `press`](diagrams/mechanics.systems.press.svg)

| Output | Unit | Meaning |
| --- | --- | --- |
| `crank_angle` | `deg` | Angle of the crank, angle |
| `press_force` | `kN` | Force on the tool, F |
| `table_angle` | `deg` | Angle of the table since the start, table |
| `shaking` | `mm` | Way of the frame from where it rests, down, x |
| `work_in` | `W` | Power of the motor, in |
| `heat` | `W` | Losses of all parts, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `speed` | `90` | `rpm` | Speed of the motor without load, at the crankshaft |
| `slip_torque` | `40` | `N*m*s/rad` | Torque of the motor for each radian per second of slip |
| `crank` | `30` | `mm` | Length of the crank, half of the stroke |
| `rod` | `250` | `mm` | Length of the rod |
| `ram_mass` | `80` | `kg` | Mass of the ram |
| `table` | `1.5` | `kg*m^2` | Moment of inertia of the table |
| `slots` | `6` |  | Steps of the table for one turn |
| `pressing` | `12` | `mm` | Way on which the tool is pressed |
| `frame_mass` | `400` | `kg` | Mass of the frame |
| `damper_mass` | `20` | `kg` | Mass of the tuned damper |
| `mount_stiffness` | `2000` | `N/mm` | Stiffness of all mounts for slow motion; extra is 40 % of it |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |

| Part | Component | Meaning |
| --- | --- | --- |
| `motor` | `foundation.mechanical.sources.constant_angular_velocity` | at(0, 1) |
| `slip` | `foundation.mechanical.rotational.damper` | at(1, 1) |
| `wheel` | `driveline.shafts.flywheel` | at(2, 1) |
| `shaft` | [`mechanics.linkages.slider_crank`](mechanics.linkages.md#slider_crank) | at(3, 1) |
| `ram` | `foundation.mechanical.translational.weighted_mass` | at(5, 1) |
| `guide` | [`mechanics.guides.linear_guide`](mechanics.guides.md#linear_guide) | at(4, 2) |
| `lift` | [`mechanics.springs.gas_spring`](mechanics.springs.md#gas_spring) | at(5, 2) |
| `tool` | [`mechanics.springs.disc_spring`](mechanics.springs.md#disc_spring) | at(6, 2) |
| `frame` | `foundation.mechanical.translational.weighted_mass` | at(5, 3) |
| `mounts` | [`mechanics.mounts.rubber_mount`](mechanics.mounts.md#rubber_mount) | at(6, 3) |
| `absorber` | [`mechanics.mounts.tuned_damper`](mechanics.mounts.md#tuned_damper) | at(4, 3) |
| `feed` | [`mechanics.linkages.geneva`](mechanics.linkages.md#geneva) | at(3, 0) |
| `turntable` | `foundation.mechanical.rotational.inertia` | at(4, 0) |
| `cam` | [`mechanics.linkages.cam`](mechanics.linkages.md#cam) | at(5, 0) |
| `ejector` | `foundation.mechanical.translational.mass` | at(6, 0) |
| `back` | [`mechanics.springs.coil_spring`](mechanics.springs.md#coil_spring) | at(7, 0) |

Equations:

```scape
connections
    connect(motor.R, slip.R);
    connect(slip.C, wheel.I);
    connect(wheel.J, shaft.S, feed.S, cam.S);
    connect(motor.C, *);
    connect(shaft.P, ram.M, guide.R, lift.R, tool.R);
    connect(shaft.G, guide.C, lift.C, tool.C, frame.M, mounts.R, absorber.M);
    connect(mounts.C, *);
    connect(feed.O, turntable.I);
    connect(cam.P, ejector.M);
    connect(ejector.N, back.R);
    connect(cam.G, back.C, *);
end

equations
    assert(speed > {0, 'rpm'}, 'speed must be greater than 0 rpm');
    assert(pressing > {0, 'm'} && pressing < crank, 'pressing must be greater than 0 mm and less than crank');
    crank_angle == shaft.angle;
    press_force == tool.f;
    table_angle == -feed.turned - pi / slots;
    shaking == mounts.x - carried / mount_stiffness;
    work_in == slip.t * motor.w;
    heat == slip.t * slip.w + tool.heat + guide.heat + lift.heat + mounts.heat + absorber.heat + cam.heat + back.heat;
end
```
