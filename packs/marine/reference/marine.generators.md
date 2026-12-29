<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.generators

## `linear_generator`

Linear generator
Magnets move along a winding, without a gear. The rod R moves against the case C, and the voltage of p above n
follows its velocity.

**Assumptions:** the three phases of a real machine are one direct current, which its rectifier turns with the position
so that force and current stay in proportion. The iron does not saturate, and the force does not pulsate from tooth to tooth.
The losses in the iron grow with the square of the speed. The rod has no mass; count it with the body.

**Equations:** the induced voltage is e = K v and the force that brakes the rod K i\_e, where i\_e = i + e/R\_iron and
e = u + R\_winding i + L di/dt for the voltage u of p above n and the current i out of p. With a resistor R\_load
and a slow motion, the generator is a damper with K^2 (1/R\_iron + 1/(R\_winding + R\_load)).
Energy: stores that of the field and of the stops; heat is the power that winding and iron take, without that of the stops.
Limits: the stops protect the machine and are no part of normal use. The run warns when the rod meets them.
The default values are round numbers for a buoy of some 10 m, not those of a product.

![Parts and connections of `linear_generator`](diagrams/marine.generators.linear_generator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, zero in the middle, x |
| `v` | `m/s` | Velocity of the rod, v |
| `absorbed` | `W` | Power that the rod gives to the generator, Pm |
| `heat` | `W` | Power that winding and iron take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K` | `2000` | `V*s/m` | Volts for each metre per second, or newtons for each ampere |
| `R_winding` | `0.1` | `Ohm` | Resistance of the winding |
| `L` | `10` | `mH` | Inductance of the winding |
| `R_iron` | `300` | `Ohm` | Resistance across the induced voltage that stands for the losses in the iron |
| `travel` | `2.5` | `m` | Way from the middle to each stop |
| `stop_stiffness` | `5e6` | `N/m` | Stiffness of the stops |
| `stop_damping` | `5e5` | `N*s/m` | Damping of the stops |
| `x_start` | `0` | `m` | Position at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `core` | `foundation.electrical.elements.translational_converter` | at(2, 2) |
| `iron` | `foundation.electrical.elements.resistor` | at(3, 2) turn(90) |
| `winding` | `foundation.electrical.elements.inductor` | at(4, 1) |
| `ends` | `foundation.mechanical.translational.hard_stop` | at(1, 3) |

Equations:

```scape
connections
    connect(R, core.R, ends.R);
    connect(C, core.C, ends.C);
    connect(core.p, iron.p, winding.p);
    connect(winding.n, p);
    connect(core.n, iron.n, n);
end

equations
    assert(travel > {0, 'm'} && abs(x_start) < travel, 'travel must be greater than 0 m, and x_start must lie between the stops');
    assert(abs(ends.x) <= travel, 'the rod of the generator meets a stop', Action = simscape.enum.assert.action.warn);
    x == ends.x;
    v == ends.v;
    absorbed == (core.f + ends.f) * ends.v;
    heat == R_winding * winding.i_L^2 + iron.v * iron.i;
end
```

## `rotary_generator`

Slow rotary generator
A generator on the hinge of a flap, without a gear. The shaft R turns against the case C, and the voltage of p above n
follows its speed.

**Assumptions:** those of marine.generators.linear\_generator. The flap swings by less than the angle between the stops.

**Equations:** those of marine.generators.linear\_generator with an angular velocity and a torque. With a resistor
R\_load and a slow motion, it is a damper with K^2 (1/R\_iron + 1/(R\_winding + R\_load)).
Energy: stores that of the field and of the stops; heat is the power that winding and iron take, without that of the stops.
Limits: the rotor has no inertia; count it with the flap. The run warns when the shaft meets a stop.
The default values are round numbers for a flap of some 10 m, not those of a product.

![Parts and connections of `rotary_generator`](diagrams/marine.generators.rotary_generator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `rad` | Angle of the shaft, zero in the middle, x |
| `w` | `rad/s` | Speed of the shaft, w |
| `absorbed` | `W` | Power that the shaft gives to the generator, Pm |
| `heat` | `W` | Power that winding and iron take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K` | `5000` | `V*s/rad` | Volts for each radian per second, or newton metres for each ampere |
| `R_winding` | `0.1` | `Ohm` | Resistance of the winding |
| `L` | `10` | `mH` | Inductance of the winding |
| `R_iron` | `300` | `Ohm` | Resistance across the induced voltage that stands for the losses in the iron |
| `travel` | `60` | `deg` | Angle from the middle to each stop |
| `stop_stiffness` | `1e8` | `N*m/rad` | Stiffness of the stops |
| `stop_damping` | `1e7` | `N*m*s/rad` | Damping of the stops |
| `x_start` | `0` | `rad` | Angle at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `core` | `foundation.electrical.elements.rotational_converter` | at(2, 2) |
| `iron` | `foundation.electrical.elements.resistor` | at(3, 2) turn(90) |
| `winding` | `foundation.electrical.elements.inductor` | at(4, 1) |
| `ends` | `foundation.mechanical.rotational.hard_stop` | at(1, 3) |

Equations:

```scape
connections
    connect(R, core.R, ends.R);
    connect(C, core.C, ends.C);
    connect(core.p, iron.p, winding.p);
    connect(winding.n, p);
    connect(core.n, iron.n, n);
end

equations
    assert(travel > {0, 'rad'} && abs(x_start) < travel, 'travel must be greater than 0 rad, and x_start must lie between the stops');
    assert(abs(ends.phi) <= travel, 'the shaft of the generator meets a stop', Action = simscape.enum.assert.action.warn);
    x == ends.phi;
    w == ends.w;
    absorbed == (core.t + ends.t) * ends.w;
    heat == R_winding * winding.i_L^2 + iron.v * iron.i;
end
```
