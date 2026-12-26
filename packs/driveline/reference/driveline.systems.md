<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.systems

## `drone_arm`

Arm of a drone on a test stand
A motor with a propeller at the end of an arm that swings about a hinge. A controller sets the voltage of
the motor so that the arm keeps the angle that is asked for.

**Assumptions:** the thrust is at right angles to the arm, and the air rests. The torque of the propeller about its own axis does not
move the arm. The controller knows the angle, the weight of the arm and the numbers of the motor and the propeller exactly.

**Equations:** those of its parts: driveline.loads.propeller, a direct-current motor, and an arm with its weight. The
controller gives the torque of the weight at the present angle, corrected by gain (e + t\_ahead de/dt + integral of e/t\_integral),
where e is the error. From the thrust F for it follows the voltage, a F + b sqrt(F). The arm follows the angle that is
asked for through two filters with the time constant t\_follow. The gain of 75 1/s^2 times the inertia (load + rod/3) len^2 lets
arms of every size answer alike.
Energy: the source gives work, which warms the winding, moves the air and lifts the arm. power is that of
the source, and propeller.wake that of the air.
Limits: the propeller cannot push downward, so only the weight lowers the arm. The arm has no stops. Close to upright
little weight is left to brake it: with the default values, the arm gets from hanging to 89 deg. An arm that shall go to 90 deg or
beyond falls over the top and swings on, and there are warnings. There is one too if the propeller is too weak for the angle. With a shorter t\_follow, it goes over sooner.
The default values are typical of a small drone with four propellers of 10 inches.

![Parts and connections of `drone_arm`](diagrams/driveline.systems.drone_arm.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `wanted` | `deg` | Angle that the arm should have, above the level, angle |

| Output | Unit | Meaning |
| --- | --- | --- |
| `angle` | `deg` | Angle of the arm, angle |
| `thrust` | `N` | Thrust, F |
| `power` | `W` | Power of the source, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `len` | `0.5` | `m` | Length of the arm |
| `rod` | `150` | `g` | Mass of the arm |
| `load` | `100` | `g` | Mass of motor and propeller |
| `start` | `-90` | `deg` | Angle at the start; the arm hangs down |
| `supply` | `11.1` | `V` | Largest voltage of the motor |
| `K` | `0.0106` | `V*s/rad` | Constant of the motor |
| `resistance` | `0.1` | `Ohm` | Resistance of its winding |
| `rotor` | `2.5e-5` | `kg*m^2` | Moment of inertia of rotor and propeller |
| `diameter` | `254` | `mm` | Diameter of the propeller |
| `gain` | `{75, '1/s^2'} * (load + rod / 3) * len^2` | `kg*m^2*s^-2` | Gain of the controller, by default in proportion to the inertia of the arm |
| `t_integral` | `0.6` | `s` | Its integral time |
| `t_ahead` | `0.2` | `s` | Its derivative time |
| `t_follow` | `0.4` | `s` | Time constant with which the arm follows the angle that is asked for |

| Part | Component | Meaning |
| --- | --- | --- |
| `controller` | `driveline.systems.arm_control` | at(2, 1) |
| `motor` | `driveline.systems.direct_motor` | at(3, 1) |
| `propeller` | [`driveline.loads.propeller`](driveline.loads.md#propeller) | at(4, 1) |
| `lever` | `foundation.mechanical.mechanisms.wheel_axle` | at(5, 1) |
| `arm` | `driveline.systems.hinged_arm` | at(6, 1) |
| `calm` | `foundation.signal.sources.constant` | at(4, 2) |

Equations:

```scape
connections
    connect(wanted, controller.wanted);
    connect(arm.tilt, controller.tilt, angle);
    connect(controller.voltage, motor.voltage);
    connect(motor.R, propeller.A);
    connect(calm.y, propeller.wind);
    connect(propeller.P, lever.P);
    connect(lever.A, arm.A);
end

equations
    assert(wanted < {90, 'deg'} && wanted >= {-90, 'deg'}, 'the propeller only pushes upward, so the arm can only hold angles from -90 to below 90 degrees', Action = simscape.enum.assert.action.warn);
    assert(angle < {90, 'deg'} && angle > {-270, 'deg'}, 'the arm has fallen over the top, where the controller cannot hold it', Action = simscape.enum.assert.action.warn);
    assert(controller.enough > 0.5, 'the propeller cannot lift the arm to the angle that is asked for, even with the whole supply', Action = simscape.enum.assert.action.warn);
    thrust == propeller.F;
    power == controller.voltage * motor.i;
end
```

## `hoist`

Hoist with a worm gear
A motor lifts a load with a rope. The worm gear locks itself, so the load stays where it is when the motor has no
voltage, without a brake.

**Assumptions:** the load hangs still and moves only up and down. The motor has a constant field, and u sets
its voltage without steps or losses.

**Equations:** those of its parts, driveline.gears.worm\_gear and driveline.loads.winch, and of the weight.
Energy: the motor gives work, which lifts the load and otherwise becomes heat. work\_in is the power
of its shaft, and heat that of the losses in gear and winch.
Limits: with a voltage of zero the motor is short-circuited and brakes. The gear must not be exchanged for one that
does not lock itself unless there is a brake.
The default values are typical of a small workshop hoist for 250 kg.

![Parts and connections of `hoist`](diagrams/driveline.systems.hoist.svg)

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Voltage of the motor relative to supply, from -1 (down) to 1 (up), u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `height` | `m` | Height of the load above its start, h |
| `speed` | `m/s` | Speed of the load, v |
| `work_in` | `W` | Power at the shaft of the motor, in |
| `heat` | `W` | Losses of gear and winch, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `load` | `250` | `kg` | Mass of the load |
| `supply` | `180` | `V` | Largest voltage of the motor |
| `K` | `1.1` | `V*s/rad` | Constant of the motor |
| `resistance` | `1` | `Ohm` | Resistance of its winding |
| `rotor` | `5e-3` | `kg*m^2` | Moment of inertia of rotor and worm |
| `wheel_teeth` | `40` |  | Teeth of the worm wheel |
| `lead_angle` | `4.5` | `deg` | Lead angle of the worm |
| `friction` | `0.09` |  | Friction coefficient of the teeth while sliding |
| `static_friction` | `0.12` |  | Friction coefficient of the teeth at rest |
| `drum_radius` | `80` | `mm` | Radius of the drum |
| `rope_diameter` | `6` | `mm` | Diameter of the rope |
| `rope_stiffness` | `1.4e6` | `N` | Force for each part of stretch of the rope |
| `len` | `10` | `m` | Free length of the rope at the start |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |

| Part | Component | Meaning |
| --- | --- | --- |
| `full` | `foundation.signal.arithmetic.gain` | at(1, 1) |
| `motor` | `driveline.systems.direct_motor` | at(2, 1) |
| `gear` | [`driveline.gears.worm_gear`](driveline.gears.md#worm_gear) | at(3, 1) |
| `drum` | `foundation.mechanical.rotational.inertia` | at(4, 1) |
| `winch` | [`driveline.loads.winch`](driveline.loads.md#winch) | at(5, 1) |
| `weight` | `foundation.mechanical.translational.weighted_mass` | at(6, 1) |

Equations:

```scape
connections
    connect(u, full.u);
    connect(full.y, motor.voltage);
    connect(motor.R, gear.S);
    connect(gear.O, drum.I);
    connect(drum.J, winch.A);
    connect(winch.P, weight.M);
end

equations
    height == weight.x;
    speed == weight.v;
    work_in == gear.t_S * gear.w;
    heat == gear.heat + winch.heat;
end
```
